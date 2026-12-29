//! Read-only queries of published revisions and saved results
//! (`dataset_query`).
//!
//! ## A query
//!
//! 1. **Admission**, one short transaction: insert a `queued` attempt with
//!    the request, then resolve from CPM's records the statement (inline or
//!    a saved query), the dialect's installed executor, and the source (a
//!    revision or a saved result, optionally joined through a recorded link
//!    to its reference revision; see [`Resolved::linked`]). Evaluate
//!    `policies/local-queries.star` on those facts and record the decision. A malformed request, unknown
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

use crate::diagnostics::InvalidArguments;
use crate::diagnostics::ensure_argument;
use std::fs::{self, File};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use anyhow::{Context, Result, bail, ensure};
use cruntime::analytical::query::{self, FailureKind, Limits, Linked, Request, Source};
use rusqlite::{Connection, OptionalExtension, params};
use sact::{
    Capability, DEFAULT_DIALECT, DEFAULT_QUERY_ROWS, DEFAULT_QUERY_TIMEOUT_SECONDS,
    DEFAULT_SAVE_PREVIEW_ROWS, DatasetQueryArgs, MAX_LABEL_CHARS, MAX_QUERY_ROWS,
    MAX_QUERY_TIMEOUT_SECONDS, QUERY_RELATION,
};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use crate::components::put_reader;
use crate::local::{Actor, Coordinator, Run, ensure_unsettled, finish_attempt};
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
    source_link: Option<i64>,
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
            let args: DatasetQueryArgs =
                crate::diagnostics::parsed(serde_json::from_value(arguments))?;
            let max_rows = args.max_rows.unwrap_or(if args.save {
                DEFAULT_SAVE_PREVIEW_ROWS
            } else {
                DEFAULT_QUERY_ROWS
            });
            ensure_argument!(
                (1..=MAX_QUERY_ROWS).contains(&max_rows),
                "max_rows must be between 1 and {MAX_QUERY_ROWS}; it only limits the rows shown in this response, and save keeps every row of the result whatever max_rows is"
            );
            let timeout = args
                .timeout_seconds
                .unwrap_or(DEFAULT_QUERY_TIMEOUT_SECONDS);
            ensure_argument!(
                (1..=MAX_QUERY_TIMEOUT_SECONDS).contains(&timeout),
                "timeout_seconds must be between 1 and {MAX_QUERY_TIMEOUT_SECONDS}"
            );
            if let Some(label) = &args.label {
                ensure_argument!(
                    label.chars().count() <= MAX_LABEL_CHARS,
                    "label must be at most {MAX_LABEL_CHARS} characters"
                );
                ensure_argument!(args.save, "label names a saved result; set save to true");
            }
            let (sql, saved_query, recorded_dialect) = match (&args.sql, &args.saved_query) {
                (Some(sql), None) => (sql.clone(), None, None),
                (None, Some(name)) => {
                    let scope = crate::threads::discovery_scope(&tx, run_id, actor)?;
                    let saved = SavedQuery::latest(&tx, name, scope)?;
                    let dialect = saved.dialect.clone();
                    (saved.sql.clone(), Some(saved), Some(dialect))
                }
                _ => {
                    return Err(
                        InvalidArguments("give sql or saved_query, exactly one".into()).into(),
                    );
                }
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
                _ => {
                    return Err(
                        InvalidArguments("give revision or result, exactly one".into()).into(),
                    );
                }
            };
            let source = match args.link {
                Some(link) => source.linked(&tx, link, args.on.clone())?,
                None => {
                    ensure_argument!(
                        args.on.is_none(),
                        "on names the column a link joins on; give link as well"
                    );
                    source
                }
            };
            let engines = source
                .source
                .as_ref()
                .map_or_else(|| vec![source.engine], Source::engines);
            let reads = engines.iter().all(|engine| {
                executor
                    .descriptor()
                    .reads
                    .iter()
                    .any(|read| read == engine)
            });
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
                let output = crate::diagnostics::error_output(&error);
                let error = format!("{error:#}");
                finish_attempt(&tx, attempt_id, "failed", &output)?;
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
        if let Some(matches) = &source.matches {
            pinned["matches"] = matches.clone();
        }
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
            reference_status: &source.reference_status,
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
                "reference_status": facts.reference_status,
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
                source_link: source.link,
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
    ensure_unsettled(&tx, attempt_id, "running")?;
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
            if let Some(matches) = &result.matches {
                output["matches"] = json!({
                    "counted": "over the linked relation before the statement ran",
                    "rows": matches.rows,
                    "matched": matches.matched,
                    "unmatched": matches.unmatched,
                    "empty": matches.empty,
                    "unmatched_keys": matches.unmatched_keys,
                });
                // A column of the right type that holds other values joins
                // nothing; say so rather than return a relation of nulls.
                if matches.rows > 0 && matches.matched == 0 {
                    output["matches"]["warning"] = json!(format!(
                        "no row matched the reference: check that on ({}) holds {} values",
                        output["source"]["on"].as_str().unwrap_or_default(),
                        output["source"]["link"]["left"]["field"]
                            .as_str()
                            .unwrap_or_default()
                    ));
                }
            }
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
                         sql_sha256, source_revision, source_result, source_link, coverage_note, label)
                     VALUES(?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)",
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
                        plan.source_link,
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
            if failure.kind == FailureKind::Invalid {
                output["error_kind"] = json!("invalid_arguments");
            }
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
    /// The recorded link the source is joined through.
    link: Option<i64>,
    /// The link's reference revision status; empty without a link.
    reference_status: String,
    /// A linked revision's match counts, recorded with its link.
    matches: Option<Value>,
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
            link: None,
            reference_status: String::new(),
            matches: None,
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
            link: None,
            reference_status: String::new(),
            matches: None,
            coverage_note: result.coverage_note,
            receipt: json!({"result": result.receipt}),
        })
    }

    /// Joins this source through recorded link `id` to the link's reference
    /// revision (decision 0019). The source's rows must have been read from
    /// the link's left revision, which also fixes the cycle; `on` names a
    /// result's column holding the left field's values.
    fn linked(mut self, db: &Connection, id: i64, on: Option<String>) -> Result<Self> {
        let record = crate::datasets::recorded_link(db, id)
            .with_context(|| format!("no table link {id}; dataset_catalog lists recorded links"))?;
        let left_revision = record["left"]["revision"]
            .as_i64()
            .context("link has no left revision")?;
        let left_field = record["left"]["field"]
            .as_str()
            .context("link has no left field")?
            .to_owned();
        let right_revision = record["right"]["revision"]
            .as_i64()
            .context("link has no right revision")?;
        let right_field = record["right"]["field"]
            .as_str()
            .context("link has no right field")?
            .to_owned();
        let root = match (self.revision, self.result) {
            (Some(revision), _) => revision,
            (None, Some(result)) => crate::results::root_revision(db, result)?
                .context("thread snapshots have no revision to link")?,
            (None, None) => bail!("a link joins a revision or a result"),
        };
        let what = match self.result {
            Some(result) => format!("result {result} was read from revision {root}"),
            None => format!("revision {root} is the source"),
        };
        ensure!(
            root == left_revision,
            "{what}, but link {id} starts from revision {left_revision}; {}",
            crate::datasets::missing_link(db, root)?
        );
        let left = crate::datasets::side(db, left_revision)?;
        let right = crate::datasets::side(db, right_revision)?;
        ensure!(
            left.scope == right.scope,
            "link {id} joins cycle {} to cycle {}; a linked query needs the same cycle",
            left.scope,
            right.scope
        );
        let left_type = left
            .columns()?
            .into_iter()
            .find(|(name, _)| *name == left_field)
            .map(|(_, sql_type)| sql_type)
            .context("the link's left field is not a column of its revision")?;

        let base_columns: Vec<(String, String)> = match self.result {
            None => left.columns()?,
            Some(result) => {
                let columns: String = db.query_row(
                    "SELECT columns FROM query_results WHERE id=?1",
                    [result],
                    |row| row.get(0),
                )?;
                serde_json::from_str::<Vec<Value>>(&columns)?
                    .iter()
                    .map(|column| {
                        (
                            column["name"].as_str().unwrap_or_default().to_owned(),
                            column["sql_type"].as_str().unwrap_or_default().to_owned(),
                        )
                    })
                    .collect()
            }
        };
        let on = match (self.result, on) {
            (None, Some(on)) if on != left_field => {
                bail!("a linked revision joins on the link's left field {left_field}; omit on")
            }
            (_, on) => on.unwrap_or_else(|| left_field.clone()),
        };
        let on_type = base_columns
            .iter()
            .find(|(name, _)| *name == on)
            .map(|(_, sql_type)| sql_type.clone())
            .with_context(|| {
                let source = match (self.revision, self.result) {
                    (_, Some(result)) => format!("result {result}"),
                    (Some(revision), _) => format!("revision {revision}"),
                    _ => self.kind.to_owned(),
                };
                format!(
                    "{source} has no column {on}; give on, the column of {source} that holds {left_field} values"
                )
            })?;
        ensure!(
            on_type == left_type,
            "column {on} is {on_type}, but link {id} joins {left_field}, which is {left_type}"
        );
        let reference_columns = right
            .columns()?
            .into_iter()
            .map(|(name, _)| name)
            .collect::<Vec<_>>();
        let mut added = reference_columns
            .iter()
            .map(|name| format!("{}{name}", sact::LINKED_PREFIX))
            .collect::<Vec<_>>();
        if self.result.is_some() {
            added.push(sact::RESULT_ROW.to_owned());
            added.push("file_row_number".to_owned());
        }
        if let Some((name, _)) = base_columns
            .iter()
            .find(|(name, _)| added.iter().any(|add| add.eq_ignore_ascii_case(name)))
        {
            bail!(
                "the source already has a column {name}, which the linked relation adds; save it under another name first"
            );
        }

        let reference = Revision::resolve(db, right_revision)?;
        let base = self
            .source
            .take()
            .context("the source has no analytical storage to join")?;
        self.source = Some(Source::Linked(Box::new(Linked {
            base,
            on: on.clone(),
            reference_table: right.table.clone(),
            reference_key: right_field,
            reference_columns,
        })));
        self.receipt["link"] = record.clone();
        self.receipt["reference"] = reference.receipt;
        self.receipt["on"] = json!(on);
        self.coverage_note = format!(
            "{}; joined by link {id} to {}",
            self.coverage_note, reference.coverage_note
        );
        if self.result.is_none() {
            self.matches = Some(json!({
                "counted": format!("when link {id} was recorded, over the same pinned revisions"),
                "rows": record["left_rows"],
                "matched": record["matched"],
                "unmatched": record["unmatched"],
                "empty": record["empty"],
                "unmatched_keys": record["unmatched_keys"],
            }));
        }
        self.reference_status = reference.status;
        self.link = Some(id);
        Ok(self)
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
