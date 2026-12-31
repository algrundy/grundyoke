//! What a run sends its model again (decision 0034, D4c). Older tool results
//! are shortened in the request when a run nears the window. Nothing recorded
//! changes, and the whole output stays readable by attempt ID through
//! `run_inspect`.

use anyhow::Result;
use rusqlite::params;
use serde_json::{Map, Value, json};

/// Results no longer than this are sent whole.
const WHOLE: usize = 1_500;
const STRING: usize = 200;
/// Serialized size of the leading items an array keeps.
const ARRAY: usize = 600;

fn prune(value: &Value) -> Value {
    match value {
        Value::String(text) if text.chars().count() > STRING => Value::String(format!(
            "{}… [{} characters]",
            text.chars().take(STRING).collect::<String>(),
            text.chars().count()
        )),
        Value::Array(items) => {
            let mut kept = Vec::new();
            let mut used = 0;
            for item in items {
                let item = prune(item);
                used += item.to_string().len();
                if used > ARRAY && !kept.is_empty() {
                    break;
                }
                kept.push(item);
            }
            if kept.len() < items.len() {
                kept.push(json!(format!(
                    "… {} more omitted",
                    items.len() - kept.len()
                )));
            }
            Value::Array(kept)
        }
        Value::Object(fields) => Value::Object(
            fields
                .iter()
                .map(|(key, value)| (key.clone(), prune(value)))
                .collect::<Map<_, _>>(),
        ),
        other => other.clone(),
    }
}

/// A shorter copy of one tool result, or `None` to send it whole. Only a
/// result that names its attempt is shortened, so it can always be read again.
pub(crate) fn shorten(run: i64, result: &Value) -> Option<(i64, Value)> {
    let attempt = result.get("attempt_id")?.as_i64()?;
    let before = result.to_string().len();
    if before <= WHOLE {
        return None;
    }
    let mut short = prune(result);
    short.as_object_mut()?.insert(
        "shortened".into(),
        json!(format!(
            "Older result, shortened to save room. To read all of it call run_inspect \
             with run {run} and attempt {attempt}."
        )),
    );
    (short.to_string().len() < before * 3 / 4).then_some((attempt, short))
}

impl crate::Coordinator {
    /// Shortens the older tool results of `run` for the request of `turn`,
    /// recording the first turn each attempt was shortened in.
    pub fn shorten_results(
        &self,
        run: &crate::Run,
        turn: usize,
        results: &[Value],
    ) -> Result<Vec<Option<Value>>> {
        let db = self.lock()?;
        results
            .iter()
            .map(|result| {
                let Some((attempt, short)) = shorten(run.id, result) else {
                    return Ok(None);
                };
                db.execute(
                    "INSERT OR IGNORE INTO context_cuts(run_id,attempt_id,turn,before_chars,after_chars)
                     VALUES(?1,?2,?3,?4,?5)",
                    params![
                        run.id,
                        attempt,
                        turn,
                        result.to_string().len(),
                        short.to_string().len()
                    ],
                )?;
                Ok(Some(short))
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_long_result_keeps_its_ids_counts_and_coverage() {
        let rows: Vec<Value> = (0..300)
            .map(|n| json!([format!("donor {n}"), "10.00"]))
            .collect();
        let note = "first 100 rows; a prefix sample";
        let result = json!({"attempt_id": 7, "result": {"coverage_note": note, "saved": {"result_id": 3},
            "row_count": 300, "text": "x".repeat(5_000), "rows": rows}});
        let (attempt, short) = shorten(2, &result).unwrap();
        assert_eq!(attempt, 7);
        assert_eq!(short["result"]["coverage_note"], note);
        assert_eq!(short["result"]["saved"]["result_id"], 3);
        assert_eq!(short["result"]["row_count"], 300);
        assert!(short.to_string().len() < 1_500, "{short}");
        assert!(
            short["shortened"]
                .as_str()
                .unwrap()
                .contains("run 2 and attempt 7")
        );
        // Short results, and results that could not be read again, are left alone.
        assert!(shorten(2, &json!({"attempt_id": 8, "result": "ok"})).is_none());
        assert!(shorten(2, &json!({"text": "x".repeat(5_000)})).is_none());
    }
}
