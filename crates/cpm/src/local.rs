use std::fs::{self, File, OpenOptions};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};
use std::time::Duration;

use anyhow::{Context, Result, bail, ensure};
use cruntime::vact::{HostConfig, HostStats, VactHost};
use rusqlite::{Connection, OpenFlags, Transaction, params};
use sact::{
    Capability, DEFAULT_SAMPLE_ROWS, DownloadArgs, ImportArgs, MAX_SAMPLE_ROWS, SearchArgs, Source,
};
use serde_json::{Value, json};

#[derive(Clone, Copy)]
pub enum Actor {
    Human,
    Wallace,
    McpClient,
}

impl Actor {
    pub fn name(self) -> &'static str {
        match self {
            Self::Human => "human",
            Self::Wallace => "wallace",
            Self::McpClient => "mcp_client",
        }
    }
}

pub struct Run {
    pub id: i64,
    pub(crate) actor: Actor,
    full_granted: bool,
}

pub struct Coordinator {
    db: Mutex<Connection>,
    _state_lock: File,
    pub(crate) state: PathBuf,
    artifacts: PathBuf,
    component: PathBuf,
    max_download_bytes: u64,
    policy_sha256: String,
    pub(crate) component_policy_sha256: String,
    pub(crate) service_policy_sha256: String,
    /// Shared Vact host: one Wasmtime engine, the compiled cache, and the
    /// execution slots for every component call in this process.
    pub(crate) host: VactHost,
    /// Serializes async callers before they enter the blocking pool.
    pub(crate) db_gate: tokio::sync::Semaphore,
}

impl Coordinator {
    pub fn open(
        state: &Path,
        component: PathBuf,
        max_download_bytes: u64,
        host: HostConfig,
    ) -> Result<Self> {
        let host = VactHost::new(host)?;
        fs::create_dir_all(state)?;
        let state_lock = OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(false)
            .open(state.join("writer.lock"))?;
        state_lock
            .try_lock()
            .context("another Codiak process is using this state directory")?;
        let mut db = Connection::open(state.join("codiak.sqlite3"))?;
        db.busy_timeout(Duration::from_secs(5))?;
        db.execute_batch(
            "PRAGMA journal_mode=WAL; PRAGMA synchronous=FULL; PRAGMA foreign_keys=ON;",
        )?;
        let tx = db.transaction()?;
        tx.execute_batch(include_str!("schema.sql"))?;
        cruntime::fec::migrate(&tx)?;
        tx.execute_batch(
            "UPDATE attempts SET status='interrupted', finished_at=CURRENT_TIMESTAMP WHERE status IN ('queued', 'running');
             UPDATE runs SET status='interrupted', finished_at=CURRENT_TIMESTAMP WHERE status='running';",
        )?;
        let policy_sha256 = crules::policy_digest();
        tx.execute(
            "INSERT OR IGNORE INTO policies VALUES(?1, ?2)",
            params![policy_sha256, crules::LOCAL_FEC_POLICY],
        )?;
        let component_policy_sha256 = crules::component_policy_digest();
        tx.execute(
            "INSERT OR IGNORE INTO policies VALUES(?1, ?2)",
            params![component_policy_sha256, crules::LOCAL_COMPONENT_POLICY],
        )?;
        let service_policy_sha256 = crules::service_policy_digest();
        tx.execute(
            "INSERT OR IGNORE INTO policies VALUES(?1, ?2)",
            params![service_policy_sha256, crules::LOCAL_SERVICE_POLICY],
        )?;
        tx.commit()?;
        Ok(Self {
            db: Mutex::new(db),
            _state_lock: state_lock,
            state: state.to_owned(),
            artifacts: state.join("archives"),
            component,
            max_download_bytes,
            policy_sha256,
            component_policy_sha256,
            service_policy_sha256,
            host,
            db_gate: tokio::sync::Semaphore::new(1),
        })
    }

    pub(crate) fn lock(&self) -> Result<MutexGuard<'_, Connection>> {
        self.db
            .lock()
            .map_err(|_| anyhow::anyhow!("CPM state lock poisoned"))
    }

    /// Live execution counters from the runtime host. Not durable.
    pub fn host_stats(&self) -> HostStats {
        self.host.stats()
    }

    pub fn begin(&self, actor: Actor, objective: &str, full_granted: bool) -> Result<Run> {
        let db = self
            .db
            .lock()
            .map_err(|_| anyhow::anyhow!("CPM state lock poisoned"))?;
        db.execute(
            "INSERT INTO runs(actor, objective, full_granted) VALUES(?1, ?2, ?3)",
            params![actor.name(), objective, full_granted],
        )?;
        Ok(Run {
            id: db.last_insert_rowid(),
            actor,
            full_granted,
        })
    }

    pub fn finish(&self, run: &Run, success: bool, output: &str) -> Result<()> {
        let status = if success { "completed" } else { "failed" };
        let db = self
            .db
            .lock()
            .map_err(|_| anyhow::anyhow!("CPM state lock poisoned"))?;
        db.execute(
            "UPDATE runs SET status=?1, result=?2, finished_at=CURRENT_TIMESTAMP WHERE id=?3",
            params![status, output, run.id],
        )?;
        Ok(())
    }

    pub fn call(&self, run: &Run, capability: Capability, arguments: Value) -> Result<Value> {
        let mut db = self
            .db
            .lock()
            .map_err(|_| anyhow::anyhow!("CPM state lock poisoned"))?;
        let active: bool = db.query_row(
            "SELECT status='running' FROM runs WHERE id=?1",
            [run.id],
            |row| row.get(0),
        )?;
        ensure!(active, "this run has ended");
        db.execute(
            "INSERT INTO attempts(run_id, capability, version, arguments, effect, policy_sha256)
             VALUES(?1, ?2, '0.1.0', ?3, ?4, ?5)",
            params![
                run.id,
                capability.name(),
                arguments.to_string(),
                capability.effect(),
                self.policy_sha256
            ],
        )?;
        let attempt_id = db.last_insert_rowid();

        let full_requested = matches!(capability, Capability::Import)
            && arguments.get("full").and_then(Value::as_bool) == Some(true);
        let decision = crules::decide(
            run.actor.name(),
            capability.effect(),
            full_requested,
            run.full_granted,
        );
        match decision {
            Ok(decision) => {
                db.execute(
                    "UPDATE attempts SET decision=?1 WHERE id=?2",
                    params![decision.reason, attempt_id],
                )?;
                if !decision.allowed {
                    finish_attempt(
                        &db,
                        attempt_id,
                        "denied",
                        &json!({"error": decision.reason}),
                    )?;
                    bail!("attempt {attempt_id} denied: {}", decision.reason);
                }
            }
            Err(error) => {
                finish_attempt(
                    &db,
                    attempt_id,
                    "failed",
                    &json!({"error": format!("policy evaluation: {error:#}")}),
                )?;
                bail!("attempt {attempt_id} failed to evaluate policy: {error:#}");
            }
        }

        let result = self.execute(&mut db, capability, arguments, attempt_id);
        if let Err(error) = &result {
            finish_attempt(
                &db,
                attempt_id,
                "failed",
                &json!({"error": format!("{error:#}")}),
            )?;
        }
        result.with_context(|| format!("attempt {attempt_id}"))
    }

    fn execute(
        &self,
        db: &mut Connection,
        capability: Capability,
        arguments: Value,
        attempt: i64,
    ) -> Result<Value> {
        // Download before opening the SQL transaction. Its content-addressed file
        // is published first, then made visible as a registered source by SQL.
        let acquired = match capability {
            Capability::Download => {
                let args: DownloadArgs = serde_json::from_value(arguments.clone())?;
                Some(cruntime::fec::download(
                    &self.artifacts,
                    args.cycle,
                    self.max_download_bytes,
                )?)
            }
            _ => None,
        };
        let tx = db.transaction()?;
        let output = match capability {
            Capability::Search => {
                let args: SearchArgs = serde_json::from_value(arguments)?;
                json!({"archives": cruntime::fec::search(args.cycle)?})
            }
            Capability::Download => {
                let source = acquired.context("download returned no source")?;
                tx.execute(
                    "INSERT OR IGNORE INTO fec_sources(cycle, sha256, url, bytes, member) VALUES(?1,?2,?3,?4,?5)",
                    params![source.cycle, source.sha256, source.url, source.bytes, source.member],
                )?;
                json!(source)
            }
            Capability::Import => {
                let args: ImportArgs = serde_json::from_value(arguments)?;
                let limit = if args.full {
                    ensure!(
                        args.max_rows.is_none(),
                        "full and max_rows cannot be combined"
                    );
                    None
                } else {
                    let limit = args.max_rows.unwrap_or(DEFAULT_SAMPLE_ROWS);
                    ensure!(
                        (1..=MAX_SAMPLE_ROWS).contains(&limit),
                        "max_rows must be between 1 and {MAX_SAMPLE_ROWS}"
                    );
                    Some(limit)
                };
                let source = resolve_source(&tx, args.cycle, &args.sha256)?;
                json!(cruntime::fec::import(
                    &tx,
                    &self.artifacts,
                    &self.component,
                    &source,
                    limit
                )?)
            }
        };
        let output = json!({"attempt_id": attempt, "result": output});
        finish_attempt(&tx, attempt, "completed", &output)?;
        tx.commit()?;
        Ok(output)
    }
}

fn resolve_source(tx: &Transaction<'_>, cycle: u16, digest: &str) -> Result<Source> {
    ensure!(
        digest.len() == 64
            && digest
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)),
        "sha256 must be a lowercase SHA-256 returned by fec_download"
    );
    tx.query_row(
        "SELECT url, bytes, member FROM fec_sources WHERE cycle=?1 AND sha256=?2",
        params![cycle, digest],
        |row| {
            Ok(Source {
                cycle,
                sha256: digest.to_owned(),
                url: row.get(0)?,
                bytes: row.get(1)?,
                member: row.get(2)?,
            })
        },
    )
    .context("resolve the retained archive for this cycle and SHA-256")
}

pub(crate) fn finish_attempt(db: &Connection, id: i64, status: &str, output: &Value) -> Result<()> {
    db.execute(
        "UPDATE attempts SET status=?1, output=?2, finished_at=CURRENT_TIMESTAMP WHERE id=?3",
        params![status, output.to_string(), id],
    )?;
    Ok(())
}

pub fn inspect(state: &Path, run_id: i64) -> Result<Value> {
    let mut db = Connection::open_with_flags(
        state.join("codiak.sqlite3"),
        OpenFlags::SQLITE_OPEN_READ_ONLY,
    )?;
    db.busy_timeout(Duration::from_secs(5))?;
    let tx = db.transaction()?;
    let run: String = tx
        .query_row(
            "SELECT json_object('id',id,'actor',actor,'objective',objective,'full_granted',
            CASE WHEN full_granted THEN json('true') ELSE json('false') END,
            'status',status,'result',result,'started_at',started_at,'finished_at',finished_at)
         FROM runs WHERE id=?1",
            [run_id],
            |row| row.get(0),
        )
        .context("find run by ID")?;
    let mut statement = tx.prepare(
        "SELECT json_object('id',a.id,'capability',a.capability,'version',a.version,'arguments',json(a.arguments),
            'effect',a.effect,'policy_sha256',a.policy_sha256,'policy',p.source,'decision',a.decision,
            'status',a.status,'output',json(a.output),'started_at',a.started_at,'finished_at',a.finished_at,
            'service_call',CASE WHEN sc.attempt_id IS NOT NULL THEN json_object(
                'binding_digest',sb.config_digest,'input',sc.input_digest,'idempotency_key',sc.idempotency_key) END)
         FROM attempts a LEFT JOIN policies p ON a.policy_sha256=p.sha256
         LEFT JOIN service_calls sc ON sc.attempt_id=a.id
         LEFT JOIN service_bindings sb ON sb.id=sc.binding_id
         WHERE a.run_id=?1 ORDER BY a.id",
    )?;
    let mut attempts = Vec::new();
    for row in statement.query_map([run_id], |row| row.get::<_, String>(0))? {
        attempts.push(serde_json::from_str::<Value>(&row?)?);
    }
    Ok(json!({"run": serde_json::from_str::<Value>(&run)?, "attempts": attempts}))
}
