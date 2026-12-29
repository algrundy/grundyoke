//! Where each digest a call used came from (plan 0032, slice 5).
//!
//! A SHA-256 or labelled digest in a call's arguments is looked for in what
//! the run had been given: an earlier completed call of the same thread, the
//! prompt, the admitted thread context, or the artifact registry. One found
//! nowhere is flagged for review. The flag is not a finding of fabrication,
//! and only whole 64-digit values are recognised.

use std::collections::HashMap;
use std::collections::hash_map::Entry;

use anyhow::Result;
use rusqlite::{Connection, OptionalExtension};
use serde_json::{Value, json};

/// Digests compare by their hex digits, so `sha256:AB..` and `ab..` match.
fn key(digest: &str) -> String {
    digest
        .rsplit_once(':')
        .map_or(digest, |(_, hex)| hex)
        .to_ascii_lowercase()
}

fn digests(value: &Value) -> Vec<String> {
    let mut found = Vec::new();
    crate::diagnostics::collect_digests(value, &mut found);
    found.sort();
    found.dedup();
    found
}

/// What a Wallace run was given at admission.
fn admitted(db: &Connection, run: i64, objective: &str) -> Result<(String, String)> {
    let context = if db
        .prepare("SELECT 1 FROM sqlite_master WHERE name='prompt_inputs'")?
        .exists([])?
    {
        db.query_row(
            "SELECT context FROM prompt_inputs WHERE run_id=?1",
            [run],
            |row| row.get::<_, String>(0),
        )
        .optional()?
        .unwrap_or_default()
    } else {
        String::new()
    };
    Ok((objective.to_ascii_lowercase(), context.to_ascii_lowercase()))
}

fn registered(db: &Connection, hex: &str) -> Result<bool> {
    Ok(db
        .prepare("SELECT 1 FROM sqlite_master WHERE name='artifacts'")?
        .exists([])?
        && db
            .prepare(
                "SELECT 1 FROM artifacts WHERE lower(substr(digest, instr(digest, ':')+1))=?1",
            )?
            .exists([hex])?)
}

/// Adds `lineage` and `unsourced` to records given in attempt-ID order.
pub(crate) fn trace(db: &Connection, records: &mut [Value]) -> Result<()> {
    // (thread, or the run when it has none; hex) to the first call returning it.
    let mut returned: HashMap<(String, String), i64> = HashMap::new();
    let mut prompts: HashMap<i64, (String, String)> = HashMap::new();
    for record in records.iter_mut() {
        let run = record["run_id"].as_i64().unwrap_or_default();
        let scope = match record["thread_id"].as_i64() {
            Some(thread) => format!("thread {thread}"),
            None => format!("run {run}"),
        };
        // An operator's values are theirs; only Wallace's are traced.
        let traced = record["actor"] == "wallace";
        let used = digests(&record["arguments"]);
        let mut lineage = Vec::new();
        let mut unsourced = 0;
        for value in used.iter().filter(|_| traced) {
            let hex = key(value);
            let from = returned.get(&(scope.clone(), hex.clone())).copied();
            let source = if from.is_some() {
                Some("attempt")
            } else {
                let (objective, context) = match prompts.entry(run) {
                    Entry::Occupied(found) => found.into_mut(),
                    Entry::Vacant(slot) => {
                        let objective = record["objective"].as_str().unwrap_or_default();
                        slot.insert(admitted(db, run, objective)?)
                    }
                };
                if objective.contains(&hex) {
                    Some("prompt")
                } else if context.contains(&hex) {
                    Some("context")
                } else if registered(db, &hex)? {
                    Some("registry")
                } else {
                    None
                }
            };
            unsourced += usize::from(source.is_none());
            lineage.push(json!({"value": value, "from": from, "source": source}));
        }
        if record["status"] == "completed" {
            // A call echoing its own argument back does not give it a source.
            let echoed: Vec<String> = used.iter().map(|value| key(value)).collect();
            let attempt = record["attempt_id"].as_i64().unwrap_or_default();
            for value in digests(&record["output"]) {
                let hex = key(&value);
                if !echoed.contains(&hex) {
                    returned.entry((scope.clone(), hex)).or_insert(attempt);
                }
            }
        }
        record["lineage"] = json!(lineage);
        record["unsourced"] = json!(unsourced);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn digests_are_traced_within_a_thread_and_echoes_do_not_count() -> Result<()> {
        let db = Connection::open_in_memory()?;
        db.execute_batch(include_str!("schema.sql"))?;
        let [a, b, c] = ["a", "b", "c"].map(|digit| digit.repeat(64));
        db.execute(
            "INSERT INTO artifacts(digest,bytes,origin) VALUES(?1,0,'operator')",
            [format!("blake3:{c}")],
        )?;
        let call = |id: i64, thread: i64, arguments: Value, output: Value| {
            json!({"attempt_id":id,"run_id":thread,"thread_id":thread,"actor":"wallace",
                   "objective":"q","status":"completed","arguments":arguments,"output":output})
        };
        let mut records = vec![
            call(1, 1, json!({}), json!({"sha256": a})),
            // Invented, and echoed back by the call that used it.
            call(2, 1, json!({"sha256": b}), json!({"sha256": b})),
            call(
                3,
                1,
                json!({"x": format!("sha256:{a}"), "y": b, "z": c}),
                json!({}),
            ),
            // The same value in another thread was never given to it.
            call(4, 2, json!({"sha256": a}), json!({})),
        ];
        trace(&db, &mut records)?;
        let sources = |index: usize| -> Vec<Value> {
            records[index]["lineage"]
                .as_array()
                .unwrap()
                .iter()
                .map(|entry| json!([entry["source"], entry["from"]]))
                .collect()
        };
        assert_eq!(records[1]["unsourced"], 1);
        // Order follows the sorted argument values: b, c, then sha256:a.
        assert_eq!(
            sources(2),
            [
                json!([null, null]),
                json!(["registry", null]),
                json!(["attempt", 1])
            ]
        );
        assert_eq!(records[3]["unsourced"], 1);
        Ok(())
    }
}
