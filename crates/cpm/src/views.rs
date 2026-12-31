//! Saved presentations. A successful view_save receipt is the durable view.

use crate::diagnostics::ensure_argument;
use crate::diagnostics::ensure_scope;
use anyhow::{Context, Result, ensure};
use rusqlite::{Connection, OptionalExtension, params};
use sact::{MAX_TABLE_ROWS, MAX_VIEW_ROWS, ViewCatalogArgs, ViewKind, ViewSaveArgs};
use serde_json::{Value, json};

pub(crate) fn save(db: &Connection, args: &ViewSaveArgs, run: i64, attempt: i64) -> Result<Value> {
    let title = args.title.trim();
    ensure_argument!(
        !title.is_empty() && title.chars().count() <= 120,
        "view title must contain 1 to 120 characters"
    );
    let (rows, columns, digest, coverage): (u64, String, String, String) = db
        .query_row(
            "SELECT rows, columns, digest, coverage_note FROM query_results WHERE id=?1",
            [args.result],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
        )
        .optional()?
        .with_context(|| format!("no saved result {}", args.result))?;
    let (most, name) = match args.kind {
        ViewKind::Table => (MAX_TABLE_ROWS, "table"),
        ViewKind::Bar => (MAX_VIEW_ROWS, "bar chart"),
        ViewKind::Connections => (MAX_VIEW_ROWS, "connection graph"),
    };
    ensure_argument!(
        (1..=most).contains(&rows),
        "a {name} requires 1 to {most} rows and result {} has {rows}; save a bounded result with dataset_query",
        args.result
    );
    let columns: Vec<Value> = serde_json::from_str(&columns)?;
    let names: Vec<&str> = columns.iter().filter_map(|c| c["name"].as_str()).collect();
    let column = |name: &str| {
        columns
            .iter()
            .find(|column| column["name"].as_str() == Some(name))
            .with_context(|| {
                format!(
                    "saved result {} has no column {name:?}. Its columns are: {}. \
                     Give one column name for each role",
                    args.result,
                    names.join(", ")
                )
            })
    };
    ensure_argument!(
        matches!(args.kind, ViewKind::Table) || args.columns.is_none(),
        "only a table takes columns"
    );
    let spec = match args.kind {
        ViewKind::Table => {
            ensure_argument!(
                args.label.is_none()
                    && args.value.is_none()
                    && args.source.is_none()
                    && args.target.is_none()
                    && args.detail.is_none(),
                "a table takes only columns"
            );
            let shown: Vec<&str> = match &args.columns {
                Some(chosen) => {
                    ensure_argument!(!chosen.is_empty(), "a table needs at least one column");
                    let mut seen = std::collections::HashSet::new();
                    for name in chosen {
                        column(name)?;
                        ensure_argument!(seen.insert(name), "column {name:?} is listed twice");
                    }
                    chosen.iter().map(String::as_str).collect()
                }
                None => names.clone(),
            };
            json!({"kind": "table", "columns": shown})
        }
        ViewKind::Bar => {
            ensure_argument!(
                args.source.is_none() && args.target.is_none() && args.detail.is_none(),
                "bar charts take label and value columns"
            );
            let label = args
                .label
                .as_deref()
                .context("a bar chart needs a label column")?;
            let value = args
                .value
                .as_deref()
                .context("a bar chart needs a numeric value column")?;
            column(label)?;
            let kind = column(value)?["sql_type"]
                .as_str()
                .context("saved result column has no SQL type")?;
            let base = kind.split('(').next().unwrap_or(kind);
            ensure_argument!(
                base.ends_with("INT") || matches!(base, "DECIMAL" | "FLOAT" | "DOUBLE" | "REAL"),
                "the bar value column must be numeric, found {kind}"
            );
            json!({"kind": "bar", "label": label, "value": value})
        }
        ViewKind::Connections => {
            ensure_argument!(
                args.label.is_none() && args.value.is_none(),
                "connection graphs take source, target, and optional detail columns"
            );
            let source = args
                .source
                .as_deref()
                .context("a connection graph needs a source column")?;
            let target = args
                .target
                .as_deref()
                .context("a connection graph needs a target column")?;
            column(source)?;
            column(target)?;
            if let Some(detail) = &args.detail {
                column(detail)?;
            }
            json!({"kind": "connections", "source": source, "target": target, "detail": args.detail})
        }
    };
    Ok(json!({
        "view_id": attempt,
        "run_id": run,
        "title": title,
        "spec": spec,
        "result_id": args.result,
        "digest": digest,
        "rows": rows,
        "coverage_note": coverage,
    }))
}

/// Lists or opens saved views. `scope` is the calling run's thread from
/// [`crate::threads::discovery_scope`]. A scoped caller sees only views
/// saved by runs of its thread, in lists and when opening one by ID: decision
/// 0018 §4's explicit-ID exception covers results, not views. An operator
/// (`scope` `None`) may filter by any thread, as the desktop does to group
/// views, or list every view, including unthreaded ones.
pub(crate) fn catalog(
    db: &Connection,
    args: &ViewCatalogArgs,
    scope: Option<i64>,
) -> Result<Value> {
    const PAGE_SIZE: usize = 25;
    ensure!(
        args.thread.is_none_or(|id| id > 0),
        "thread must be positive"
    );
    ensure_scope!(
        scope.is_none() || args.thread.is_none() || args.thread == scope,
        "view_catalog is scoped to the active thread"
    );
    let filter = scope.or(args.thread);
    let thread = if crate::threads::migrated(db)? {
        "r.thread_id"
    } else {
        "NULL"
    };
    let select = format!(
        "SELECT json_set(json_extract(a.output,'$.result'),'$.thread_id',{thread})
        FROM attempts a JOIN runs r ON r.id=a.run_id
        WHERE a.capability='view_save' AND a.status='completed' AND (?1 IS NULL OR {thread}=?1)"
    );
    if let Some(id) = args.view {
        ensure_argument!(
            id > 0 && args.before.is_none(),
            "supply a positive view ID without before"
        );
        let output: String = db
            .query_row(
                &format!("{select} AND a.id=?2"),
                params![filter, id],
                |row| row.get(0),
            )
            .optional()?
            .with_context(|| format!("no saved view {id}"))?;
        return Ok(serde_json::from_str(&output)?);
    }
    let mut statement = db.prepare(&format!(
        "{select} AND (?2 IS NULL OR a.id<?2) ORDER BY a.id DESC LIMIT ?3"
    ))?;
    let mut views = statement
        .query_map(params![filter, args.before, PAGE_SIZE + 1], |row| {
            row.get::<_, String>(0)
        })?
        .map(|row| Ok(serde_json::from_str::<Value>(&row?)?))
        .collect::<Result<Vec<_>>>()?;
    let next_before = if views.len() > PAGE_SIZE {
        views.pop();
        views.last().and_then(|view| view["view_id"].as_i64())
    } else {
        None
    };
    Ok(json!({"views": views, "next_before": next_before}))
}

/// Capture before admission under the same writer lock. Commit admission
/// separately so recovery can settle an interrupted Parquet write.
pub fn thread_save_view(
    state: &std::path::Path,
    thread: i64,
    args: &sact::thread::ThreadViewArgs,
) -> Result<Value> {
    use sact::thread::SummaryChart;
    use sha2::{Digest, Sha256};
    let mut prepared = crate::local::prepare_state(state)?;
    let db = &mut prepared.db;
    let actor = crate::Actor::Human.name();
    let effect = sact::Capability::ViewSave.effect();
    let (key, description) = match args.chart {
        SummaryChart::Status => ("runs_by_status", "runs by status"),
        SummaryChart::Model => ("runs_by_model", "runs by model"),
        SummaryChart::Tool => ("attempts_by_tool", "attempts by tool"),
    };
    let tx = db.transaction()?;
    ensure!(
        tx.prepare("SELECT 1 FROM threads WHERE id=?")?
            .exists([thread])?,
        "no thread {thread}"
    );
    let at = crate::runs::now(&tx)?;
    let summary = crate::threads::analytics(&tx, thread);
    let base = args
        .title
        .clone()
        .unwrap_or_else(|| format!("Thread {thread} — {description}"));
    let title = format!("{}, as of {at} UTC", base.trim());
    tx.execute(
        "INSERT INTO runs(actor,objective,full_granted,thread_id) VALUES(?,?,0,?)",
        params![
            actor,
            format!("Save thread summary • {description}"),
            thread
        ],
    )?;
    let run = tx.last_insert_rowid();
    let input = json!({"thread":thread,"chart":args.chart,"title":title,"snapshot_at":at});
    tx.execute(
        "INSERT INTO attempts(run_id,capability,version,arguments,effect,policy_sha256)
        VALUES(?,'view_save','0.1.0',?,?,?)",
        params![run, input.to_string(), effect, crules::policy_digest()],
    )?;
    let attempt = tx.last_insert_rowid();
    tx.commit()?;

    let mut failure = "failed";
    let outcome = (|| -> Result<Value> {
        let decision = crules::decide(actor, effect, false, false)?;
        db.execute(
            "UPDATE attempts SET decision=? WHERE id=?",
            params![decision.reason, attempt],
        )?;
        if !decision.allowed {
            failure = "denied";
            anyhow::bail!("{}", decision.reason);
        }
        ensure!(!base.trim().is_empty(), "empty title");
        let summary = summary?;
        let counts = summary[key].as_object().context("missing thread counts")?;
        ensure!(
            (1..=MAX_VIEW_ROWS).contains(&(counts.len() as u64)),
            "chart requires 1 to {MAX_VIEW_ROWS} categories"
        );
        let rows = counts
            .iter()
            .map(|(label, value)| {
                let n = value
                    .get("total")
                    .unwrap_or(value)
                    .as_i64()
                    .context("missing count")?;
                Ok((label.clone(), n))
            })
            .collect::<Result<Vec<_>>>()?;
        let temp = tempfile::tempdir()?;
        let path = temp.path().join("counts.parquet");
        cruntime::analytical::write_counts(&path, &rows)?;
        let (digest, bytes) =
            crate::components::put_reader(state, &mut std::fs::File::open(path)?)?;
        let digest = cruntime::vact::label(&digest);
        let tx = db.transaction()?;
        tx.execute(
            "INSERT OR IGNORE INTO artifacts(digest,bytes,origin) VALUES(?,?,?)",
            params![digest, bytes, format!("thread summary attempt {attempt}")],
        )?;
        let columns =
            json!([{"name":"label","sql_type":"VARCHAR"},{"name":"frequency","sql_type":"BIGINT"}]);
        // Record the deterministic operation in its own dialect, never as caller SQL.
        let operation = format!("thread_inspect({thread}).analytics.{key}");
        tx.execute(
            "INSERT INTO query_results(attempt_id,digest,rows,bytes,columns,dialect,sql,sql_sha256,
            source_thread,snapshot_at,coverage_note,label) VALUES(?,?,?,?,?,'cpm',?,?,?,?,?,?)",
            params![
                attempt,
                digest,
                rows.len(),
                bytes,
                columns.to_string(),
                operation,
                format!("{:x}", Sha256::digest(operation.as_bytes())),
                thread,
                at,
                format!("Thread {thread} — {description} as of {at} UTC, before run {run}"),
                title
            ],
        )?;
        let mut view = save(
            &tx,
            &ViewSaveArgs {
                title,
                result: tx.last_insert_rowid(),
                kind: ViewKind::Bar,
                label: Some("label".into()),
                value: Some("frequency".into()),
                source: None,
                target: None,
                detail: None,
                columns: None,
            },
            run,
            attempt,
        )?;
        view["thread_id"] = json!(thread);
        view["snapshot_at"] = json!(at);
        crate::local::finish_attempt(
            &tx,
            attempt,
            "completed",
            &json!({"attempt_id":attempt,"result":view}),
        )?;
        tx.execute(
            "UPDATE runs SET status='completed',finished_at=CURRENT_TIMESTAMP,result=? WHERE id=?",
            params![format!("Saved thread summary as view {attempt}"), run],
        )?;
        tx.commit()?;
        Ok(view)
    })();
    if let Err(error) = &outcome {
        let tx = db.transaction()?;
        crate::local::finish_attempt(
            &tx,
            attempt,
            failure,
            &crate::diagnostics::error_output(error),
        )?;
        tx.execute(
            "UPDATE runs SET status='failed',finished_at=CURRENT_TIMESTAMP,result=? WHERE id=?",
            params![format!("{error:#}"), run],
        )?;
        tx.commit()?;
    }
    outcome.with_context(|| format!("summary run {run}, attempt {attempt}"))
}

#[test]
fn summary_snapshot_has_lineage_and_excludes_itself() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let state = dir.path();
    crate::thread_new(state, &serde_json::from_value(json!({"model":"m"}))?)?;
    let args = serde_json::from_value(json!({"chart":"status"}))?;
    assert!(thread_save_view(state, 1, &args).is_err());
    let view = thread_save_view(state, 1, &args)?;
    assert_eq!(view["run_id"], 2);
    assert!(view["title"].as_str().unwrap().contains("as of"));
    let db = crate::components::read_only(state)?;
    assert_eq!(
        db.query_row(
            "SELECT source_thread FROM query_results WHERE attempt_id=?",
            [view["view_id"].as_i64().unwrap()],
            |r| r.get::<_, i64>(0)
        )?,
        1
    );
    assert_eq!(
        catalog(&db, &serde_json::from_value(json!({"thread":1}))?, None)?["views"][0],
        view
    );
    assert_eq!(
        catalog(&db, &serde_json::from_value(json!({"thread":2}))?, None)?["views"],
        json!([])
    );
    thread_save_view(state, 1, &args)?;
    let page = crate::observe(state, "result_page", json!({"result":view["result_id"]}))?;
    assert_eq!(page["rows"][0][0], "failed");
    assert_eq!(page["rows_total"], 1);
    Ok(())
}

#[test]
fn a_table_takes_more_rows_and_view_errors_name_the_columns() -> Result<()> {
    let db = Connection::open_in_memory()?;
    db.execute_batch(
        "CREATE TABLE query_results(id INTEGER PRIMARY KEY, rows, columns, digest, coverage_note);
         INSERT INTO query_results VALUES(1,200,
           '[{\"name\":\"donor\",\"sql_type\":\"VARCHAR\"},{\"name\":\"total\",\"sql_type\":\"DECIMAL(14,2)\"}]',
           'blake3:x','first 100 rows; a prefix sample');",
    )?;
    let view = |args: Value| -> Result<Value> { save(&db, &serde_json::from_value(args)?, 1, 2) };
    let table = view(json!({"title":"t","result_id":1,"kind":"table"}))?;
    assert_eq!(table["spec"]["columns"], json!(["donor", "total"]));
    assert_eq!(table["coverage_note"], "first 100 rows; a prefix sample");
    let narrowed = view(json!({"title":"t","result":1,"kind":"table","columns":["total"]}))?;
    assert_eq!(narrowed["spec"]["columns"], json!(["total"]));
    for (args, part) in [
        (
            json!({"title":"t","result":1,"kind":"bar","label":"donor","value":"total"}),
            "1 to 40 rows",
        ),
        (
            json!({"title":"t","result":1,"kind":"table","columns":["the donor name"]}),
            "Its columns are: donor, total",
        ),
        (
            json!({"title":"t","result":1,"kind":"table","columns":["total","total"]}),
            "twice",
        ),
        (
            json!({"title":"t","result":1,"kind":"table","label":"donor"}),
            "only columns",
        ),
    ] {
        let error = format!("{:#}", view(args).unwrap_err());
        assert!(error.contains(part), "{error}");
    }
    Ok(())
}
