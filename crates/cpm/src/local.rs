use crate::diagnostics::{ScopeRefused, ensure_scope};
use std::fs::{self, File, OpenOptions};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};
use std::time::Duration;

use anyhow::{Context, Result, bail, ensure};
use cruntime::vact::{HostConfig, HostStats, VactHost};
use cruntime::{fec, sec};
use rusqlite::{
    Connection, OpenFlags, OptionalExtension, Transaction, TransactionBehavior, params,
};
use sact::{
    Capability, DEFAULT_JOIN_ROWS, DEFAULT_PROFILE_ROWS, Dataset, DatasetCatalogArgs,
    DocumentationArgs, DownloadArgs, JoinArgs, LinkArgs, MAX_JOIN_ROWS, MAX_PROFILE_ROWS,
    MAX_SAMPLE_ROWS, MAX_SOURCE_LINES, ProfileArgs, ProposeTableArgs, PublishTableArgs,
    QuerySaveArgs, ResultPageArgs, RunInspectArgs, RunListArgs, SearchArgs, Source,
    SourceLinesArgs, TableDefinition, ViewCatalogArgs, ViewSaveArgs,
};
use serde_json::{Value, json};

use crate::components::{put_reader, read_recorded};
use crate::datasets::{self, Denied};
use crate::diagnostics::{InvalidArguments, ensure_argument, error_output, parsed};
use crate::{documents, results, runs, threads, views};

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
    pub(crate) full_granted: bool,
}

impl Run {
    pub fn is_wallace(&self) -> bool {
        matches!(self.actor, Actor::Wallace)
    }
}

pub struct Coordinator {
    db: Mutex<Connection>,
    _state_lock: File,
    pub(crate) state: PathBuf,
    artifacts: PathBuf,
    max_download_bytes: u64,
    policy_sha256: String,
    pub(crate) component_policy_sha256: String,
    pub(crate) query_policy_sha256: String,
    /// Shared Vact host: one Wasmtime engine, the compiled cache, and the
    /// execution slots for every component call in this process.
    pub(crate) host: VactHost,
    /// Serializes async callers before they enter the blocking pool.
    pub(crate) db_gate: tokio::sync::Semaphore,
}

pub(crate) fn database_path(state: &Path) -> Result<PathBuf> {
    let current = state.join("grundyoke.sqlite3");
    let legacy = state.join("codiak.sqlite3");
    if !current.try_exists()? && legacy.try_exists()? {
        return Ok(legacy);
    }
    Ok(current)
}

pub(crate) struct PreparedState {
    pub(crate) db: Connection,
    state_lock: File,
    policy_sha256: String,
    component_policy_sha256: String,
    query_policy_sha256: String,
}

pub(crate) fn prepare_state(state: &Path) -> Result<PreparedState> {
    fs::create_dir_all(state)?;
    let state_lock = OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(false)
        .open(state.join("writer.lock"))?;
    state_lock
        .try_lock()
        .context("another Grundyoke process is using this state directory")?;
    remove_partial_files(state)?;
    let mut db = Connection::open(database_path(state)?)?;
    db.busy_timeout(Duration::from_secs(5))?;
    db.execute_batch("PRAGMA journal_mode=WAL; PRAGMA synchronous=FULL; PRAGMA foreign_keys=ON;")?;
    crate::sources::migrate(&mut db)?;
    let tx = db.transaction()?;
    tx.execute_batch(include_str!("schema.sql"))?;
    crate::results::migrate(&tx)?;
    crate::threads::migrate(&tx)?;
    crate::diagnostics::migrate(&tx)?;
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
    tx.execute(
        "INSERT OR IGNORE INTO policies VALUES(?1, ?2)",
        params![
            crules::dataset_policy_digest(),
            crules::LOCAL_DATASET_POLICY
        ],
    )?;
    tx.execute(
        "INSERT OR IGNORE INTO policies VALUES(?1, ?2)",
        params![crules::import_policy_digest(), crules::LOCAL_IMPORT_POLICY],
    )?;
    let query_policy_sha256 = crules::query_policy_digest();
    tx.execute(
        "INSERT OR IGNORE INTO policies VALUES(?1, ?2)",
        params![query_policy_sha256, crules::LOCAL_QUERY_POLICY],
    )?;
    tx.commit()?;
    datasets::migrate_rows(&mut db, state)?;
    Ok(PreparedState {
        db,
        state_lock,
        policy_sha256,
        component_policy_sha256,
        query_policy_sha256,
    })
}

/// Acquires the writer lock briefly to initialize the state directory, remove
/// partial `.tmp*` files, and mark any orphaned `running`/`queued` runs and
/// attempts as `interrupted`, then releases the writer lock.
pub fn recover(state: &Path) -> Result<()> {
    let _prepared = prepare_state(state)?;
    Ok(())
}

/// Why the model runtime would not dispatch a call.
pub enum Refusal {
    /// The tool was not offered for this turn.
    NotOffered(String),
    /// The arguments are not a JSON object.
    Malformed(String),
}

impl Coordinator {
    pub fn open(state: &Path, max_download_bytes: u64, host: HostConfig) -> Result<Self> {
        let host = VactHost::new(host)?;
        let prepared = prepare_state(state)?;
        Ok(Self {
            db: Mutex::new(prepared.db),
            _state_lock: prepared.state_lock,
            state: state.to_owned(),
            artifacts: state.join("archives"),
            max_download_bytes,
            policy_sha256: prepared.policy_sha256,
            component_policy_sha256: prepared.component_policy_sha256,
            query_policy_sha256: prepared.query_policy_sha256,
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

    /// Starts a prompt run (decision 0018): records the prompt, its thread
    /// (creating one when none is given), the profile and model it is
    /// admitted under, and the preamble digest, in one transaction.
    pub fn begin_prompt(
        &self,
        actor: Actor,
        objective: &str,
        full_granted: bool,
        prompt: &crate::threads::Prompt<'_>,
    ) -> Result<(Run, crate::threads::Admission)> {
        let mut db = self.lock()?;
        let tx = db.transaction()?;
        let (id, admission) =
            crate::threads::admit(&tx, actor.name(), objective, full_granted, prompt)?;
        tx.commit()?;
        Ok((
            Run {
                id,
                actor,
                full_granted,
            },
            admission,
        ))
    }

    /// Records how a run ended. A run that already has an outcome, such as an
    /// operator's cancellation, keeps it, and this returns an error.
    pub fn finish(&self, run: &Run, success: bool, output: &str) -> Result<()> {
        let status = if success { "completed" } else { "failed" };
        let db = self
            .db
            .lock()
            .map_err(|_| anyhow::anyhow!("CPM state lock poisoned"))?;
        let recorded = db.execute(
            "UPDATE runs SET status=?1, result=?2, finished_at=CURRENT_TIMESTAMP
             WHERE id=?3 AND status='running'",
            params![status, output, run.id],
        )?;
        ensure!(
            recorded == 1,
            "run {} already has a recorded outcome; {status} was not recorded",
            run.id
        );
        Ok(())
    }

    /// Marks a run as started with nobody watching, with the most bytes of
    /// rows it may publish whole without asking (decision 0034, D1c).
    pub fn mark_unattended(&self, run: &Run, budget_bytes: u64) -> Result<()> {
        self.lock()?.execute(
            "INSERT INTO unattended_runs(run_id, budget_bytes) VALUES(?1, ?2)",
            params![run.id, i64::try_from(budget_bytes).unwrap_or(i64::MAX)],
        )?;
        Ok(())
    }

    fn full_publication(
        &self,
        db: &Connection,
        run: &Run,
        arguments: &Value,
        attempt: i64,
    ) -> Result<crate::imports::Gate> {
        let args: PublishTableArgs = parsed(serde_json::from_value(arguments.clone()))?;
        row_limit(args.full, args.max_rows)?;
        let source = resolve_source(db, args.cycle, &args.sha256)?;
        let definition = datasets::definition(db, args.definition)?;
        ensure_argument!(
            definition.status == "validated"
                && definition.definition.name == fec::table_name(source.dataset),
            "publication needs a validated definition of {}",
            fec::table_name(source.dataset)
        );
        crate::imports::gate(
            db,
            run.id,
            run.actor.name(),
            run.full_granted,
            attempt,
            &crate::imports::Wanted {
                definition: definition.id,
                dataset: source.dataset.name(),
                scope: source.cycle.to_string(),
                source_sha256: &source.sha256,
                member: &source.member,
                normalizer: fec::lines::revision(),
                archive_bytes: source.bytes,
                member_bytes: fec::member_bytes(&self.artifacts, &source)?,
            },
        )
    }

    /// Records a call the model runtime refused before it reached any tool:
    /// a name that was not offered, or arguments that are not a JSON object.
    /// Nothing runs.
    pub fn refuse(&self, run: &Run, tool: &str, arguments: &str, refusal: Refusal) -> Result<i64> {
        let db = self
            .db
            .lock()
            .map_err(|_| anyhow::anyhow!("CPM state lock poisoned"))?;
        let (status, output) = match refusal {
            Refusal::NotOffered(reason) => ("denied", serde_json::json!({"error": reason})),
            Refusal::Malformed(reason) => (
                "failed",
                serde_json::json!({"error": reason, "error_kind": "invalid_arguments"}),
            ),
        };
        let arguments = serde_json::from_str(arguments)
            .unwrap_or_else(|_| serde_json::Value::String(arguments.to_owned()));
        crate::diagnostics::record_refused(
            &db,
            run.id,
            tool,
            &arguments,
            &self.policy_sha256,
            status,
            &output,
        )
    }

    /// Runs a built-in capability under CPM's lock, in one transaction that
    /// also completes the attempt. `dataset_query` runs outside the lock
    /// through [`Coordinator::query_dataset`] instead.
    pub fn call(&self, run: &Run, capability: Capability, arguments: Value) -> Result<Value> {
        ensure!(
            capability != Capability::DatasetQuery,
            "dataset_query is supervised by Coordinator::query_dataset"
        );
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

        let full_requested = capability == Capability::PublishTable
            && arguments.get("full").and_then(Value::as_bool) == Some(true);
        // A full publication may be allowed for this one call by the
        // operator's approval or the unattended budget (decision 0034, D1).
        let mut granted = run.full_granted;
        let mut grant_reason = None;
        if full_requested {
            match self.full_publication(&db, run, &arguments, attempt_id) {
                Ok(gate) if gate.allowed => {
                    granted = true;
                    grant_reason = Some(match gate.request {
                        Some(id) => format!("{} (import request {id})", gate.reason),
                        None => gate.reason,
                    });
                }
                Ok(gate) => {
                    finish_attempt(
                        &db,
                        attempt_id,
                        "denied",
                        &json!({"error": gate.reason, "import_request_id": gate.request}),
                    )?;
                    bail!("attempt {attempt_id} denied: {}", gate.reason);
                }
                Err(error) => {
                    finish_attempt(&db, attempt_id, "failed", &error_output(&error))?;
                    return Err(error.context(format!("attempt {attempt_id}")));
                }
            }
        }
        let run = &Run {
            id: run.id,
            actor: run.actor,
            full_granted: granted,
        };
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
                    params![
                        match &grant_reason {
                            Some(why) => format!("{}; full import: {why}", decision.reason),
                            None => decision.reason.clone(),
                        },
                        attempt_id
                    ],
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

        let result = self.execute(&mut db, run, capability, arguments, attempt_id);
        if let Err(error) = &result
            && let Some(denied) = error.downcast_ref::<Denied>()
        {
            finish_attempt(
                &db,
                attempt_id,
                "denied",
                &json!({"error": denied.to_string(), "dataset_policy": denied.evidence}),
            )?;
            bail!("attempt {attempt_id} {denied}");
        }
        if let Err(error) = &result
            && error.downcast_ref::<ScopeRefused>().is_some()
        {
            finish_attempt(&db, attempt_id, "denied", &error_output(error))?;
            bail!("attempt {attempt_id} denied: {error}");
        }
        if let Err(error) = &result {
            finish_attempt(&db, attempt_id, "failed", &error_output(error))?;
        }
        result.with_context(|| format!("attempt {attempt_id}"))
    }

    fn execute(
        &self,
        db: &mut Connection,
        run: &Run,
        capability: Capability,
        arguments: Value,
        attempt: i64,
    ) -> Result<Value> {
        match capability {
            Capability::Search => {
                let args: SearchArgs = parsed(serde_json::from_value(arguments))?;
                let catalog = fec::search(args.dataset, args.cycle)?;
                complete(db, attempt, |_| Ok(json!(catalog)))
            }
            Capability::Documentation => {
                let args: DocumentationArgs = parsed(serde_json::from_value(arguments))?;
                self.documentation(db, args.dataset, attempt)
            }
            Capability::Download => {
                // Download before opening the SQL transaction. Its content-addressed
                // file is published first, then made visible as a source by SQL.
                let args: DownloadArgs = parsed(serde_json::from_value(arguments))?;
                let source = fec::download(
                    &self.artifacts,
                    args.dataset,
                    args.cycle,
                    self.max_download_bytes,
                )?;
                complete(db, attempt, |tx| {
                    tx.execute(
                        "INSERT OR IGNORE INTO fec_sources(dataset, cycle, sha256, url, bytes, member)
                         VALUES(?1,?2,?3,?4,?5,?6)",
                        params![
                            source.dataset.name(),
                            source.cycle,
                            source.sha256,
                            source.url,
                            source.bytes,
                            source.member
                        ],
                    )?;
                    Ok(json!(source))
                })
            }
            Capability::Profile => {
                let args: ProfileArgs = parsed(serde_json::from_value(arguments))?;
                let rows = args.max_rows.unwrap_or(DEFAULT_PROFILE_ROWS);
                ensure_argument!(
                    (1..=MAX_PROFILE_ROWS).contains(&rows),
                    "max_rows must be between 1 and {MAX_PROFILE_ROWS}"
                );
                complete(db, attempt, |tx| {
                    let source = resolve_source(tx, args.cycle, &args.sha256)?;
                    Ok(json!(fec::profile(&self.artifacts, &source, rows)?))
                })
            }
            Capability::ProposeTable => {
                let args: ProposeTableArgs = parsed(serde_json::from_value(arguments))?;
                complete(db, attempt, |tx| self.propose(tx, run, args, attempt))
            }
            Capability::PublishTable => {
                let args: PublishTableArgs = parsed(serde_json::from_value(arguments))?;
                let limit = row_limit(args.full, args.max_rows)?;
                let source = resolve_source(db, args.cycle, &args.sha256)?;
                let definition = datasets::definition(db, args.definition)?;
                let table = fec::table_name(source.dataset);
                ensure!(
                    definition.definition.name == table,
                    "definition {} describes {}, but archive {} is {}",
                    definition.id,
                    definition.definition.name,
                    source.sha256,
                    table
                );
                let publication = datasets::Publication {
                    definition: &definition,
                    scope: source.cycle.to_string(),
                    source_sha256: &source.sha256,
                    source_url: &source.url,
                    member: &source.member,
                    normalizer: fec::lines::revision(),
                    limit,
                    operation: args.operation,
                    actor: run.actor.name(),
                    full_granted: run.full_granted,
                    attempt,
                };
                let authorized = datasets::authorize(&publication)?;
                complete(db, attempt, |tx| {
                    datasets::publish(tx, &self.state, &publication, authorized, |visit| {
                        fec::lines::each_record(&self.artifacts, &source, limit, visit)
                    })
                })
            }
            Capability::DatasetCatalog => {
                let args: DatasetCatalogArgs = parsed(serde_json::from_value(arguments))?;
                let scope = threads::discovery_scope(db, run.id, run.actor)?;
                complete(db, attempt, |tx| {
                    results::catalog(&self.state, tx, &args, scope)
                })
            }
            Capability::RunList => {
                let mut args: RunListArgs = parsed(serde_json::from_value(arguments))?;
                if matches!(run.actor, Actor::Wallace) {
                    let own: Option<i64> =
                        db.query_row("SELECT thread_id FROM runs WHERE id=?", [run.id], |r| {
                            r.get(0)
                        })?;
                    ensure_scope!(
                        args.thread.is_none() || args.thread == own,
                        "run_list is scoped to the active thread"
                    );
                    args.thread = own;
                }
                complete(db, attempt, |tx| runs::list(tx, &args))
            }
            Capability::RunInspect => {
                let args: RunInspectArgs = parsed(serde_json::from_value(arguments))?;
                if matches!(run.actor, Actor::Wallace) {
                    ensure_scope!(db.prepare("SELECT 1 FROM runs a JOIN runs b ON a.thread_id=b.thread_id WHERE a.id=? AND b.id=?")?.exists([run.id,args.run])?,
                        "run_inspect is scoped to the active thread");
                }
                complete(db, attempt, |tx| runs::inspect(tx, &args))
            }
            Capability::QuerySave => {
                let args: QuerySaveArgs = parsed(serde_json::from_value(arguments))?;
                let scope = threads::discovery_scope(db, run.id, run.actor)?;
                complete(db, attempt, |tx| {
                    results::save_query(tx, &args, attempt, scope)
                })
            }
            Capability::ResultPage => {
                let args: ResultPageArgs = parsed(serde_json::from_value(arguments))?;
                complete(db, attempt, |tx| results::page(&self.state, tx, &args))
            }
            Capability::NoteRead | Capability::NoteWrite => complete(db, attempt, |tx| {
                crate::memory::tool(tx, run.id, attempt, capability, arguments)
            }),
            Capability::ViewSave => {
                let args: ViewSaveArgs = parsed(serde_json::from_value(arguments))?;
                complete(db, attempt, |tx| views::save(tx, &args, run.id, attempt))
            }
            Capability::ViewCatalog => {
                let args: ViewCatalogArgs = parsed(serde_json::from_value(arguments))?;
                let scope = threads::discovery_scope(db, run.id, run.actor)?;
                complete(db, attempt, |tx| views::catalog(tx, &args, scope))
            }
            Capability::DatasetQuery => unreachable!("refused at the start of call"),
            Capability::SecCompanyConcept => {
                let fetched = sec::fetch(parsed(serde_json::from_value(arguments))?)?;
                let (digest, bytes) = put_reader(&self.state, &mut fetched.bytes.as_slice())?;
                let digest = cruntime::vact::label(&digest);
                complete(db, attempt, |tx| {
                    tx.execute(
                        "INSERT OR IGNORE INTO artifacts(digest, bytes, origin) VALUES(?1, ?2, ?3)",
                        params![digest, bytes, fetched.url],
                    )?;
                    let mut result = serde_json::to_value(fetched.result)?;
                    result["source"] =
                        json!({"url": fetched.url, "digest": digest, "bytes": bytes});
                    Ok(result)
                })
            }
            Capability::Link => {
                let args: LinkArgs = parsed(serde_json::from_value(arguments))?;
                complete(db, attempt, |tx| {
                    datasets::link(
                        tx,
                        &self.state,
                        args.left_revision,
                        &args.left_field,
                        args.right_revision,
                        &args.right_field,
                        attempt,
                    )
                })
            }
            Capability::Join => {
                let args: JoinArgs = parsed(serde_json::from_value(arguments))?;
                let limit = args.limit.unwrap_or(DEFAULT_JOIN_ROWS);
                ensure_argument!(
                    (1..=MAX_JOIN_ROWS).contains(&limit),
                    "limit must be between 1 and {MAX_JOIN_ROWS}"
                );
                complete(db, attempt, |tx| {
                    datasets::rejoin(tx, &self.state, args, limit)
                })
            }
            Capability::SourceLines => {
                let args: SourceLinesArgs = parsed(serde_json::from_value(arguments))?;
                let count = args.count.unwrap_or(1);
                ensure_argument!(
                    (1..=MAX_SOURCE_LINES).contains(&count),
                    "count must be between 1 and {MAX_SOURCE_LINES}"
                );
                complete(db, attempt, |tx| {
                    check_sha256(&args.sha256)?;
                    let cycle: u16 = tx
                        .query_row(
                            "SELECT cycle FROM fec_sources WHERE sha256=?1",
                            [&args.sha256],
                            |row| row.get(0),
                        )
                        .context("Grundyoke holds no retained FEC archive with this SHA-256")?;
                    let source = resolve_source(tx, cycle, &args.sha256)?;
                    let lines = fec::lines::read_lines(&self.artifacts, &source, args.line, count)?;
                    Ok(json!({
                        "dataset": source.dataset,
                        "cycle": source.cycle,
                        "sha256": source.sha256,
                        "url": source.url,
                        "member": source.member,
                        "lines": lines.into_iter().map(|(line, text)| json!({"line": line, "text": text})).collect::<Vec<_>>(),
                    }))
                })
            }
            Capability::ArtifactRead => {
                let args = parsed(serde_json::from_value(arguments))?;
                complete(db, attempt, |tx| documents::read(&self.state, tx, args))
            }
            Capability::ArtifactSearch => {
                let args = parsed(serde_json::from_value(arguments))?;
                let scope = threads::discovery_scope(db, run.id, run.actor)?;
                let tx = db.transaction()?;
                let search =
                    documents::search(&self.state, &tx, args, scope, documents::SEARCH_LIMITS)?;
                let output = json!({"attempt_id": attempt, "result": search.result});
                // The receipt also keeps what was scanned, which the caller
                // does not need to read.
                let mut receipt = output.clone();
                receipt["search"] = search.record;
                finish_attempt(&tx, attempt, "completed", &receipt)?;
                tx.commit()?;
                Ok(output)
            }
        }
    }

    /// Retains a dataset's official description page and header file as
    /// artifacts, then parses the retained bytes.
    fn documentation(&self, db: &mut Connection, dataset: Dataset, attempt: i64) -> Result<Value> {
        let fetched = fec::docs::fetch(dataset)?;
        let documentation = fec::docs::parse(&fetched.header, &fetched.description)?;
        let (description, description_bytes) =
            put_reader(&self.state, &mut &fetched.description[..])?;
        let (header, header_bytes) = put_reader(&self.state, &mut &fetched.header[..])?;
        let description = cruntime::vact::label(&description);
        let header = cruntime::vact::label(&header);
        complete(db, attempt, |tx| {
            for (digest, bytes, url) in [
                (&description, description_bytes, &fetched.description_url),
                (&header, header_bytes, &fetched.header_url),
            ] {
                tx.execute(
                    "INSERT OR IGNORE INTO artifacts(digest, bytes, origin) VALUES(?1, ?2, ?3)",
                    params![digest, bytes, url],
                )?;
            }
            tx.execute(
                "INSERT OR IGNORE INTO fec_documentation(dataset, description_url, description_digest,
                    header_url, header_digest, fields) VALUES(?1, ?2, ?3, ?4, ?5, ?6)",
                params![
                    dataset.name(),
                    fetched.description_url,
                    description,
                    fetched.header_url,
                    header,
                    documentation.fields.len()
                ],
            )?;
            let id: i64 = tx.query_row(
                "SELECT id FROM fec_documentation WHERE dataset=?1 AND description_digest=?2 AND header_digest=?3",
                params![dataset.name(), description, header],
                |row| row.get(0),
            )?;
            Ok(json!({
                "documentation_id": id,
                "dataset": dataset,
                "table": fec::table_name(dataset),
                "description": {"url": fetched.description_url, "digest": description, "bytes": description_bytes},
                "header": {"url": fetched.header_url, "digest": header, "bytes": header_bytes},
                "header_names": documentation.header,
                "fields": documentation.fields,
            }))
        })
    }

    /// Checks a proposed definition against the most recently retained
    /// documentation for the archive's dataset and a profile of the archive,
    /// and records the definition and the check either way.
    fn propose(
        &self,
        tx: &Transaction<'_>,
        run: &Run,
        args: ProposeTableArgs,
        attempt: i64,
    ) -> Result<Value> {
        let source = resolve_source(tx, args.cycle, &args.sha256)?;
        let (documentation_id, description_url, description, header_url, header): (
            i64,
            String,
            String,
            String,
            String,
        ) = tx
            .query_row(
                "SELECT id, description_url, description_digest, header_url, header_digest
                 FROM fec_documentation WHERE dataset=?1 ORDER BY id DESC LIMIT 1",
                [source.dataset.name()],
                |row| {
                    Ok((
                        row.get(0)?,
                        row.get(1)?,
                        row.get(2)?,
                        row.get(3)?,
                        row.get(4)?,
                    ))
                },
            )
            .optional()?
            .with_context(|| {
                format!(
                    "retain the {} documentation with fec_documentation first",
                    source.dataset.name()
                )
            })?;
        let documentation = fec::docs::parse(
            &read_recorded(&self.state, tx, &header)?,
            &read_recorded(&self.state, tx, &description)?,
        )?;
        let definition = TableDefinition {
            name: fec::table_name(source.dataset),
            fields: args.fields,
            key: args.key,
        };
        let report = fec::check_proposal(
            &definition,
            &documentation,
            &self.artifacts,
            &source,
            MAX_PROFILE_ROWS,
        )?;
        let evidence = json!({
            "documentation": {
                "id": documentation_id,
                "description": {"url": description_url, "digest": description},
                "header": {"url": header_url, "digest": header},
            },
            "source": {"dataset": source.dataset, "cycle": source.cycle, "sha256": source.sha256, "member": source.member},
            "checked_by": "cruntime::fec::check_proposal",
        });
        let (id, digest, check) = datasets::record_check(
            tx,
            &definition,
            attempt,
            run.actor.name(),
            &evidence,
            &report.evidence,
            report.passed,
        )?;
        let profile = &report.evidence["profile"];
        Ok(json!({
            "definition_id": id,
            "check_id": check,
            "table": definition.name,
            "digest": digest,
            "status": if report.passed { "validated" } else { "rejected" },
            "key": report.evidence["key"],
            "profiled_rows": profile["rows"],
            "profile_complete": profile["complete"],
            "documentation": evidence["documentation"],
            "problems": report.evidence["problems"],
        }))
    }
}

/// Runs `work` in one transaction that also completes the attempt.
fn complete(
    db: &mut Connection,
    attempt: i64,
    work: impl FnOnce(&Transaction<'_>) -> Result<Value>,
) -> Result<Value> {
    let tx = db.transaction()?;
    let output = json!({"attempt_id": attempt, "result": work(&tx)?});
    finish_attempt(&tx, attempt, "completed", &output)?;
    tx.commit()?;
    Ok(output)
}

/// The rows a publication covers: `None` for every row. Coverage has no
/// default, because a silent sample used as a reference table would turn into
/// misses in every later link.
pub(crate) fn row_limit(full: bool, max_rows: Option<u64>) -> Result<Option<u64>> {
    if full {
        ensure_argument!(max_rows.is_none(), "full and max_rows cannot be combined");
        return Ok(None);
    }
    let limit = max_rows.ok_or_else(|| {
        InvalidArguments("state the coverage: max_rows for a sample, or full for every row".into())
    })?;
    ensure_argument!(
        (1..=MAX_SAMPLE_ROWS).contains(&limit),
        "max_rows must be between 1 and {MAX_SAMPLE_ROWS}"
    );
    Ok(Some(limit))
}

fn check_sha256(digest: &str) -> Result<()> {
    ensure_argument!(
        digest.len() == 64
            && digest
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)),
        "sha256 must be a lowercase SHA-256 returned by fec_download"
    );
    Ok(())
}

fn resolve_source(db: &Connection, cycle: u16, digest: &str) -> Result<Source> {
    check_sha256(digest)?;
    let (dataset, source) = db
        .query_row(
            "SELECT dataset, url, bytes, member FROM fec_sources WHERE cycle=?1 AND sha256=?2",
            params![cycle, digest],
            |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    Source {
                        dataset: Dataset::default(),
                        cycle,
                        sha256: digest.to_owned(),
                        url: row.get(1)?,
                        bytes: row.get(2)?,
                        member: row.get(3)?,
                    },
                ))
            },
        )
        .optional()?
        .ok_or_else(|| {
            // A digest or cycle no download returned.
            InvalidArguments(
                "resolve the retained archive for this cycle and SHA-256: no download has them"
                    .into(),
            )
        })?;
    Ok(Source {
        dataset: Dataset::parse(&dataset)
            .with_context(|| format!("unknown FEC dataset {dataset:?}"))?,
        ..source
    })
}

/// Removes partial downloads and staged artifacts left by a writer that was
/// stopped or cancelled. Only the holder of the writer lock calls this, so
/// no live process owns them.
fn remove_partial_files(state: &Path) -> Result<()> {
    for directory in [
        state.join("archives"),
        state.join("artifacts").join(".incoming"),
    ] {
        let Ok(entries) = fs::read_dir(&directory) else {
            continue;
        };
        for entry in entries {
            let entry = entry?;
            if entry.file_name().to_string_lossy().starts_with(".tmp")
                && entry.file_type()?.is_file()
            {
                fs::remove_file(entry.path())?;
            }
        }
    }
    Ok(())
}

/// Records an attempt's outcome. An attempt that already has one, such as an
/// operator's cancellation, keeps it: the error rolls back the caller's
/// transaction, and any output rows written in it.
pub(crate) fn finish_attempt(db: &Connection, id: i64, status: &str, output: &Value) -> Result<()> {
    let recorded = db.execute(
        "UPDATE attempts SET status=?1, output=?2, finished_at=CURRENT_TIMESTAMP
         WHERE id=?3 AND status IN ('queued', 'running')",
        params![status, output.to_string(), id],
    )?;
    ensure!(
        recorded == 1,
        "attempt {id} already has a recorded outcome; {status} was not recorded"
    );
    Ok(())
}

/// Checks that supervised work may still start or publish: its attempt is in
/// `expected` status and its run has not ended. Work that ran outside the
/// database lock calls this inside the transaction that commits its rows.
pub(crate) fn ensure_unsettled(db: &Connection, attempt: i64, expected: &str) -> Result<()> {
    let (status, run): (String, String) = db.query_row(
        "SELECT a.status, r.status FROM attempts a JOIN runs r ON r.id=a.run_id WHERE a.id=?1",
        [attempt],
        |row| Ok((row.get(0)?, row.get(1)?)),
    )?;
    ensure!(
        status == expected && run == "running",
        "attempt {attempt} is recorded {status} in a {run} run; its late work was not recorded"
    );
    Ok(())
}

/// Records that the operator stopped a run before it finished.
///
/// This opens its own connection because the coordinator's connection may be
/// held by the attempt being stopped. The caller exits the process
/// afterwards, so SQLite rolls back any work an attempt had not committed.
/// An attempt that commits before the exit keeps its own final status.
/// Returns false if the run had already ended.
pub fn cancel(state: &Path, run_id: i64, reason: &str) -> Result<bool> {
    let mut db =
        Connection::open_with_flags(database_path(state)?, OpenFlags::SQLITE_OPEN_READ_WRITE)?;
    db.busy_timeout(Duration::from_secs(5))?;
    db.execute_batch("PRAGMA synchronous=FULL;")?;
    let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let cancelled = tx.execute(
        "UPDATE runs SET status='cancelled', result=?2, finished_at=CURRENT_TIMESTAMP
         WHERE id=?1 AND status='running'",
        params![run_id, reason],
    )? == 1;
    if cancelled {
        tx.execute(
            "UPDATE attempts SET status='cancelled', output=?2, finished_at=CURRENT_TIMESTAMP
             WHERE run_id=?1 AND status IN ('queued', 'running')",
            params![run_id, json!({ "error": reason }).to_string()],
        )?;
    }
    tx.commit()?;
    Ok(cancelled)
}

/// Inspects one persisted run from a read-only connection, returning `None`
/// when no run exists with `run_id`.
pub fn try_inspect(state: &Path, run_id: i64) -> Result<Option<Value>> {
    let mut db =
        Connection::open_with_flags(database_path(state)?, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    db.busy_timeout(Duration::from_secs(5))?;
    let tx = db.transaction()?;
    let admission = if crate::threads::migrated(&tx)? {
        ",'thread_id',thread_id,'model',model,'model_override',
            CASE model_override WHEN 1 THEN json('true') WHEN 0 THEN json('false') END,
            'profile_sha256',profile_sha256,'preamble_sha256',preamble_sha256"
    } else {
        ",'thread_id',NULL,'model',NULL,'model_override',NULL,'profile_sha256',NULL,'preamble_sha256',NULL"
    };
    let Some(run) = tx
        .query_row(
            &format!("SELECT json_object('id',id,'actor',actor,'objective',objective,'full_granted',
            CASE WHEN full_granted THEN json('true') ELSE json('false') END,
            'status',status,'result',result,'started_at',started_at,'finished_at',finished_at{admission})
         FROM runs WHERE id=?1"),
            [run_id],
            |row| row.get::<_, String>(0),
        )
        .optional()?
    else {
        return Ok(None);
    };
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
    let mut record = serde_json::from_str::<Value>(&run)?;
    record["input"] = crate::memory::receipt(&tx, run_id, true)?;
    Ok(Some(json!({
        "run": record,
        "attempts": attempts,
        "datasets": datasets::evidence(&tx, run_id)?,
    })))
}

pub fn inspect(state: &Path, run_id: i64) -> Result<Value> {
    try_inspect(state, run_id)?.context("find run by ID")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cancel_records_the_run_and_its_unfinished_attempts() -> Result<()> {
        let directory = tempfile::tempdir()?;
        let db = Connection::open(directory.path().join("grundyoke.sqlite3"))?;
        db.execute_batch(include_str!("schema.sql"))?;
        db.execute_batch(
            "INSERT INTO runs(actor, objective, full_granted) VALUES('wallace', 'q', 0);
             INSERT INTO attempts(run_id, capability, version, arguments, effect, status, output)
                 VALUES(1, 'fec_search', '0', '{}', 'network_read', 'completed', '{}');
             INSERT INTO attempts(run_id, capability, version, arguments, effect)
                 VALUES(1, 'fec_download', '0', '{}', 'retain_source');",
        )?;
        assert!(cancel(
            directory.path(),
            1,
            "cancelled by the operator (SIGTERM)"
        )?);
        let report = inspect(directory.path(), 1)?;
        assert_eq!(report["run"]["status"], "cancelled");
        assert_eq!(
            report["run"]["result"],
            "cancelled by the operator (SIGTERM)"
        );
        assert_eq!(report["attempts"][0]["status"], "completed");
        assert_eq!(report["attempts"][1]["status"], "cancelled");
        assert_eq!(
            report["attempts"][1]["output"]["error"],
            "cancelled by the operator (SIGTERM)"
        );
        // A run that already ended keeps its outcome.
        assert!(!cancel(directory.path(), 1, "again")?);
        assert_eq!(
            inspect(directory.path(), 1)?["run"]["result"],
            "cancelled by the operator (SIGTERM)"
        );
        Ok(())
    }
}
