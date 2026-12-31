//! Operator diagnostics over recorded attempts (plan 0032).
//!
//! CPM owns these records; this module only classifies and reads them. It is
//! not a capability, so Wallace cannot call it and thread isolation holds.
//!
//! **Recording.** Two triggers on `attempts` give every tool, on every path
//! that settles an attempt, millisecond times, an `outcome`
//! (`accepted`, `rejected`, `denied`, `error`) and a `failure_class`. A tool
//! reports through its output: `result.status = "rejected"` for a failed
//! check, or an `error_kind` of `invalid_arguments`, `check_rejection` or
//! `component_failure`. Classes are assigned by code, never by a model.
//! Rows recorded before this stay NULL and read as `unclassified`.

use std::collections::BTreeMap;
use std::path::Path;

use anyhow::{Context, Result};
use rusqlite::{Connection, OptionalExtension, params};
pub use sact::{DiagnosticsFilter, DiagnosticsSelection};
use serde_json::{Value, json};

const UNCLASSIFIED: &str = "unclassified";
const ERROR_CHARS: usize = 300;
const COLUMNS: [(&str, &str); 4] = [
    ("outcome", "TEXT"),
    ("failure_class", "TEXT"),
    ("started_ms", "INTEGER"),
    ("finished_ms", "INTEGER"),
];

/// An error caused by what the caller asked for, not by the tool.
#[derive(Debug)]
pub(crate) struct InvalidArguments(pub String);

impl std::fmt::Display for InvalidArguments {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for InvalidArguments {}

/// A deterministic check refused what was asked: the data, not the call, is
/// wrong. Classified as `check_rejection`.
#[derive(Debug)]
pub(crate) struct CheckRejected(pub String);

impl std::fmt::Display for CheckRejected {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for CheckRejected {}

/// A request for something outside the run's thread. Recorded as `denied`.
#[derive(Debug)]
pub(crate) struct ScopeRefused(pub String);

impl std::fmt::Display for ScopeRefused {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for ScopeRefused {}

/// Marks a failure to parse a tool's arguments as the caller's:
/// `parsed(serde_json::from_value(arguments))?`.
pub(crate) fn parsed<T>(result: serde_json::Result<T>) -> Result<T> {
    result.map_err(|error| InvalidArguments(error.to_string()).into())
}

macro_rules! ensure_argument {
    ($condition:expr, $($message:tt)+) => {
        if !$condition {
            return Err($crate::diagnostics::InvalidArguments(format!($($message)+)).into());
        }
    };
}
pub(crate) use ensure_argument;

macro_rules! ensure_check {
    ($condition:expr, $($message:tt)+) => {
        if !$condition {
            return Err($crate::diagnostics::CheckRejected(format!($($message)+)).into());
        }
    };
}
pub(crate) use ensure_check;

macro_rules! ensure_scope {
    ($condition:expr, $($message:tt)+) => {
        if !$condition {
            return Err($crate::diagnostics::ScopeRefused(format!($($message)+)).into());
        }
    };
}
pub(crate) use ensure_scope;

const TOOL_NAME_CHARS: usize = 200;

/// Records a call that never reached a tool. The name comes from a model, so
/// it is stripped of control characters and bounded.
pub(crate) fn record_refused(
    db: &Connection,
    run_id: i64,
    tool: &str,
    arguments: &Value,
    policy_sha256: &str,
    status: &str,
    output: &Value,
) -> Result<i64> {
    let name: String = tool
        .chars()
        .filter(|c| !c.is_control())
        .take(TOOL_NAME_CHARS)
        .collect();
    let decision = (status == "denied")
        .then(|| output["error"].as_str())
        .flatten();
    db.execute(
        "INSERT INTO attempts(run_id, capability, version, arguments, effect, policy_sha256, decision)
         VALUES(?1, ?2, '-', ?3, 'none', ?4, ?5)",
        params![run_id, name, arguments.to_string(), policy_sha256, decision],
    )?;
    let attempt_id = db.last_insert_rowid();
    crate::local::finish_attempt(db, attempt_id, status, output)?;
    Ok(attempt_id)
}

/// The recorded output of a failed attempt.
pub(crate) fn error_output(error: &anyhow::Error) -> Value {
    let mut output = json!({"error": format!("{error:#}")});
    if error.downcast_ref::<InvalidArguments>().is_some() {
        output["error_kind"] = json!("invalid_arguments");
    } else if error.downcast_ref::<CheckRejected>().is_some() {
        output["error_kind"] = json!("check_rejection");
    }
    output
}

fn has_column(db: &Connection, column: &str) -> Result<bool> {
    Ok(db
        .prepare("SELECT 1 FROM pragma_table_info('attempts') WHERE name=?1")?
        .exists([column])?)
}

pub(crate) fn migrate(db: &Connection) -> Result<()> {
    for (column, definition) in COLUMNS {
        if !has_column(db, column)? {
            db.execute_batch(&format!(
                "ALTER TABLE attempts ADD COLUMN {column} {definition}"
            ))?;
        }
    }
    // Dropped and recreated so a state made by an earlier build gets the
    // current rules.
    db.execute_batch(
        "DROP TRIGGER IF EXISTS attempts_classified;
         CREATE TRIGGER IF NOT EXISTS attempts_timed AFTER INSERT ON attempts
         BEGIN
           UPDATE attempts SET started_ms=CAST(unixepoch('subsec')*1000 AS INTEGER) WHERE id=NEW.id;
         END;
         CREATE TRIGGER IF NOT EXISTS attempts_classified AFTER UPDATE OF status ON attempts
         WHEN OLD.status IN ('queued','running') AND NEW.status NOT IN ('queued','running')
         BEGIN
           UPDATE attempts SET
             -- An interrupted attempt is settled at recovery, so its end is unknown.
             finished_ms = CASE WHEN NEW.status='interrupted' THEN NULL
                           ELSE CAST(unixepoch('subsec')*1000 AS INTEGER) END,
             outcome = CASE
               WHEN NEW.status='denied' THEN 'denied'
               WHEN NEW.status='failed' AND json_valid(NEW.output)
                 AND json_extract(NEW.output,'$.error_kind')='check_rejection' THEN 'rejected'
               WHEN NEW.status<>'completed' THEN 'error'
               WHEN json_valid(NEW.output) AND json_extract(NEW.output,'$.result.status')='rejected'
                 THEN 'rejected'
               ELSE 'accepted' END,
             failure_class = CASE
               WHEN NEW.status='denied' THEN 'policy_denial'
               WHEN NEW.status='completed' THEN
                 CASE WHEN json_valid(NEW.output) AND json_extract(NEW.output,'$.result.status')='rejected'
                   THEN 'check_rejection' END
               WHEN NEW.status<>'failed' THEN 'unclassified'
               WHEN json_valid(NEW.output) AND json_extract(NEW.output,'$.error_kind')
                 IN ('invalid_arguments','check_rejection','component_failure')
                 THEN json_extract(NEW.output,'$.error_kind')
               ELSE 'runtime_error' END
           WHERE id=NEW.id;
         END;",
    )?;
    Ok(())
}

/// Whether a date bound is a UTC date or time as CPM writes them.
fn check_bound(bound: &Option<String>) -> Result<()> {
    if let Some(text) = bound {
        anyhow::ensure!(
            matches!(text.len(), 10 | 19)
                && text
                    .bytes()
                    .all(|b| b.is_ascii_digit() || b"-: ".contains(&b)),
            "a date bound is YYYY-MM-DD or YYYY-MM-DD HH:MM:SS in UTC, not {text:?}"
        );
    }
    Ok(())
}

/// Whether any key or value in a recorded payload contains `needle`, which is
/// already lower case.
fn mentions(value: &Value, needle: &str) -> bool {
    let has = |text: &str| text.to_lowercase().contains(needle);
    match value {
        Value::String(text) => has(text),
        Value::Array(items) => items.iter().any(|item| mentions(item, needle)),
        Value::Object(map) => map
            .iter()
            .any(|(key, item)| has(key) || mentions(item, needle)),
        Value::Null => false,
        other => has(&other.to_string()),
    }
}

fn keeps(filter: &DiagnosticsFilter, record: &Value) -> bool {
    let is = |wanted: &Option<String>, key: &str| {
        wanted
            .as_deref()
            .is_none_or(|wanted| record[key].as_str() == Some(wanted))
    };
    let started = record["started_at"].as_str().unwrap_or_default();
    filter.run.is_none_or(|run| record["run_id"] == run)
        && filter
            .thread
            .is_none_or(|thread| record["thread_id"] == thread)
        && is(&filter.tool, "tool")
        && is(&filter.status, "status")
        && is(&filter.outcome, "outcome")
        && is(&filter.class, "class")
        && is(&filter.model, "model")
        && filter.since.as_deref().is_none_or(|since| started >= since)
        && filter
            .before
            .as_deref()
            .is_none_or(|before| started < before)
        && filter
            .unsourced
            .is_none_or(|wanted| (record["unsourced"].as_u64().unwrap_or(0) > 0) == wanted)
        && filter.search.as_deref().is_none_or(|search| {
            let needle = search.to_lowercase();
            ["objective", "tool", "decision", "arguments", "output"]
                .iter()
                .any(|key| mentions(&record[*key], &needle))
        })
}

/// Every attempt as a whole record with its lineage, in attempt-ID order.
/// Lineage needs the earlier calls, so all of them are read before any filter.
pub(crate) fn records(db: &Connection) -> Result<Vec<Value>> {
    let classified = if has_column(db, "outcome")? {
        "a.outcome, a.failure_class, a.started_ms, a.finished_ms"
    } else {
        "NULL, NULL, NULL, NULL"
    };
    let model = if crate::threads::migrated(db)? {
        "r.thread_id, r.model, r.profile_sha256"
    } else {
        "NULL, NULL, NULL"
    };
    let mut statement = db.prepare(&format!(
        "SELECT a.id, a.run_id, a.capability, a.version, a.status, a.arguments, a.output,
                a.effect, a.decision, a.policy_sha256, a.started_at, a.finished_at,
                {classified}, {model}, r.objective, r.actor
         FROM attempts a JOIN runs r ON r.id=a.run_id ORDER BY a.id"
    ))?;
    let rows = statement.query_map([], |row| {
        let status: String = row.get(4)?;
        let arguments: String = row.get(5)?;
        let output: Option<String> = row.get(6)?;
        let json_or_text = |text: &str| serde_json::from_str::<Value>(text).unwrap_or(json!(text));
        let outcome: Option<String> = row.get(12)?;
        let class: Option<String> = row.get(13)?;
        // A successful row has no class. An unsuccessful one without a
        // recorded class is unclassified rather than guessed.
        let class = class.or_else(|| {
            (outcome.is_none() && !matches!(status.as_str(), "completed" | "running" | "queued"))
                .then(|| UNCLASSIFIED.to_owned())
        });
        let outcome = outcome.or_else(|| {
            (!matches!(status.as_str(), "running" | "queued")).then(|| UNCLASSIFIED.to_owned())
        });
        Ok(json!({
            "attempt_id": row.get::<_, i64>(0)?,
            "run_id": row.get::<_, i64>(1)?,
            "tool": row.get::<_, String>(2)?,
            "version": row.get::<_, String>(3)?,
            "status": status,
            "outcome": outcome,
            "class": class,
            "arguments": json_or_text(&arguments),
            "output": output.as_deref().map(json_or_text),
            "effect": row.get::<_, String>(7)?,
            "decision": row.get::<_, Option<String>>(8)?,
            "policy_sha256": row.get::<_, Option<String>>(9)?,
            "started_at": row.get::<_, String>(10)?,
            "finished_at": row.get::<_, Option<String>>(11)?,
            "started_ms": row.get::<_, Option<i64>>(14)?,
            "finished_ms": row.get::<_, Option<i64>>(15)?,
            "thread_id": row.get::<_, Option<i64>>(16)?,
            "model": row.get::<_, Option<String>>(17)?,
            "profile_sha256": row.get::<_, Option<String>>(18)?,
            "objective": row.get::<_, String>(19)?,
            "actor": row.get::<_, String>(20)?,
        }))
    })?;
    let mut records = rows.collect::<rusqlite::Result<Vec<_>>>()?;
    for record in &mut records {
        record["phases"] = phases(db, record["attempt_id"].as_i64().unwrap_or_default())?;
        for (text, utc) in [
            ("started_at", "started_utc"),
            ("finished_at", "finished_utc"),
        ] {
            // CPM writes UTC without a zone; say so where it leaves CPM.
            record[utc] = json!(
                record[text]
                    .as_str()
                    .map(|at| format!("{}Z", at.replace(' ', "T")))
            );
        }
        let mut digests = Vec::new();
        collect_digests(&record["arguments"], &mut digests);
        collect_digests(&record["output"], &mut digests);
        digests.sort();
        digests.dedup();
        record["digests"] = json!(digests);
    }
    crate::diagnostics_lineage::trace(db, &mut records)?;
    Ok(records)
}

/// How long a component call waited for a slot, ran in it, and took to
/// commit. Built-in tools have no queue and record none; a phase that did not
/// happen is left out.
fn phases(db: &Connection, attempt: i64) -> Result<Value> {
    if !db
        .prepare("SELECT 1 FROM sqlite_master WHERE name='component_calls'")?
        .exists([])?
    {
        return Ok(Value::Null);
    }
    let between = |from: &str, to: &str| {
        format!(
            "CAST(round((unixepoch({to},'subsec')-unixepoch({from},'subsec'))*1000) AS INTEGER)"
        )
    };
    let found = db
        .query_row(
            &format!(
                "SELECT {}, {}, {} FROM component_calls WHERE attempt_id=?1",
                between("admitted_at", "started_at"),
                between("started_at", "released_at"),
                between("released_at", "finished_at"),
            ),
            [attempt],
            |row| {
                Ok([
                    row.get::<_, Option<i64>>(0)?,
                    row.get::<_, Option<i64>>(1)?,
                    row.get::<_, Option<i64>>(2)?,
                ])
            },
        )
        .optional()?;
    Ok(match found {
        None => Value::Null,
        Some(spans) => json!(
            ["queued", "executing", "committing"]
                .into_iter()
                .zip(spans)
                .filter_map(|(name, ms)| ms.map(|ms| json!({"name": name, "ms": ms.max(0)})))
                .collect::<Vec<_>>()
        ),
    })
}

/// Every whole value that looks like a SHA-256 or a labelled digest.
pub(crate) fn collect_digests(value: &Value, found: &mut Vec<String>) {
    match value {
        Value::String(text) => {
            let hex = text
                .split_once(':')
                .map_or(text.as_str(), |(algorithm, hex)| {
                    if matches!(algorithm, "blake3" | "sha256") {
                        hex
                    } else {
                        ""
                    }
                });
            if hex.len() == 64 && hex.bytes().all(|b| b.is_ascii_hexdigit()) {
                found.push(text.clone());
            }
        }
        Value::Array(items) => items.iter().for_each(|item| collect_digests(item, found)),
        Value::Object(map) => map.values().for_each(|item| collect_digests(item, found)),
        _ => {}
    }
}

fn error_text(output: &Value) -> Option<String> {
    let error = &output["error"];
    match error {
        Value::Null => None,
        Value::String(text) => Some(text.clone()),
        other => other["message"]
            .as_str()
            .map(str::to_owned)
            .or_else(|| Some(other.to_string())),
    }
}

/// Counts per tool. Each count carries the attempts behind it.
fn summarize(records: &[Value]) -> Vec<Value> {
    #[derive(Default)]
    struct Tool {
        calls: Vec<i64>,
        outcomes: BTreeMap<String, Vec<i64>>,
        classes: BTreeMap<String, Vec<i64>>,
        violations: Vec<i64>,
    }
    let mut tools: BTreeMap<&str, Tool> = BTreeMap::new();
    for record in records {
        let id = record["attempt_id"].as_i64().unwrap_or_default();
        let tool = tools
            .entry(record["tool"].as_str().unwrap_or_default())
            .or_default();
        tool.calls.push(id);
        if let Some(outcome) = record["outcome"].as_str() {
            tool.outcomes
                .entry(outcome.to_owned())
                .or_default()
                .push(id);
        }
        if let Some(class) = record["class"].as_str() {
            tool.classes.entry(class.to_owned()).or_default().push(id);
        }
        // Recorded status, so denials before classification still count.
        if record["status"] == "denied" {
            tool.violations.push(id);
        }
    }
    tools
        .into_iter()
        .map(|(name, tool)| {
            json!({"tool": name, "calls": tool.calls, "outcomes": tool.outcomes,
                   "classes": tool.classes, "violations": tool.violations})
        })
        .collect()
}

fn has_threads(db: &Connection) -> Result<bool> {
    crate::threads::migrated(db)
}

fn known_thread(db: &Connection, thread: Option<i64>) -> Result<()> {
    if let Some(thread) = thread {
        anyhow::ensure!(
            has_threads(db)?
                && db
                    .prepare("SELECT 1 FROM threads WHERE id=?1")?
                    .exists([thread])?,
            "no thread {thread}"
        );
    }
    Ok(())
}

/// Every run, without its attempts.
fn runs(db: &Connection) -> Result<Vec<Value>> {
    let admitted = if has_threads(db)? {
        "thread_id, model, profile_sha256"
    } else {
        "NULL, NULL, NULL"
    };
    let mut statement = db.prepare(&format!(
        "SELECT id, objective, status, {admitted}, started_at, finished_at, result
         FROM runs ORDER BY id"
    ))?;
    let rows = statement.query_map([], |row| {
        Ok(json!({
            "run_id": row.get::<_, i64>(0)?,
            "objective": row.get::<_, String>(1)?,
            "status": row.get::<_, String>(2)?,
            "thread_id": row.get::<_, Option<i64>>(3)?,
            "model": row.get::<_, Option<String>>(4)?,
            "profile_sha256": row.get::<_, Option<String>>(5)?,
            "started_at": row.get::<_, String>(6)?,
            "finished_at": row.get::<_, Option<String>>(7)?,
            "result": row.get::<_, Option<String>>(8)?,
        }))
    })?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// Every run's recorded model turns, in turn order. A state written before
/// turns were recorded has none.
pub(crate) fn model_turns(db: &Connection) -> Result<BTreeMap<i64, Vec<Value>>> {
    let mut turns: BTreeMap<i64, Vec<Value>> = BTreeMap::new();
    if !db
        .prepare("SELECT 1 FROM sqlite_master WHERE name='model_turns'")?
        .exists([])?
    {
        return Ok(turns);
    }
    let mut statement = db.prepare(
        "SELECT run_id, turn, input_tokens, output_tokens, finish_reason
         FROM model_turns ORDER BY run_id, turn",
    )?;
    let rows = statement.query_map([], |row| {
        Ok((
            row.get::<_, i64>(0)?,
            json!({
                "turn": row.get::<_, i64>(1)?,
                "input_tokens": row.get::<_, Option<i64>>(2)?,
                "output_tokens": row.get::<_, Option<i64>>(3)?,
                "finish_reason": row.get::<_, Option<String>>(4)?,
            }),
        ))
    })?;
    for row in rows {
        let (run, turn) = row?;
        turns.entry(run).or_default().push(turn);
    }
    Ok(turns)
}

/// Runs, their attempts without payloads, and per-tool counts, over every
/// thread or whatever the filter narrows to. `total` is the number of
/// attempts before filtering, so a narrowed count keeps its denominator.
pub fn diagnostics_report(state: &Path, filter: &DiagnosticsFilter) -> Result<Value> {
    check_bound(&filter.since)?;
    check_bound(&filter.before)?;
    let mut db = crate::components::read_only(state)?;
    let tx = db.transaction()?;
    known_thread(&tx, filter.thread)?;
    let mut attempts = records(&tx)?;
    let total = attempts.len();
    let distinct = |key: &str| {
        let mut found: Vec<&str> = attempts.iter().filter_map(|a| a[key].as_str()).collect();
        found.sort_unstable();
        found.dedup();
        json!(found)
    };
    let models = distinct("model");
    attempts.retain(|attempt| keeps(filter, attempt));
    let tools = summarize(&attempts);
    for attempt in &mut attempts {
        let error = error_text(&attempt["output"]);
        let clipped = error
            .as_ref()
            .is_some_and(|text| text.chars().count() > ERROR_CHARS);
        attempt["error"] =
            json!(error.map(|text| text.chars().take(ERROR_CHARS).collect::<String>()));
        attempt["error_clipped"] = json!(clipped);
        let fields = attempt.as_object_mut().context("attempt record")?;
        for key in ["arguments", "output", "objective", "digests"] {
            fields.remove(key);
        }
    }
    let threads = if has_threads(&tx)? {
        tx.prepare("SELECT id FROM threads ORDER BY id")?
            .query_map([], |row| row.get::<_, i64>(0))?
            .collect::<rusqlite::Result<Vec<_>>>()?
    } else {
        Vec::new()
    };
    // A run with no matching call is still listed when it is in scope itself.
    let calls_only = filter.tool.is_some()
        || filter.status.is_some()
        || filter.outcome.is_some()
        || filter.class.is_some()
        || filter.unsourced.is_some();
    let mut listed = runs(&tx)?;
    let turns = model_turns(&tx)?;
    listed.retain_mut(|run| {
        let calls: Vec<&Value> = attempts
            .iter()
            .filter(|a| a["run_id"] == run["run_id"])
            .collect();
        let itself = !calls_only && {
            let mut probe = run.clone();
            probe["tool"] = Value::Null;
            keeps(filter, &probe)
        };
        let keep = itself || !calls.is_empty();
        run["attempts"] = json!(calls);
        let id = run["run_id"].as_i64().unwrap_or_default();
        run["turns"] = json!(turns.get(&id).map_or(&[][..], Vec::as_slice));
        keep
    });
    Ok(json!({
        "thread_id": filter.thread,
        "as_of": crate::runs::now(&tx)?,
        "timezone": "UTC",
        "filter": filter,
        "total": total,
        "threads": threads,
        "models": models,
        "runs": listed,
        "tools": tools,
    }))
}

/// One thread's report.
pub fn diagnostics_thread(state: &Path, thread: i64) -> Result<Value> {
    diagnostics_report(
        state,
        &DiagnosticsFilter {
            thread: Some(thread),
            ..Default::default()
        },
    )
}

/// The recorded source of a policy.
pub(crate) fn policy_source(db: &Connection, attempt: i64) -> Result<Option<String>> {
    Ok(db.query_row(
        "SELECT p.source FROM attempts a LEFT JOIN policies p ON p.sha256=a.policy_sha256
             WHERE a.id=?1",
        [attempt],
        |row| row.get(0),
    )?)
}

/// One whole attempt: arguments, output, lineage, and the policy that decided it.
pub fn diagnostics_attempt(state: &Path, attempt: i64) -> Result<Value> {
    let mut db = crate::components::read_only(state)?;
    let tx = db.transaction()?;
    let mut record = records(&tx)?
        .into_iter()
        .find(|record| record["attempt_id"] == attempt)
        .with_context(|| format!("no attempt {attempt}"))?;
    record["policy"] = json!(policy_source(&tx, attempt)?);
    Ok(record)
}

/// JSON Lines: a header naming the filter and row count, then one whole
/// attempt per line. Nothing is capped or shortened.
pub fn diagnostics_export(state: &Path, filter: &DiagnosticsFilter) -> Result<String> {
    check_bound(&filter.since)?;
    check_bound(&filter.before)?;
    let mut db = crate::components::read_only(state)?;
    let tx = db.transaction()?;
    known_thread(&tx, filter.thread)?;
    let mut records = records(&tx)?;
    records.retain(|record| keeps(filter, record));
    // Turns belong to runs, so they ride in the header for the exported runs.
    let mut turns = model_turns(&tx)?;
    turns.retain(|run, _| records.iter().any(|record| record["run_id"] == *run));
    let header = json!({"export": {
        "thread_id": filter.thread,
        "filter": filter,
        "rows": records.len(),
        "model_turns": turns,
        "as_of": crate::runs::now(&tx)?,
        "timezone": "UTC",
    }});
    let mut text = format!("{header}\n");
    for record in records {
        text.push_str(&record.to_string());
        text.push('\n');
    }
    Ok(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn state() -> Result<(tempfile::TempDir, Connection)> {
        let directory = tempfile::tempdir()?;
        let db = Connection::open(directory.path().join("grundyoke.sqlite3"))?;
        db.execute_batch(include_str!("schema.sql"))?;
        db.execute_batch(
            "INSERT INTO threads(id, created_by) VALUES(1,'human'),(2,'human');
             INSERT INTO runs(actor, objective, full_granted, thread_id) VALUES('wallace','q',0,1);
             INSERT INTO runs(actor, objective, full_granted, thread_id) VALUES('wallace','other',0,2);
             -- Recorded before classification.
             INSERT INTO attempts(run_id,capability,version,arguments,effect,status,output)
               VALUES(1,'old','0','{}','read','failed','{\"error\":\"boom\"}');",
        )?;
        migrate(&db)?;
        migrate(&db)?;
        Ok((directory, db))
    }

    fn settle(db: &Connection, run: i64, tool: &str, status: &str, output: Value) -> Result<i64> {
        db.execute(
            "INSERT INTO attempts(run_id,capability,version,arguments,effect) VALUES(?1,?2,'0','{}','read')",
            params![run, tool],
        )?;
        let id = db.last_insert_rowid();
        crate::local::finish_attempt(db, id, status, &output)?;
        Ok(id)
    }

    #[test]
    fn every_settled_attempt_is_classified_and_counted() -> Result<()> {
        let (directory, db) = state()?;
        let refused = error_output(
            &anyhow::Error::from(InvalidArguments("unknown field `table`".into())).context("parse"),
        );
        settle(
            &db,
            1,
            "propose",
            "completed",
            json!({"result":{"status":"validated"}}),
        )?;
        settle(
            &db,
            1,
            "propose",
            "completed",
            json!({"result":{"status":"rejected"}}),
        )?;
        settle(&db, 1, "propose", "failed", refused)?;
        settle(&db, 1, "propose", "failed", json!({"error":"disk"}))?;
        settle(&db, 1, "publish", "denied", json!({"error":"no grant"}))?;
        settle(&db, 2, "propose", "completed", json!({"result":{}}))?;

        let report = diagnostics_thread(directory.path(), 1)?;
        let attempts = report["runs"][0]["attempts"].as_array().unwrap();
        let seen: Vec<_> = attempts
            .iter()
            .map(|a| (a["outcome"].as_str(), a["class"].as_str()))
            .collect();
        assert_eq!(
            seen,
            [
                (Some("unclassified"), Some("unclassified")),
                (Some("accepted"), None),
                (Some("rejected"), Some("check_rejection")),
                (Some("error"), Some("invalid_arguments")),
                (Some("error"), Some("runtime_error")),
                (Some("denied"), Some("policy_denial")),
            ]
        );
        assert!(attempts[1]["started_ms"].is_i64() && attempts[1]["finished_ms"].is_i64());
        assert!(attempts[0]["started_ms"].is_null());
        let publish = &report["tools"][2];
        assert_eq!(publish["tool"], "publish");
        assert_eq!(publish["violations"].as_array().unwrap().len(), 1);
        // The other thread's call is not counted.
        assert_eq!(report["tools"][1]["calls"].as_array().unwrap().len(), 4);

        let filter = DiagnosticsFilter {
            thread: Some(1),
            class: Some("invalid_arguments".into()),
            ..Default::default()
        };
        let export = diagnostics_export(directory.path(), &filter)?;
        let lines: Vec<Value> = export
            .lines()
            .map(serde_json::from_str)
            .collect::<std::result::Result<_, _>>()?;
        assert_eq!(lines[0]["export"]["rows"], 1);
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[1]["output"]["error"], "parse: unknown field `table`");
        assert!(diagnostics_thread(directory.path(), 9).is_err());
        Ok(())
    }

    #[test]
    fn failed_checks_refused_calls_and_component_phases_are_recorded() -> Result<()> {
        let (directory, db) = state()?;
        let check = error_output(&anyhow::Error::from(CheckRejected("key repeats".into())));
        settle(&db, 1, "link", "failed", check)?;
        let component = json!({"error":{"code":"fuel_exhausted"},"error_kind":"component_failure"});
        let call = settle(&db, 1, "convert", "failed", component)?;
        db.execute_batch("PRAGMA foreign_keys=OFF")?;
        db.execute(
            "INSERT INTO component_calls(attempt_id,release_id,input_digest,input_bytes,input_contract,
                 admitted_at,started_at,released_at,finished_at)
             VALUES(?1,1,'d',0,'c','2026-12-29T10:00:00.000Z','2026-12-29T10:00:00.250Z',
                 '2026-12-29T10:00:01.250Z',NULL)",
            [call],
        )?;
        // A name from a model is bounded and stripped of control characters.
        let name = format!("shell\n{}", "x".repeat(500));
        let refused = record_refused(
            &db,
            1,
            &name,
            &json!({}),
            "",
            "denied",
            &json!({"error":"unknown tool"}),
        );
        let refused = refused?;

        let report = diagnostics_thread(directory.path(), 1)?;
        let attempts = &report["runs"][0]["attempts"];
        assert_eq!(attempts[1]["outcome"], "rejected");
        assert_eq!(attempts[1]["class"], "check_rejection");
        assert_eq!(attempts[2]["class"], "component_failure");
        assert_eq!(
            attempts[2]["phases"],
            json!([{"name":"queued","ms":250},{"name":"executing","ms":1000}])
        );
        assert_eq!(attempts[3]["attempt_id"], refused);
        assert_eq!(attempts[3]["class"], "policy_denial");
        let tool = attempts[3]["tool"].as_str().unwrap();
        assert!(tool.starts_with("shellx") && tool.chars().count() == TOOL_NAME_CHARS);
        Ok(())
    }

    #[test]
    fn an_older_trigger_is_replaced() -> Result<()> {
        let (_directory, db) = state()?;
        db.execute_batch(
            "DROP TRIGGER attempts_classified;
             CREATE TRIGGER attempts_classified AFTER UPDATE OF status ON attempts
             BEGIN SELECT 1; END;",
        )?;
        migrate(&db)?;
        let id = settle(&db, 1, "t", "failed", json!({"error":"disk"}))?;
        let class: String = db.query_row(
            "SELECT failure_class FROM attempts WHERE id=?1",
            [id],
            |row| row.get(0),
        )?;
        assert_eq!(class, "runtime_error");
        Ok(())
    }

    #[test]
    fn the_report_spans_threads_and_filters_and_searches() -> Result<()> {
        let (directory, db) = state()?;
        settle(&db, 1, "propose", "failed", json!({"error":"Disk FULL"}))?;
        settle(
            &db,
            2,
            "propose",
            "completed",
            json!({"rows":[{"name":"Ada"}]}),
        )?;
        let report = |filter: DiagnosticsFilter| diagnostics_report(directory.path(), &filter);
        let count = |report: &Value| {
            report["tools"]
                .as_array()
                .unwrap()
                .iter()
                .map(|tool| tool["calls"].as_array().unwrap().len())
                .sum::<usize>()
        };

        let all = report(DiagnosticsFilter::default())?;
        assert_eq!((count(&all), all["total"].as_u64()), (3, Some(3)));
        assert_eq!(all["threads"], json!([1, 2]));
        assert_eq!(all["runs"][1]["thread_id"], 2);
        // A tool's calls in both threads are one count.
        assert_eq!(all["tools"][1]["calls"].as_array().unwrap().len(), 2);

        for (search, found) in [("disk full", 1), ("ada", 1), ("NAME", 1), ("other", 1)] {
            let filter = DiagnosticsFilter {
                search: Some(search.into()),
                ..Default::default()
            };
            let matched = report(filter)?;
            assert_eq!(count(&matched), found, "{search}");
            assert_eq!(matched["total"], 3);
        }
        let later = report(DiagnosticsFilter {
            since: Some("2999-01-01".into()),
            ..Default::default()
        })?;
        assert_eq!(count(&later), 0);
        assert!(later["runs"].as_array().unwrap().is_empty());
        let bad = DiagnosticsFilter {
            before: Some("yesterday".into()),
            ..Default::default()
        };
        assert!(report(bad).is_err());
        Ok(())
    }
}
