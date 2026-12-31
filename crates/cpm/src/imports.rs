//! Whole-dataset publication: who may authorize it (decision 0034, D1).
//!
//! A full publication that nothing yet allows records an import request. Only
//! an operator command decides it: there is no tool for approval, so nothing
//! said to or by a model can grant one. An approval covers one definition over
//! one retained source, which publishes exactly one revision.

use std::path::Path;

use anyhow::{Context, Result, ensure};
use rusqlite::{Connection, OptionalExtension, params};
use serde_json::{Value, json};

use crate::diagnostics::ensure_argument;

/// What the call site knows about the publication being asked for.
pub(crate) struct Wanted<'a> {
    pub definition: i64,
    pub dataset: &'a str,
    pub scope: String,
    pub source_sha256: &'a str,
    pub member: &'a str,
    pub normalizer: &'a str,
    pub archive_bytes: u64,
    pub member_bytes: u64,
}

pub(crate) struct Gate {
    pub allowed: bool,
    pub reason: String,
    /// The request this decision rests on or created.
    pub request: Option<i64>,
}

fn size(bytes: u64) -> String {
    match bytes {
        0..=1_048_575 => format!("{} KiB", bytes.div_ceil(1024)),
        1_048_576..=1_073_741_823 => format!("{:.1} MiB", bytes as f64 / 1_048_576.0),
        _ => format!("{:.1} GiB", bytes as f64 / 1_073_741_824.0),
    }
}

/// The newest request for exactly this publication, with the operator's latest
/// decision on it (empty when undecided).
fn request_for(db: &Connection, wanted: &Wanted<'_>) -> Result<Option<(i64, String)>> {
    Ok(db
        .query_row(
            "SELECT r.id, coalesce((SELECT CASE approved WHEN 1 THEN 'approved' ELSE 'refused' END
                 FROM import_decisions d WHERE d.request_id=r.id ORDER BY d.id DESC LIMIT 1), '')
             FROM import_requests r
             WHERE definition_id=?1 AND source_sha256=?2 AND member=?3 AND normalizer=?4
             ORDER BY r.id DESC LIMIT 1",
            params![
                wanted.definition,
                wanted.source_sha256,
                wanted.member,
                wanted.normalizer
            ],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()?)
}

/// Decides one full publication, recording a request when it is refused for
/// lack of approval.
pub(crate) fn gate(
    db: &Connection,
    run: i64,
    actor: &str,
    server_grant: bool,
    attempt: i64,
    wanted: &Wanted<'_>,
) -> Result<Gate> {
    let existing = request_for(db, wanted)?;
    let budget: Option<i64> = db
        .query_row(
            "SELECT budget_bytes FROM unattended_runs WHERE run_id=?1",
            [run],
            |row| row.get(0),
        )
        .optional()?;
    let decision = existing.as_ref().map_or("", |(_, decision)| decision);
    let ruled = crules::decide_import(&crules::Import {
        actor,
        server_grant,
        decision,
        unattended: budget.is_some(),
        member_bytes: wanted.member_bytes,
        budget_bytes: budget.map_or(0, |bytes| bytes.max(0) as u64),
    })?;
    if ruled.allowed {
        let rests_on = (decision == "approved").then(|| existing.as_ref().map(|(id, _)| *id));
        return Ok(Gate {
            allowed: true,
            reason: ruled.reason,
            request: rests_on.flatten(),
        });
    }
    let what = format!(
        "{} {}, {} archive, {} of rows",
        wanted.dataset,
        wanted.scope,
        size(wanted.archive_bytes),
        size(wanted.member_bytes)
    );
    if let Some((id, decision)) = existing {
        let reason = if decision == "refused" {
            format!(
                "{} (import request {id}: {what}). Do not ask again; tell the operator",
                ruled.reason
            )
        } else {
            format!(
                "{}. Import request {id} is waiting: {what}. Do not retry now. Tell the operator; \
                 after they approve it, make the same call again",
                ruled.reason
            )
        };
        return Ok(Gate {
            allowed: false,
            reason,
            request: Some(id),
        });
    }
    db.execute(
        "INSERT INTO import_requests(attempt_id, definition_id, dataset, scope, source_sha256,
             member, normalizer, archive_bytes, member_bytes)
         VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9)",
        params![
            attempt,
            wanted.definition,
            wanted.dataset,
            wanted.scope,
            wanted.source_sha256,
            wanted.member,
            wanted.normalizer,
            i64::try_from(wanted.archive_bytes)?,
            i64::try_from(wanted.member_bytes)?
        ],
    )?;
    let id = db.last_insert_rowid();
    Ok(Gate {
        allowed: false,
        reason: format!(
            "{}. Import request {id} is recorded: {what}. Do not retry now. Tell the operator; \
             after they approve it, make the same call again",
            ruled.reason
        ),
        request: Some(id),
    })
}

/// The newest import requests with their state: `pending`, `approved`,
/// `refused`, or `published`.
pub(crate) fn list(db: &Connection) -> Result<Value> {
    let present: bool = db
        .prepare("SELECT 1 FROM sqlite_master WHERE name='import_requests'")?
        .exists([])?;
    if !present {
        return Ok(json!({"imports": []}));
    }
    let mut statement = db.prepare(
        "SELECT r.id, r.dataset, r.scope, r.definition_id, r.source_sha256, r.archive_bytes,
             r.member_bytes, r.requested_at, a.run_id,
             CASE
                 WHEN EXISTS (SELECT 1 FROM dataset_revisions v WHERE v.definition_id=r.definition_id
                     AND v.source_sha256=r.source_sha256 AND v.member=r.member
                     AND v.normalizer=r.normalizer AND v.limit_key=0) THEN 'published'
                 ELSE coalesce((SELECT CASE approved WHEN 1 THEN 'approved' ELSE 'refused' END
                     FROM import_decisions d WHERE d.request_id=r.id ORDER BY d.id DESC LIMIT 1),
                     'pending')
             END
         FROM import_requests r JOIN attempts a ON a.id=r.attempt_id
         ORDER BY r.id DESC LIMIT 50",
    )?;
    let imports = statement
        .query_map([], |row| {
            Ok(json!({
                "request_id": row.get::<_, i64>(0)?,
                "dataset": row.get::<_, String>(1)?,
                "scope": row.get::<_, String>(2)?,
                "definition_id": row.get::<_, i64>(3)?,
                "source_sha256": row.get::<_, String>(4)?,
                "archive_bytes": row.get::<_, i64>(5)?,
                "member_bytes": row.get::<_, i64>(6)?,
                "requested_at": row.get::<_, String>(7)?,
                "run_id": row.get::<_, i64>(8)?,
                "state": row.get::<_, String>(9)?,
            }))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(json!({"imports": imports}))
}

/// Reads import requests without taking the writer lock.
pub fn imports(state: &Path) -> Result<Value> {
    if !crate::local::database_path(state)?.try_exists()? {
        return Ok(json!({"imports": []}));
    }
    list(&crate::components::read_only(state)?)
}

/// The operator's decision on a request. A later decision replaces an earlier
/// one, and both are kept.
pub fn decide_import(state: &Path, request: i64, approve: bool) -> Result<Value> {
    let prepared = crate::local::prepare_state(state)?;
    decide(&prepared.db, request, approve)
}

fn decide(db: &Connection, request: i64, approve: bool) -> Result<Value> {
    ensure!(request > 0, "the request ID must be positive");
    let listed = db
        .prepare("SELECT 1 FROM import_requests WHERE id=?1")?
        .exists([request])?;
    ensure_argument!(listed, "no import request {request}");
    db.execute(
        "INSERT INTO import_decisions(request_id, approved, decided_by) VALUES(?1, ?2, 'human')",
        params![request, approve],
    )?;
    list(db)?["imports"]
        .as_array()
        .and_then(|all| {
            all.iter()
                .find(|item| item["request_id"] == request)
                .cloned()
        })
        .context("the request is older than the newest 50; its decision was recorded")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Actor, Coordinator, DEFAULT_LIMITS, HostConfig, Run};
    use sha2::{Digest, Sha256};
    use std::io::Write;

    /// A coordinator holding a retained three-row Committee Master archive and
    /// a validated definition of it. Returns the publication arguments.
    fn retained(state: &Path) -> Result<(Coordinator, Value)> {
        let coordinator = Coordinator::open(
            state,
            1 << 20,
            HostConfig {
                execution_slots: 1,
                compiled_cache_bytes: 1 << 20,
                max_input_bytes: 1 << 20,
                limits: DEFAULT_LIMITS,
            },
        )?;
        let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
        zip.start_file("cm.txt", zip::write::SimpleFileOptions::default())?;
        zip.write_all(b"C01|Alpha\nC02|Beta\nC03|Gamma\n")?;
        let bytes = zip.finish()?.into_inner();
        let sha256 = format!("{:x}", Sha256::digest(&bytes));
        std::fs::create_dir_all(state.join("archives"))?;
        std::fs::write(state.join("archives").join(format!("{sha256}.zip")), &bytes)?;
        let setup = coordinator.begin(Actor::Human, "setup", false)?;
        let definition = {
            let mut db = coordinator.lock()?;
            db.execute(
                "INSERT INTO fec_sources(dataset, cycle, sha256, url, bytes, member)
                 VALUES('committee_master', 1980, ?1, 'test', ?2, 'cm.txt')",
                params![sha256, bytes.len()],
            )?;
            db.execute(
                "INSERT INTO attempts(run_id, capability, version, arguments, effect)
                 VALUES(?1, 't', '0', '{}', 'record_evidence')",
                [setup.id],
            )?;
            let attempt = db.last_insert_rowid();
            let definition = serde_json::from_value(json!({
                "name": "fec_committee_master",
                "fields": [
                    {"name": "ID", "type": "text", "max_length": 3, "required": true},
                    {"name": "NAME", "type": "text", "max_length": 10, "required": false}
                ],
                "key": "ID"
            }))?;
            let tx = db.transaction()?;
            let (id, _, _) = crate::datasets::record_check(
                &tx,
                &definition,
                attempt,
                "human",
                &json!({}),
                &json!({}),
                true,
            )?;
            tx.commit()?;
            id
        };
        Ok((
            coordinator,
            json!({"definition": definition, "cycle": 1980, "sha256": sha256, "full": true}),
        ))
    }

    fn publish(c: &Coordinator, run: &Run, arguments: &Value) -> Result<Value> {
        c.call(run, sact::Capability::PublishTable, arguments.clone())
    }

    fn states(c: &Coordinator) -> Result<Vec<String>> {
        let listed = list(&*c.lock()?)?;
        Ok(listed["imports"]
            .as_array()
            .unwrap()
            .iter()
            .map(|item| item["state"].as_str().unwrap().to_owned())
            .collect())
    }

    #[test]
    fn a_whole_import_waits_for_the_operator_and_then_publishes() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let (c, arguments) = retained(dir.path())?;
        let run = c.begin(Actor::Wallace, "import", false)?;
        let denied = format!("{:#}", publish(&c, &run, &arguments).unwrap_err());
        assert!(denied.contains("Import request 1 is recorded"), "{denied}");
        assert!(denied.contains("committee_master 1980"), "{denied}");
        // Asking again adds no second request.
        let again = format!("{:#}", publish(&c, &run, &arguments).unwrap_err());
        assert!(again.contains("Import request 1 is waiting"), "{again}");
        assert_eq!(states(&c)?, ["pending"]);

        decide(&*c.lock()?, 1, false)?;
        let refused = format!("{:#}", publish(&c, &run, &arguments).unwrap_err());
        assert!(refused.contains("refused"), "{refused}");
        // The operator may change their mind; both decisions are kept.
        decide(&*c.lock()?, 1, true)?;
        let published = publish(&c, &run, &arguments)?;
        assert_eq!(published["result"]["rows"], 3, "{published}");
        assert_eq!(states(&c)?, ["published"]);
        let reason: String = c.lock()?.query_row(
            "SELECT decision FROM attempts ORDER BY id DESC LIMIT 1",
            [],
            |row| row.get(0),
        )?;
        assert!(reason.contains("import request 1"), "{reason}");
        assert!(decide(&*c.lock()?, 9, true).is_err());
        Ok(())
    }

    #[test]
    fn an_unattended_run_stays_within_its_budget() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let (c, arguments) = retained(dir.path())?;
        let over = c.begin(Actor::Wallace, "small budget", false)?;
        c.mark_unattended(&over, 5)?;
        let denied = format!("{:#}", publish(&c, &over, &arguments).unwrap_err());
        assert!(denied.contains("over the unattended budget"), "{denied}");
        let attended = c.begin(Actor::Wallace, "attended", false)?;
        assert!(publish(&c, &attended, &arguments).is_err());
        let within = c.begin(Actor::Wallace, "large budget", false)?;
        c.mark_unattended(&within, 1 << 20)?;
        publish(&c, &within, &arguments)?;
        Ok(())
    }
}
