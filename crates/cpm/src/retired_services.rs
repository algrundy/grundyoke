//! Recorded external service calls stay readable after the service path was
//! removed (decision 0016, invariant 12).
//!
//! The rows are written in the shape the removed `cpm::services` wrote them,
//! copied from a call recorded on Smackstation before the removal (plan 0019,
//! task 5: disposable state `service-retire-demo`, run 4).

use anyhow::Result;
use rusqlite::params;
use serde_json::{Value, json};

use crate::Actor;
use crate::thread_isolation::open;

const INPUT: &str = "blake3:decd180d5b6ad807aebaee4465d9c48c4203e9ef2641fbbd77e32a428064e06c";
const BINDING: &str = "blake3:f0e3bf79ee93d7c0f5800afa27ebf6bab84674b0b07838e2fcb65a7a8168f1ec";
const KEY: &str = "codiak-866f0b4b8d53087c888a6c46b2420985f40aea71503844e94f078a11f3dc6469";

#[test]
fn a_retired_service_call_stays_readable_and_is_not_served() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let c = open(dir.path())?;
    let run = c.begin(Actor::Human, "sact_echo", false)?;
    let attempt = {
        let db = c.lock()?;
        db.execute(
            "INSERT INTO artifacts(digest, bytes, origin) VALUES(?1, 28, 'operator')",
            [INPUT],
        )?;
        db.execute(
            "INSERT INTO service_bindings(tool, version, config_digest, config, status)
             VALUES('sact_echo', '0.0.1', ?1, '{}', 'approved')",
            [BINDING],
        )?;
        db.execute(
            "INSERT INTO attempts(run_id, capability, version, arguments, effect, decision, status, output)
             VALUES(?1, 'sact_echo', '0.0.1', ?2, 'invoke_service',
                    'approved service may derive artifacts from a pinned input', 'completed', ?3)",
            params![
                run.id,
                json!({"input": INPUT}).to_string(),
                json!({"receipt": {
                    "service": {"id": "echo", "version": "0.0.1", "binding": "echo", "binding_digest": BINDING},
                    "input": {"digest": INPUT, "contract": "document.csv"},
                    "idempotency_key": KEY,
                    "outputs": [{"digest": INPUT, "bytes": 28}],
                }})
                .to_string()
            ],
        )?;
        let attempt = db.last_insert_rowid();
        db.execute(
            "INSERT INTO service_calls(attempt_id, binding_id, input_digest, idempotency_key)
             VALUES(?1, 1, ?2, ?3)",
            params![attempt, INPUT, KEY],
        )?;
        db.execute(
            "UPDATE runs SET status='completed', finished_at=CURRENT_TIMESTAMP WHERE id=?1",
            [run.id],
        )?;
        attempt
    };

    // The operator's inspection shows the binding, input and key.
    let record = crate::inspect(dir.path(), run.id)?;
    let recorded = &record["attempts"][0];
    assert_eq!(recorded["id"], attempt);
    assert_eq!(recorded["capability"], "sact_echo");
    assert_eq!(
        recorded["service_call"],
        json!({"binding_digest": BINDING, "input": INPUT, "idempotency_key": KEY})
    );
    // run_inspect reads it with the generic registered-tool references.
    let inspected = crate::observe(dir.path(), "run_inspect", json!({"run": run.id}))?;
    let references = &inspected["attempts"][0]["references"];
    assert!(
        references
            .as_array()
            .is_some_and(|all| all.iter().any(|r| r["value"] == INPUT)),
        "{references}"
    );
    // Nothing serves the approved binding any more.
    let tools: Vec<Value> = c
        .registered_tools()?
        .into_iter()
        .map(|tool| json!(tool.name))
        .collect();
    assert!(!tools.contains(&json!("sact_echo")), "{tools:?}");
    Ok(())
}
