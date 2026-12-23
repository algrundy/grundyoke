//! The limits a caller may omit, give, or exceed, pinned at their current
//! values before decision 0020's review changes any of them.
//!
//! Each bound states the invariant it serves: response rows and timeouts
//! keep data out of the model's context and protect the host (08), and a
//! refusal is recorded as a failed attempt rather than silently clamped
//! (16). Publication row limits are covered through `row_limit`, which both
//! FEC write tools share.

use anyhow::Result;
use serde_json::{Value, json};

use std::sync::Arc;

use crate::local::row_limit;
use crate::thread_isolation::{open, publish};
use crate::{Actor, Coordinator, Run};

/// Three rows crossed with a hundred: 300 rows, more than the default view.
const WIDE: &str = "SELECT ID, n FROM dataset, range(100) AS t(n) ORDER BY ALL";

async fn query(c: &Arc<Coordinator>, run: &Run, revision: i64, extra: Value) -> Result<Value> {
    let mut arguments = json!({"revision": revision, "sql": WIDE});
    arguments
        .as_object_mut()
        .expect("an object")
        .extend(extra.as_object().expect("an object").clone());
    c.query_dataset(run, arguments).await
}

#[test]
fn publication_row_limits_default_bound_and_refuse() {
    // Omitted: the legacy import's fixed 1000-row sample. fec_publish_table
    // refuses an omitted coverage before it gets here.
    assert_eq!(
        row_limit(false, None).unwrap(),
        Some(sact::DEFAULT_SAMPLE_ROWS)
    );
    assert_eq!(row_limit(false, Some(5)).unwrap(), Some(5));
    assert_eq!(
        row_limit(false, Some(sact::MAX_SAMPLE_ROWS)).unwrap(),
        Some(sact::MAX_SAMPLE_ROWS)
    );
    assert_eq!(row_limit(true, None).unwrap(), None);
    for invalid in [0, sact::MAX_SAMPLE_ROWS + 1] {
        let error = row_limit(false, Some(invalid)).unwrap_err().to_string();
        assert!(error.contains("between 1 and 100000"), "{error}");
    }
    let error = row_limit(true, Some(5)).unwrap_err().to_string();
    assert!(error.contains("cannot be combined"), "{error}");
}

#[tokio::test]
async fn query_rows_and_timeouts_default_bound_and_refuse() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let c = open(dir.path())?;
    let run = c.begin(Actor::Human, "bounds", true)?;
    let revision = publish(&c, &run)?;
    // Omitted: 100 rows shown, 30 s, and the receipt says so.
    let out = query(&c, &run, revision, json!({})).await?["result"].take();
    assert_eq!(out["row_count"], sact::DEFAULT_QUERY_ROWS);
    assert_eq!(out["truncated"], "max_rows");
    assert_eq!(out["limits"]["max_rows"], sact::DEFAULT_QUERY_ROWS);
    assert_eq!(
        out["limits"]["timeout_ms"],
        sact::DEFAULT_QUERY_TIMEOUT_SECONDS * 1000
    );
    // With save the default view is a 10-row preview, and every row is kept.
    let out = query(&c, &run, revision, json!({"save": true})).await?["result"].take();
    assert_eq!(out["row_count"], sact::DEFAULT_SAVE_PREVIEW_ROWS);
    assert_eq!(out["saved"]["rows"], 300);
    // Explicit values are used as given and recorded.
    let out = query(
        &c,
        &run,
        revision,
        json!({"max_rows": 7, "timeout_seconds": 5}),
    )
    .await?["result"]
        .take();
    assert_eq!(out["row_count"], 7);
    assert_eq!(out["limits"]["timeout_ms"], 5000);
    let out = query(
        &c,
        &run,
        revision,
        json!({"max_rows": sact::MAX_QUERY_ROWS}),
    )
    .await?["result"]
        .take();
    assert_eq!(out["row_count"], 300);
    assert_eq!(out["truncated"], Value::Null);
    // Zero and over-limit values are refused, never clamped, and the refusal
    // is a recorded failed attempt.
    for (extra, expected) in [
        (
            json!({"max_rows": 0}),
            "max_rows must be between 1 and 1000",
        ),
        (
            json!({"max_rows": sact::MAX_QUERY_ROWS + 1}),
            "max_rows must be between 1 and 1000",
        ),
        (
            json!({"timeout_seconds": 0}),
            "timeout_seconds must be between 1 and 120",
        ),
        (
            json!({"timeout_seconds": sact::MAX_QUERY_TIMEOUT_SECONDS + 1}),
            "timeout_seconds must be between 1 and 120",
        ),
    ] {
        let error = format!("{:#}", query(&c, &run, revision, extra).await.unwrap_err());
        assert!(error.contains(expected), "{error}");
        let (status, output): (String, String) = c.lock()?.query_row(
            "SELECT status, output FROM attempts WHERE run_id=?1 ORDER BY id DESC LIMIT 1",
            [run.id],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )?;
        assert_eq!(status, "failed");
        assert!(output.contains(expected), "{output}");
    }
    // An invalid type never reaches the bounds check, and is recorded too.
    let error = format!(
        "{:#}",
        query(&c, &run, revision, json!({"max_rows": -1}))
            .await
            .unwrap_err()
    );
    assert!(error.contains("failed: invalid number"), "{error}");
    Ok(())
}
