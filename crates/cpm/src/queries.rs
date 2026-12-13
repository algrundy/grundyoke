//! Read-only queries of published revisions and saved results
//! (`dataset_query`).
//!
//! ## A query
//!
//! 1. **Admission**, one short transaction: insert a `queued` attempt with
//!    the request, then resolve from CPM's records the statement (inline or
//!    a saved query), the dialect's installed executor, and the source (a
//!    revision or a saved result). Evaluate `policies/local-queries.star` on
//!    those facts and record the decision. A malformed request, unknown
//!    source, or uninstalled dialect commits the attempt as `failed`; a
//!    policy refusal commits it as `denied`.
//! 2. Wait for a runtime execution slot with no lock held, then mark the
//!    attempt `running` in a short transaction.
//! 3. **Execution** on the blocking pool through the dialect's
//!    [`QueryExecutor`](cruntime::analytical::query::QueryExecutor), with no
//!    CPM lock and no SQLite transaction open. With `save`, the executor
//!    writes the whole result to `artifacts/.incoming/.tmp-result-<attempt>.parquet`,
//!    and it is then streamed into the content-addressed store, still outside
//!    any transaction. `inspect`, `run_list`, `run_inspect`, and `cancel` stay
//!    responsive meanwhile.
//! 4. **Completion**, one short transaction: commit the receipt as the
//!    attempt's output, and for a saved result its `artifacts` and
//!    `query_results` rows. A statement the executor refuses for reaching
//!    outside the source is `denied`; a timeout, SQL error, or a result over
//!    the saved bound is `failed`. Either way the output keeps the
//!    statement, the source, its coverage, and the limits.
//!
//! A process that stops during execution leaves the attempt `running`; the
//! next writer marks it `interrupted`, as for every other attempt, and
//! removes the partial `.tmp` file.

use std::fs::{self, File};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use anyhow::{Context, Result, bail, ensure};
use cruntime::analytical::query::{self, FailureKind, Limits, Request, Source};
use rusqlite::{Connection, OptionalExtension, params};
use sact::{
    Capability, DEFAULT_DIALECT, DEFAULT_QUERY_ROWS, DEFAULT_QUERY_TIMEOUT_SECONDS,
    DEFAULT_SAVE_PREVIEW_ROWS, DatasetQueryArgs, MAX_LABEL_CHARS, MAX_QUERY_ROWS,
    MAX_QUERY_TIMEOUT_SECONDS, QUERY_RELATION,
};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use crate::components::put_reader;
use crate::local::{Actor, Coordinator, Run, finish_attempt};
use crate::results::{SavedQuery, SavedResult, coverage_of};

const VERSION: &str = "0.2.0";

struct Admitted {
    attempt_id: i64,
    dialect: String,
    sql: String,
    source: Source,
    limits: Limits,
    save: Option<SavePlan>,
    /// What the receipt pins, whatever the outcome.
    pinned: Value,
}

/// Where a saved result is written, and what its record will say.
struct SavePlan {
    path: PathBuf,
    label: Option<String>,
    source_revision: Option<i64>,
    source_result: Option<i64>,
    source_note: String,
}

/// What the executor produced, with a saved file already retained.
struct Executed {
    outcome: std::result::Result<query::Output, query::Failure>,
    retained: Option<(String, u64)>,
}

impl Coordinator {
    /// Supervises one `dataset_query` call. See the module documentation
    /// for the transaction boundaries.
    pub async fn query_dataset(self: &Arc<Self>, run: &Run, arguments: Value) -> Result<Value> {
        let (run_id, actor) = (run.id, run.actor);
        let admitted = self
            .blocking(move |this, db| this.admit_query(db, run_id, actor, arguments))
            .await?;
        let attempt_id = admitted.attempt_id;

        let slot = self.host.acquire().await;
        self.blocking(move |_, db| {
            db.execute(
                "UPDATE attempts SET status='running' WHERE id=?1 AND status='queued'",
                [attempt_id],
            )?;
            Ok(())
        })
        .await?;
        let state = self.state.clone();
        let (dialect, source, sql, limits, save_path) = (
            admitted.dialect.clone(),
            admitted.source.clone(),
            admitted.sql.clone(),
            admitted.limits.clone(),
            admitted.save.as_ref().map(|plan| plan.path.clone()),
        );
        // Execution and retention of a saved file hold no CPM lock and no
        // SQLite transaction.
        let executed = tokio::task::spawn_blocking(move || -> Result<Executed> {
            let executor = query::installed()
                .get(&dialect)
                .context("the admitted dialect is no longer installed")?;
            let outcome = executor.run(&Request {
                state: &state,
                source: &source,
                relation: QUERY_RELATION,
                sql: &sql,
                limits: &limits,
                save: save_path.as_deref(),
            });
            let retained = match (&outcome, &save_path) {
                (Ok(_), Some(path)) => {
                    let (digest, bytes) = put_reader(&state, &mut File::open(path)?)?;
                    let _ = fs::remove_file(path);
                    Some((cruntime::vact::label(&digest), bytes))
                }
                _ => None,
            };
            Ok(Executed { outcome, retained })
        })
        .await;
        drop(slot);
        self.blocking(move |_, db| complete(db, admitted, executed))
            .await
    }

    fn admit_query(
        &self,
        db: &mut Connection,
        run_id: i64,
        actor: Actor,
        arguments: Value,
    ) -> Result<Admitted> {
        let capability = Capability::DatasetQuery;
        let tx = db.transaction()?;
        let active: bool = tx.query_row(
            "SELECT status='running' FROM runs WHERE id=?1",
            [run_id],
            |row| row.get(0),
        )?;
        ensure!(active, "this run has ended");
        tx.execute(
            "INSERT INTO attempts(run_id, capability, version, arguments, effect, policy_sha256, status)
             VALUES(?1, ?2, ?3, ?4, ?5, ?6, 'queued')",
            params![
                run_id,
                capability.name(),
                VERSION,
                arguments.to_string(),
                capability.effect(),
                self.query_policy_sha256
            ],
        )?;
        let attempt_id = tx.last_insert_rowid();

        let resolved = (|| -> Result<_> {
            let args: DatasetQueryArgs = serde_json::from_value(arguments)?;
            let max_rows = args.max_rows.unwrap_or(if args.save {
                DEFAULT_SAVE_PREVIEW_ROWS
            } else {
                DEFAULT_QUERY_ROWS
            });
            ensure!(
                (1..=MAX_QUERY_ROWS).contains(&max_rows),
                "max_rows must be between 1 and {MAX_QUERY_ROWS}; it only limits the rows shown in this response, and save keeps every row of the result whatever max_rows is"
            );
            let timeout = args
                .timeout_seconds
                .unwrap_or(DEFAULT_QUERY_TIMEOUT_SECONDS);
            ensure!(
                (1..=MAX_QUERY_TIMEOUT_SECONDS).contains(&timeout),
                "timeout_seconds must be between 1 and {MAX_QUERY_TIMEOUT_SECONDS}"
            );
            if let Some(label) = &args.label {
                ensure!(
                    label.chars().count() <= MAX_LABEL_CHARS,
                    "label must be at most {MAX_LABEL_CHARS} characters"
                );
                ensure!(args.save, "label names a saved result; set save to true");
            }
            let (sql, saved_query, recorded_dialect) = match (&args.sql, &args.saved_query) {
                (Some(sql), None) => (sql.clone(), None, None),
                (None, Some(name)) => {
                    let saved = SavedQuery::latest(&tx, name)?;
                    let dialect = saved.dialect.clone();
                    (saved.sql.clone(), Some(saved), Some(dialect))
                }
                _ => bail!("give sql or saved_query, exactly one"),
            };
            let dialect = args
                .dialect
                .clone()
                .or(recorded_dialect)
                .unwrap_or_else(|| DEFAULT_DIALECT.to_owned());
            let installed = query::installed();
            let executor = installed.get(&dialect).with_context(|| {
                format!(
                    "dialect {dialect} is not installed; installed dialects: {}",
                    installed.dialects().join(", ")
                )
            })?;
            let source = match (args.revision, args.result) {
                (Some(revision), None) => Resolved::revision(&tx, revision)?,
                (None, Some(result)) => Resolved::result(&self.state, &tx, result)?,
                _ => bail!("give revision or result, exactly one"),
            };
            let reads = executor
                .descriptor()
                .reads
                .iter()
                .any(|engine| engine == source.engine);
            Ok((
                args,
                max_rows,
                timeout,
                sql,
                saved_query,
                dialect,
                source,
                reads,
            ))
        })();
        let (args, max_rows, timeout, sql, saved_query, dialect, source, reads) = match resolved {
            Ok(resolved) => resolved,
            Err(error) => {
                let error = format!("{error:#}");
                finish_attempt(&tx, attempt_id, "failed", &json!({"error": error}))?;
                tx.commit()?;
                bail!("attempt {attempt_id} failed: {error}");
            }
        };
        let limits = Limits::new(Duration::from_secs(timeout.into()), max_rows as usize);
        let mut pinned = json!({
            "query": {
                "dialect": dialect,
                "relation": QUERY_RELATION,
                "sql": sql,
                "sql_sha256": format!("{:x}", Sha256::digest(sql.as_bytes())),
            },
            "source": source.receipt,
            "coverage_note": source.coverage_note,
            "limits": limits,
            "save": args.save,
        });
        if let Some(saved) = &saved_query {
            pinned["query"]["saved_query"] = json!({
                "saved_query_id": saved.id,
                "name": saved.name,
                "version": saved.version,
            });
        }

        let facts = crules::Query {
            actor: actor.name(),
            effect: capability.effect(),
            source_kind: source.kind,
            source_status: &source.status,
            storage_engine: source.engine,
            dialect: &dialect,
            saves_result: args.save,
        };
        let decision = match crules::decide_query(&facts) {
            Ok(decision) => decision,
            Err(error) => {
                let error = format!("policy evaluation: {error:#}");
                finish_attempt(&tx, attempt_id, "failed", &json!({"error": error}))?;
                tx.commit()?;
                bail!("attempt {attempt_id} failed: {error}");
            }
        };
        tx.execute(
            "UPDATE attempts SET decision=?1 WHERE id=?2",
            params![decision.reason, attempt_id],
        )?;
        if !decision.allowed {
            let mut output = pinned;
            output["error"] = json!(format!("denied by query policy: {}", decision.reason));
            output["facts"] = json!({
                "source_kind": facts.source_kind,
                "source_status": facts.source_status,
                "storage_engine": facts.storage_engine,
                "dialect": facts.dialect,
                "saves_result": facts.saves_result,
            });
            finish_attempt(&tx, attempt_id, "denied", &output)?;
            tx.commit()?;
            bail!(
                "attempt {attempt_id} denied by query policy: {}",
                decision.reason
            );
        }
        let Some(query_source) = source.source.filter(|_| reads) else {
            let error = format!(
                "{} is stored in {}, which the {dialect} executor cannot read; dialects that can: {}",
                source.kind,
                if source.engine.is_empty() {
                    "no analytical storage"
                } else {
                    source.engine
                },
                query::installed().reading(source.engine).join(", ")
            );
            finish_attempt(&tx, attempt_id, "failed", &json!({"error": error}))?;
            tx.commit()?;
            bail!("attempt {attempt_id} failed: {error}");
        };
        let save = if args.save {
            let incoming = self.state.join("artifacts").join(".incoming");
            fs::create_dir_all(&incoming)?;
            Some(SavePlan {
                path: incoming.join(format!(".tmp-result-{attempt_id}.parquet")),
                label: args.label.clone(),
                source_revision: source.revision,
                source_result: source.result,
                source_note: source.coverage_note.clone(),
            })
        } else {
            None
        };
        tx.commit()?;
        Ok(Admitted {
            attempt_id,
            dialect,
            sql,
            source: query_source,
            limits,
            save,
            pinned,
        })
    }
}

fn complete(
    db: &mut Connection,
    admitted: Admitted,
    executed: std::result::Result<Result<Executed>, tokio::task::JoinError>,
) -> Result<Value> {
    let attempt_id = admitted.attempt_id;
    let tx = db.transaction()?;
    // A cancellation recorded meanwhile keeps its status. A file retained
    // for it stays in the content-addressed store without a result row.
    let status: String = tx.query_row(
        "SELECT status FROM attempts WHERE id=?1",
        [attempt_id],
        |row| row.get(0),
    )?;
    ensure!(
        status == "running",
        "attempt {attempt_id} was recorded {status} while its query ran"
    );
    let mut output = admitted.pinned;
    let failed = |message: String| query::Failure {
        kind: FailureKind::Failed,
        message,
        elapsed_ms: 0,
    };
    let (outcome, retained) = match executed {
        Ok(Ok(executed)) => (executed.outcome, executed.retained),
        Ok(Err(error)) => (
            Err(failed(format!("retain the saved result: {error:#}"))),
            None,
        ),
        Err(error) => (
            Err(failed(format!("the query worker stopped: {error}"))),
            None,
        ),
    };
    match outcome {
        Ok(result) => {
            let rows = result.rows.len();
            output["engine"] = json!(result.engine);
            output["columns"] = json!(result.columns);
            output["rows"] = json!(result.rows);
            output["row_count"] = json!(rows);
            output["truncated"] = json!(result.truncated);
            output["elapsed_ms"] = json!(result.elapsed_ms);
            if let (Some(plan), Some(saved), Some((digest, bytes))) =
                (&admitted.save, &result.saved, retained)
            {
                tx.execute(
                    "INSERT OR IGNORE INTO artifacts(digest, bytes, origin) VALUES(?1, ?2, ?3)",
                    params![digest, bytes, format!("dataset_query attempt {attempt_id}")],
                )?;
                let coverage = coverage_of(saved.rows, &plan.source_note);
                tx.execute(
                    "INSERT INTO query_results(attempt_id, digest, rows, bytes, columns, dialect, sql,
                         sql_sha256, source_revision, source_result, coverage_note, label)
                     VALUES(?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)",
                    params![
                        attempt_id,
                        digest,
                        saved.rows,
                        bytes,
                        json!(result.columns).to_string(),
                        admitted.dialect,
                        admitted.sql,
                        output["query"]["sql_sha256"].as_str(),
                        plan.source_revision,
                        plan.source_result,
                        coverage,
                        plan.label,
                    ],
                )?;
                let result_id = tx.last_insert_rowid();
                output["saved"] = json!({
                    "result_id": result_id,
                    "digest": digest,
                    "rows": saved.rows,
                    "bytes": bytes,
                    "label": plan.label,
                    "coverage_note": format!("saved result {result_id}: {coverage}"),
                });
            }
            let output = json!({"attempt_id": attempt_id, "result": output});
            finish_attempt(&tx, attempt_id, "completed", &output)?;
            tx.commit()?;
            Ok(output)
        }
        Err(failure) => {
            let status = if failure.kind == FailureKind::Refused {
                "denied"
            } else {
                "failed"
            };
            output["error"] = json!(failure.message);
            output["code"] = json!(failure.kind);
            output["elapsed_ms"] = json!(failure.elapsed_ms);
            finish_attempt(&tx, attempt_id, status, &output)?;
            tx.commit()?;
            bail!("attempt {attempt_id} {status}: {}", failure.message)
        }
    }
}

/// A query source resolved from CPM's records.
struct Resolved {
    kind: &'static str,
    status: String,
    engine: &'static str,
    /// None when a revision has no analytical table.
    source: Option<Source>,
    revision: Option<i64>,
    result: Option<i64>,
    coverage_note: String,
    receipt: Value,
}

impl Resolved {
    fn revision(db: &Connection, id: i64) -> Result<Self> {
        let revision = Revision::resolve(db, id)?;
        Ok(Self {
            kind: "revision",
            status: revision.status,
            engine: if revision.storage_table.is_some() {
                "duckdb"
            } else {
                ""
            },
            source: revision.storage_table.map(Source::Table),
            revision: Some(id),
            result: None,
            coverage_note: revision.coverage_note,
            receipt: json!({"revision": revision.receipt}),
        })
    }

    fn result(state: &std::path::Path, db: &Connection, id: i64) -> Result<Self> {
        let result = SavedResult::resolve(state, db, id)?;
        Ok(Self {
            kind: "result",
            status: "saved".to_owned(),
            engine: "parquet",
            source: Some(Source::Parquet(result.path)),
            revision: None,
            result: Some(id),
            coverage_note: result.coverage_note,
            receipt: json!({"result": result.receipt}),
        })
    }
}

/// A revision's facts from CPM's records.
struct Revision {
    status: String,
    storage_table: Option<String>,
    receipt: Value,
    coverage_note: String,
}

impl Revision {
    fn resolve(db: &Connection, id: i64) -> Result<Self> {
        let (status, storage_table): (String, Option<String>) = db
            .query_row(
                "SELECT r.status, s.duckdb_table FROM dataset_revisions r
                 LEFT JOIN dataset_storage s ON s.revision_id = r.id WHERE r.id = ?1",
                [id],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()?
            .with_context(|| {
                format!("no dataset revision {id}; dataset_catalog lists published revisions")
            })?;
        let receipt = crate::datasets::revision(db, id)?;
        Ok(Self {
            status,
            storage_table,
            coverage_note: crate::datasets::coverage_note(&receipt),
            receipt: json!({
                "revision_id": id,
                "table": receipt["table"],
                "storage": receipt["storage"],
                "cycle": receipt["cycle"],
                "coverage": receipt["coverage"],
                "max_rows": receipt["max_rows"],
                "rows": receipt["rows"],
                "definition": receipt["definition"],
                "normalizer": receipt["normalizer"],
                "source": receipt["source"],
            }),
        })
    }
}
