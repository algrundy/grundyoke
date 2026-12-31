//! Bounded views of runs and their attempts (`run_list`, `run_inspect`).
//!
//! These read the same `runs` and `attempts` rows as `inspect`, but return
//! a bounded summary: IDs, tools, statuses, timestamps, errors, and the
//! references each attempt returned. References are found with the
//! contract of the attempt's tool (`sact::contract`), so a new tool's IDs
//! appear here once its contract declares them.
//!
//! Each function takes a connection. A run's own attempt calls them inside
//! its completion transaction. A read-only observer calls [`list`] and
//! [`inspect`] through [`run_list`] and [`run_inspect`], which open a
//! read-only connection and never take the writer lock. SQLite's WAL lets
//! them read the last committed state while a writer works.
//!
//! Timestamps are SQLite `CURRENT_TIMESTAMP` values, in UTC.

use crate::diagnostics::ensure_argument;
use std::path::Path;

use anyhow::{Context, Result};
use rusqlite::{Connection, OptionalExtension, params};
use sact::contract::{self, Reference};
use sact::{
    Capability, DEFAULT_RUN_ATTEMPTS, DEFAULT_RUN_LIST, MAX_RUN_ATTEMPTS, MAX_RUN_LIST,
    RunInspectArgs, RunListArgs,
};
use serde_json::{Value, json};

const OBJECTIVE_CHARS: usize = 300;
const ANSWER_CHARS: usize = 2000;
const ARGUMENT_CHARS: usize = 400;
const ERROR_CHARS: usize = 600;
const REFERENCES_PER_ATTEMPT: usize = 12;

/// Lists runs from a read-only connection.
pub fn run_list(state: &Path, args: &RunListArgs) -> Result<Value> {
    list(&crate::components::read_only(state)?, args)
}

/// Inspects one run from a read-only connection.
pub fn run_inspect(state: &Path, args: &RunInspectArgs) -> Result<Value> {
    inspect(&crate::components::read_only(state)?, args)
}

pub(crate) fn list(db: &Connection, args: &RunListArgs) -> Result<Value> {
    let limit = args.limit.unwrap_or(DEFAULT_RUN_LIST);
    ensure_argument!(
        (1..=MAX_RUN_LIST).contains(&limit),
        "limit must be between 1 and {MAX_RUN_LIST}"
    );
    // A state no writer has migrated has no threads: its runs are unthreaded.
    let (thread, model) = if crate::threads::migrated(db)? {
        ("r.thread_id", "r.model")
    } else {
        ("NULL", "NULL")
    };
    let mut statement = db.prepare(&format!(
        "SELECT r.id, r.actor, r.status, r.objective, r.started_at, r.finished_at,
            (SELECT count(*) FROM attempts c WHERE c.run_id = r.id),
            a.id, a.capability, a.status, a.started_at, a.finished_at, {thread}, {model}
         FROM runs r
         LEFT JOIN attempts a ON a.id = (SELECT max(id) FROM attempts WHERE run_id = r.id)
         WHERE (?1 IS NULL OR r.status = ?1) AND (?2 IS NULL OR r.actor = ?2)
           AND (?3 IS NULL OR r.id < ?3) AND (?5 IS NULL OR {thread} = ?5)
         ORDER BY r.id DESC LIMIT ?4"
    ))?;
    let rows = statement.query_map(
        params![
            args.status.map(|status| status.name()),
            args.actor.map(|actor| actor.name()),
            args.before,
            limit,
            args.thread
        ],
        |row| {
            let latest = row.get::<_, Option<i64>>(7)?.map(|id| {
                Ok::<_, rusqlite::Error>(json!({
                    "attempt_id": id,
                    "tool": row.get::<_, String>(8)?,
                    "status": row.get::<_, String>(9)?,
                    "started_at": row.get::<_, String>(10)?,
                    "finished_at": row.get::<_, Option<String>>(11)?,
                }))
            });
            Ok(json!({
                "run_id": row.get::<_, i64>(0)?,
                "thread_id": row.get::<_, Option<i64>>(12)?,
                "model": row.get::<_, Option<String>>(13)?,
                "actor": row.get::<_, String>(1)?,
                "status": row.get::<_, String>(2)?,
                "objective": clip(&row.get::<_, String>(3)?, OBJECTIVE_CHARS),
                "started_at": row.get::<_, String>(4)?,
                "finished_at": row.get::<_, Option<String>>(5)?,
                "attempts": row.get::<_, i64>(6)?,
                "latest_attempt": latest.transpose()?,
            }))
        },
    )?;
    let runs = rows.collect::<rusqlite::Result<Vec<_>>>()?;
    let next_before = (runs.len() == limit as usize)
        .then(|| runs.last().and_then(|run| run["run_id"].as_i64()))
        .flatten();
    Ok(json!({
        "as_of": now(db)?,
        "timezone": "UTC",
        "filters": {
            "status": args.status.map(|status| status.name()),
            "actor": args.actor.map(|actor| actor.name()),
            "thread": args.thread,
            "before": args.before,
            "limit": limit,
        },
        "runs": runs,
        "next_before": next_before,
    }))
}

/// Characters of an attempt's output returned by one call.
const OUTPUT_PART: usize = 4_000;

/// One part of an attempt's recorded output, so a result a run shortened, or
/// one from an earlier run, can be read whole (decision 0034, D4c).
fn output_part(db: &Connection, args: &RunInspectArgs, attempt: i64) -> Result<Value> {
    let output: Option<String> = db
        .query_row(
            "SELECT output FROM attempts WHERE id=?1 AND run_id=?2",
            params![attempt, args.run],
            |row| row.get(0),
        )
        .optional()?
        .with_context(|| format!("run {} has no attempt {attempt}", args.run))?;
    let text = output.unwrap_or_default();
    let total = text.chars().count();
    let start = usize::try_from(args.output_offset.unwrap_or(0))
        .unwrap_or(total)
        .min(total);
    let part: String = text.chars().skip(start).take(OUTPUT_PART).collect();
    let next = start + part.chars().count();
    Ok(json!({
        "run_id": args.run,
        "attempt": attempt,
        "output": part,
        "offset": start,
        "total_chars": total,
        "next_offset": (next < total).then_some(next),
    }))
}

pub(crate) fn inspect(db: &Connection, args: &RunInspectArgs) -> Result<Value> {
    if let Some(attempt) = args.attempt {
        return output_part(db, args, attempt);
    }
    ensure_argument!(args.output_offset.is_none(), "output_offset needs attempt");
    let offset = args.attempt_offset.unwrap_or(0);
    let limit = args.attempt_limit.unwrap_or(DEFAULT_RUN_ATTEMPTS);
    ensure_argument!(
        (1..=MAX_RUN_ATTEMPTS).contains(&limit),
        "attempt_limit must be between 1 and {MAX_RUN_ATTEMPTS}"
    );
    let as_of = now(db)?;
    let admission = if crate::threads::migrated(db)? {
        "thread_id, model, model_override, profile_sha256, preamble_sha256"
    } else {
        "NULL, NULL, NULL, NULL, NULL"
    };
    let (actor, objective, status, result, started_at, finished_at, prompt): (
        String,
        String,
        String,
        Option<String>,
        String,
        Option<String>,
        Value,
    ) = db
        .query_row(
            &format!(
                "SELECT actor, objective, status, result, started_at, finished_at, {admission}
                 FROM runs WHERE id = ?1"
            ),
            [args.run],
            |row| {
                Ok((
                    row.get(0)?,
                    row.get(1)?,
                    row.get(2)?,
                    row.get(3)?,
                    row.get(4)?,
                    row.get(5)?,
                    json!({
                        "thread_id": row.get::<_, Option<i64>>(6)?,
                        "model": row.get::<_, Option<String>>(7)?,
                        "model_override": row.get::<_, Option<bool>>(8)?,
                        "profile_sha256": row.get::<_, Option<String>>(9)?,
                        "preamble_sha256": row.get::<_, Option<String>>(10)?,
                    }),
                ))
            },
        )
        .optional()?
        .with_context(|| format!("no run {}; run_list shows recent runs", args.run))?;
    let total: i64 = db.query_row(
        "SELECT count(*) FROM attempts WHERE run_id = ?1",
        [args.run],
        |row| row.get(0),
    )?;
    let mut statement = db.prepare(
        "SELECT id, capability, status, arguments, decision, output, started_at, finished_at
         FROM attempts WHERE run_id = ?1 ORDER BY id LIMIT ?2 OFFSET ?3",
    )?;
    let attempts = statement
        .query_map(params![args.run, limit, offset], |row| {
            Ok(Attempt {
                id: row.get(0)?,
                tool: row.get(1)?,
                status: row.get(2)?,
                arguments: row.get(3)?,
                decision: row.get(4)?,
                output: row.get(5)?,
                started_at: row.get(6)?,
                finished_at: row.get(7)?,
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let latest = db
        .query_row(
            "SELECT id, capability, status, started_at, finished_at FROM attempts
             WHERE run_id = ?1 ORDER BY id DESC LIMIT 1",
            [args.run],
            |row| {
                Ok((
                    row.get::<_, i64>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, String>(3)?,
                    row.get::<_, Option<String>>(4)?,
                ))
            },
        )
        .optional()?;

    // A completed Wallace run records {"answer": ...}; other runs record an
    // error text or a tool output.
    let recorded = result.as_deref().map(|text| {
        serde_json::from_str::<Value>(text)
            .ok()
            .and_then(|value| {
                value
                    .get("answer")
                    .and_then(Value::as_str)
                    .map(str::to_owned)
            })
            .map_or_else(
                || json!({"text": clip(text, ANSWER_CHARS)}),
                |answer| json!({"answer": clip(&answer, ANSWER_CHARS)}),
            )
    });
    let recorded_state = describe(
        args.run,
        &status,
        finished_at.as_deref(),
        total,
        latest.as_ref(),
    );
    let next_offset = (i64::from(offset) + attempts.len() as i64) < total;
    Ok(json!({
        "as_of": as_of,
        "timezone": "UTC",
        "run": {
            "run_id": args.run,
            "actor": actor,
            "objective": clip(&objective, ANSWER_CHARS),
            "thread_id": prompt["thread_id"],
            "model": prompt["model"],
            "model_override": prompt["model_override"],
            "profile_sha256": prompt["profile_sha256"],
            "preamble_sha256": prompt["preamble_sha256"],
            "input": crate::memory::receipt(db,args.run,false)?,
            "status": status,
            "started_at": started_at,
            "finished_at": finished_at,
            "result": recorded,
        },
        "recorded_state": recorded_state,
        "latest_attempt": latest.map(|(id, tool, status, started_at, finished_at)| json!({
            "attempt_id": id, "tool": tool, "status": status,
            "started_at": started_at, "finished_at": finished_at,
        })),
        "attempts_total": total,
        "attempt_offset": offset,
        "attempts": attempts.iter().map(Attempt::summary).collect::<Vec<_>>(),
        "next_attempt_offset": next_offset.then(|| offset + attempts.len() as u32),
        "datasets": datasets(db, args.run)?,
    }))
}

struct Attempt {
    id: i64,
    tool: String,
    status: String,
    arguments: String,
    decision: Option<String>,
    output: Option<String>,
    started_at: String,
    finished_at: Option<String>,
}

impl Attempt {
    fn summary(&self) -> Value {
        let output = self
            .output
            .as_deref()
            .and_then(|text| serde_json::from_str::<Value>(text).ok());
        let error = output.as_ref().and_then(|output| match &output["error"] {
            Value::Null => None,
            Value::String(text) => Some(clip(text, ERROR_CHARS)),
            other => Some(clip(&other.to_string(), ERROR_CHARS)),
        });
        json!({
            "attempt_id": self.id,
            "tool": self.tool,
            "status": self.status,
            "started_at": self.started_at,
            "finished_at": self.finished_at,
            "arguments": clip(&self.arguments, ARGUMENT_CHARS),
            "decision": self.decision,
            "error": error,
            "references": output.as_ref().map(|output| references(&self.tool, output)).unwrap_or_default(),
        })
    }
}

/// The references an attempt's output carries, as its tool's contract
/// declares them. The attempt's own ID is already in the summary.
pub(crate) fn references(tool: &str, output: &Value) -> Vec<Value> {
    let declared: Vec<Reference> = match Capability::from_name(tool) {
        Some(capability) => capability.contract().returns,
        None => contract::retired_returns(tool),
    };
    let mut found = Vec::new();
    for reference in declared.iter().filter(|r| r.pointer != "/attempt_id") {
        for value in contract::resolve(output, reference.pointer) {
            let item = json!({"kind": reference.kind, "value": value});
            if found.len() < REFERENCES_PER_ATTEMPT && !found.contains(&item) {
                found.push(item);
            }
        }
    }
    found
}

/// One sentence stating what the latest receipts show, and nothing more.
fn describe(
    run: i64,
    status: &str,
    finished_at: Option<&str>,
    total: i64,
    latest: Option<&(i64, String, String, String, Option<String>)>,
) -> String {
    match (status, latest) {
        ("running", None) => format!("Run {run} is running and has no recorded attempts yet."),
        ("running", Some((id, tool, attempt, started, None))) => format!(
            "Run {run} is running. Its latest recorded attempt, {id} ({tool}), is recorded as {attempt} since {started} UTC and has no recorded outcome yet."
        ),
        ("running", Some((id, tool, attempt, _, Some(finished)))) => format!(
            "Run {run} is running. Its latest recorded attempt, {id} ({tool}), was recorded {attempt} at {finished} UTC; no later attempt is recorded."
        ),
        (_, None) => format!(
            "Run {run} is recorded as {status} at {} UTC with no attempts.",
            finished_at.unwrap_or("an unrecorded time")
        ),
        (_, Some((id, tool, attempt, _, _))) => format!(
            "Run {run} is recorded as {status} at {} UTC after {total} attempts. The last recorded attempt, {id} ({tool}), is {attempt}.",
            finished_at.unwrap_or("an unrecorded time")
        ),
    }
}

/// Revisions and links the run committed, without their full evidence.
fn datasets(db: &Connection, run: i64) -> Result<Value> {
    let revisions = db
        .prepare(
            "SELECT json_object('revision_id', r.id, 'table', r.table_name, 'cycle', r.scope,
                'coverage', r.coverage, 'rows', r.rows, 'attempt_id', r.attempt_id)
             FROM dataset_revisions r JOIN attempts a ON a.id = r.attempt_id
             WHERE a.run_id = ?1 AND r.status = 'published' ORDER BY r.id",
        )?
        .query_map([run], |row| row.get::<_, String>(0))?
        .map(|text| Ok(serde_json::from_str::<Value>(&text?)?))
        .collect::<Result<Vec<_>>>()?;
    let links = db
        .prepare(
            "SELECT json_object('link_id', l.id, 'left_revision', l.left_revision,
                'right_revision', l.right_revision, 'matched', l.matched,
                'unmatched', l.unmatched, 'attempt_id', l.attempt_id)
             FROM table_links l JOIN attempts a ON a.id = l.attempt_id
             WHERE a.run_id = ?1 ORDER BY l.id",
        )?
        .query_map([run], |row| row.get::<_, String>(0))?
        .map(|text| Ok(serde_json::from_str::<Value>(&text?)?))
        .collect::<Result<Vec<_>>>()?;
    Ok(json!({"revisions": revisions, "links": links}))
}

pub(crate) fn now(db: &Connection) -> Result<String> {
    Ok(
        db.query_row("SELECT strftime('%Y-%m-%d %H:%M:%S', 'now')", [], |row| {
            row.get(0)
        })?,
    )
}

pub(crate) fn clip(text: &str, limit: usize) -> String {
    match text.char_indices().nth(limit) {
        Some((end, _)) => format!(
            "{}… ({} more characters)",
            &text[..end],
            text[end..].chars().count()
        ),
        None => text.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn state() -> Result<Connection> {
        let db = Connection::open_in_memory()?;
        db.execute_batch(include_str!("schema.sql"))?;
        db.execute_batch(
            r#"INSERT INTO runs(actor, objective, full_granted, status, result, finished_at)
                 VALUES('wallace', 'rank donors', 0, 'completed', '{"answer":"Top names..."}', '2026-12-13 15:25:05');
               INSERT INTO attempts(run_id, capability, version, arguments, effect, status, output, finished_at)
                 VALUES(1, 'fec_download', '0', '{"cycle":2026}', 'retain_source', 'completed',
                        '{"attempt_id":1,"result":{"sha256":"7aa1","cycle":2026}}', '2026-12-13 15:23:20');
               INSERT INTO attempts(run_id, capability, version, arguments, effect, status, output)
                 VALUES(1, 'fec_import', '0', '{}', 'write_dataset', 'failed', '{"error":"component missing"}');
               INSERT INTO runs(actor, objective, full_granted) VALUES('human', 'dataset_query', 0);
               INSERT INTO attempts(run_id, capability, version, arguments, effect, status)
                 VALUES(2, 'dataset_query', '0', '{"revision":1,"sql":"SELECT 1"}', 'query_dataset', 'running');
               INSERT INTO runs(actor, objective, full_granted) VALUES('wallace', 'just started', 0);"#,
        )?;
        Ok(db)
    }

    #[test]
    fn one_attempts_whole_output_is_read_in_parts() -> Result<()> {
        let db = state()?;
        db.execute(
            "UPDATE attempts SET output=?1 WHERE id=2",
            [format!("{{\"text\":\"{}\"}}", "é".repeat(5_000))],
        )?;
        let read = |args: Value| inspect(&db, &serde_json::from_value(args)?);
        let first = read(json!({"run": 1, "attempt": 2}))?;
        assert_eq!(first["next_offset"], 4_000);
        let rest = read(json!({"run": 1, "attempt": 2, "output_offset": 4_000}))?;
        assert_eq!(rest["next_offset"], Value::Null);
        assert_eq!(rest["total_chars"], 5_011);
        assert!(read(json!({"run": 2, "attempt": 2})).is_err());
        Ok(())
    }

    #[test]
    fn inspect_reports_receipts_references_and_the_recorded_state() -> Result<()> {
        let db = state()?;
        let report = inspect(
            &db,
            &RunInspectArgs {
                run: 1,
                attempt_offset: None,
                attempt_limit: None,
                attempt: None,
                output_offset: None,
            },
        )?;
        assert_eq!(report["run"]["result"]["answer"], "Top names...");
        assert_eq!(report["attempts_total"], 2);
        assert_eq!(
            report["attempts"][0]["references"],
            json!([{"kind": "archive_sha256", "value": "7aa1"}])
        );
        assert_eq!(report["attempts"][1]["error"], "component missing");
        assert_eq!(
            report["recorded_state"],
            "Run 1 is recorded as completed at 2026-12-13 15:25:05 UTC after 2 attempts. The last recorded attempt, 2 (fec_import), is failed."
        );

        let live = inspect(
            &db,
            &RunInspectArgs {
                run: 2,
                attempt_offset: None,
                attempt_limit: None,
                attempt: None,
                output_offset: None,
            },
        )?;
        let state = live["recorded_state"].as_str().unwrap();
        assert!(state.starts_with("Run 2 is running. Its latest recorded attempt, 3 (dataset_query), is recorded as running since "), "{state}");
        assert!(state.ends_with("has no recorded outcome yet."));
        let empty = inspect(
            &db,
            &RunInspectArgs {
                run: 3,
                attempt_offset: None,
                attempt_limit: None,
                attempt: None,
                output_offset: None,
            },
        )?;
        assert_eq!(
            empty["recorded_state"],
            "Run 3 is running and has no recorded attempts yet."
        );

        let page = inspect(
            &db,
            &RunInspectArgs {
                run: 1,
                attempt_offset: Some(1),
                attempt_limit: Some(1),
                attempt: None,
                output_offset: None,
            },
        )?;
        assert_eq!(page["attempts"][0]["attempt_id"], 2);
        assert_eq!(page["next_attempt_offset"], Value::Null);
        assert!(
            inspect(
                &db,
                &RunInspectArgs {
                    run: 9,
                    attempt_offset: None,
                    attempt_limit: None,
                    attempt: None,
                    output_offset: None,
                }
            )
            .is_err()
        );
        Ok(())
    }

    #[test]
    fn list_filters_by_typed_status_and_actor() -> Result<()> {
        let db = state()?;
        let running = list(
            &db,
            &RunListArgs {
                status: Some(sact::RunStatus::Running),
                ..Default::default()
            },
        )?;
        let ids: Vec<_> = running["runs"]
            .as_array()
            .unwrap()
            .iter()
            .map(|run| run["run_id"].clone())
            .collect();
        assert_eq!(ids, [json!(3), json!(2)]);
        assert_eq!(
            running["runs"][1]["latest_attempt"]["tool"],
            "dataset_query"
        );
        assert_eq!(running["runs"][0]["latest_attempt"], Value::Null);
        let wallace = list(
            &db,
            &RunListArgs {
                actor: Some(sact::RunActor::Wallace),
                limit: Some(1),
                ..Default::default()
            },
        )?;
        assert_eq!(wallace["runs"][0]["run_id"], 3);
        assert_eq!(wallace["next_before"], 3);
        let older = list(
            &db,
            &RunListArgs {
                actor: Some(sact::RunActor::Wallace),
                before: Some(3),
                ..Default::default()
            },
        )?;
        assert_eq!(older["runs"][0]["run_id"], 1);
        assert!(
            list(
                &db,
                &RunListArgs {
                    limit: Some(0),
                    ..Default::default()
                }
            )
            .is_err()
        );
        Ok(())
    }

    #[test]
    fn long_text_is_clipped_with_a_count() {
        assert_eq!(clip("abcdef", 3), "abc… (3 more characters)");
        assert_eq!(clip("abc", 3), "abc");
    }
}
