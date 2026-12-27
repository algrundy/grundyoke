//! Recorded `fec_import` attempts and their rows stay readable after the
//! tool was removed (decisions 0023 §1 and 0030 §5, invariant 12).

use anyhow::Result;
use rusqlite::{Connection, params};
use serde_json::json;

use crate::Actor;
use crate::thread_isolation::open;

const SHA256: &str = "a670edc1aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa66a20";

/// The retired tables as the removed importer created them, with fewer of the
/// 21 reported columns.
const RETIRED_TABLES: &str = "
    CREATE TABLE fec_imports (
        id INTEGER PRIMARY KEY, cycle INTEGER NOT NULL, sha256 TEXT NOT NULL,
        component_sha256 TEXT NOT NULL, limit_key INTEGER NOT NULL, rows INTEGER NOT NULL,
        FOREIGN KEY (cycle, sha256) REFERENCES fec_sources(cycle, sha256)
    ) STRICT;
    CREATE TABLE fec_indiv (
        import_id INTEGER NOT NULL REFERENCES fec_imports(id),
        source_line INTEGER NOT NULL, amount_cents INTEGER, name TEXT NOT NULL,
        PRIMARY KEY (import_id, source_line)
    ) WITHOUT ROWID, STRICT;";

fn tables(db: &Connection) -> Result<i64> {
    Ok(db.query_row(
        "SELECT count(*) FROM sqlite_schema WHERE name IN ('fec_imports', 'fec_indiv')",
        [],
        |row| row.get(0),
    )?)
}

#[test]
fn a_retired_import_stays_readable_and_is_not_served() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let run = {
        let c = open(dir.path())?;
        let run = c.begin(Actor::Human, "fec_import", false)?;
        let db = c.lock()?;
        assert_eq!(tables(&db)?, 0, "a new state does not create them");
        db.execute_batch(RETIRED_TABLES)?;
        db.execute(
            "INSERT INTO fec_sources VALUES('individual_contributions', 1980, ?1, 'https://www.fec.gov/x.zip', 8, 'itcont.txt')",
            [SHA256],
        )?;
        db.execute(
            "INSERT INTO fec_imports VALUES(1, 1980, ?1, '2a30', 25, 1)",
            [SHA256],
        )?;
        db.execute("INSERT INTO fec_indiv VALUES(1, 1, 50000, 'DOE, JANE')", [])?;
        db.execute(
            "INSERT INTO attempts(run_id, capability, version, arguments, effect, status, output)
             VALUES(?1, 'fec_import', '0.1.0', ?2, 'write_dataset', 'completed', ?3)",
            params![
                run.id,
                json!({"cycle": 1980, "sha256": SHA256, "max_rows": 25}).to_string(),
                json!({"attempt_id": 1, "result": {"import_id": 1, "sha256": SHA256, "rows": 1, "coverage": "prefix"}})
                    .to_string()
            ],
        )?;
        drop(db);
        c.finish(&run, true, "null")?;
        run
    };

    // Opening the state again migrates it and leaves the retired rows alone.
    let c = open(dir.path())?;
    let db = c.lock()?;
    assert_eq!(tables(&db)?, 2);
    let name: String = db.query_row(
        "SELECT name FROM fec_indiv WHERE import_id=1 AND source_line=1",
        [],
        |row| row.get(0),
    )?;
    assert_eq!(name, "DOE, JANE");
    drop(db);

    let record = crate::inspect(dir.path(), run.id)?;
    assert_eq!(record["attempts"][0]["capability"], "fec_import");
    assert_eq!(record["attempts"][0]["output"]["result"]["rows"], 1);
    let inspected = crate::observe(dir.path(), "run_inspect", json!({"run": run.id}))?;
    assert_eq!(
        inspected["attempts"][0]["references"],
        json!([{"kind": "import_id", "value": 1}, {"kind": "archive_sha256", "value": SHA256}])
    );
    assert!(sact::Capability::from_name("fec_import").is_none());
    Ok(())
}
