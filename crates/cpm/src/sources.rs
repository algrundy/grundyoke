//! Local signed component sources (0022). Only the operator CLI dispatches
//! these actions. A batch has one human run and independent release attempts.
use crate::{
    Actor, Coordinator, Run,
    components::{read_only, release_summary},
    local::{database_path, finish_attempt},
};
use anyhow::{Context, Result, ensure};
use cruntime::vact::{self, Keyring};
use rusqlite::{Connection, OptionalExtension, params};
use serde_json::{Value, json};
use std::{collections::BTreeMap, fs, path::Path};

pub enum SourceAction<'a> {
    Add {
        dir: &'a Path,
        keyring: &'a Path,
        auto: bool,
    },
    Sync,
    Trust(bool),
    Approve(Option<&'a str>),
}

pub(crate) struct Origin<'a> {
    pub name: &'a str,
    pub attempt: i64,
    pub index: &'a str,
    pub auto_run: Option<i64>,
}

pub(crate) fn installed(db: &Connection) -> Result<bool> {
    Ok(db
        .prepare("SELECT 1 FROM pragma_table_info('component_releases') WHERE name='source'")?
        .exists([])?)
}

/// The old NOT NULL approval fields cannot represent a staged release.
/// Rebuild the parent under the writer lock, preserving all referenced IDs.
/// No other migrations run with FK enforcement disabled.
pub(crate) fn migrate(db: &mut Connection) -> Result<()> {
    if installed(db)?
        || !db
            .prepare("SELECT 1 FROM pragma_table_info('component_releases')")?
            .exists([])?
    {
        return Ok(());
    }
    db.pragma_update(None, "foreign_keys", false)?;
    let tx = db.transaction()?;
    tx.execute_batch(
        "CREATE TEMP TABLE previous_releases AS SELECT * FROM component_releases;
        DROP TABLE component_releases;",
    )?;
    tx.execute_batch(include_str!("schema.sql"))?;
    tx.execute_batch("INSERT INTO component_releases(id,component_id,version,tool,abi,effect,
        descriptor_digest,artifact_digest,wit_digest,signing_key_id,signing_public_key,release,
        status,approved_by,approved_at,registered_at)
        SELECT id,component_id,version,tool,abi,effect,descriptor_digest,artifact_digest,wit_digest,
        signing_key_id,signing_public_key,release,status,approved_by,approved_at,approved_at FROM previous_releases;
        DROP TABLE previous_releases;")?;
    ensure!(
        !tx.prepare("PRAGMA foreign_key_check")?.exists([])?,
        "release migration would break references"
    );
    tx.commit()?;
    db.pragma_update(None, "foreign_keys", true)?;
    Ok(())
}

pub fn sources(state: &Path) -> Result<Value> {
    if !database_path(state)?.try_exists()? {
        return Ok(json!({"sources":[]}));
    }
    let mut db = read_only(state)?;
    let tx = db.transaction()?;
    if !installed(&tx)? {
        return Ok(json!({"sources":[]}));
    }
    let mut stmt = tx.prepare(
        "SELECT json_object('name',s.name,'kind',s.kind,'location',s.location,
        'keyring_sha256',s.keyring_sha256,'auto_approve',json(iif(s.auto_approve,'true','false')),
        'trust_run',s.trust_run,'added_run',s.added_run,'added_at',s.added_at,'added_by',s.added_by,
        'last_sync',s.last_sync,'last_status',r.status,'last_finished',r.finished_at)
        FROM capability_sources s LEFT JOIN runs r ON r.id=s.last_sync ORDER BY s.name",
    )?;
    let mut list = vec![];
    for item in stmt.query_map([], |r| r.get::<_, String>(0))? {
        let mut source: Value = serde_json::from_str(&item?)?;
        let name = source["name"].as_str().context("source name")?.to_owned();
        for status in ["staged", "approved"] {
            let mut releases = vec![];
            let mut ids = tx.prepare(
                "SELECT id FROM component_releases WHERE source=? AND status=? ORDER BY id",
            )?;
            for id in ids.query_map(params![name, status], |r| r.get(0))? {
                releases.push(release_summary(&tx, id?)?);
            }
            source[status] = json!(releases);
        }
        list.push(source);
    }
    Ok(json!({"sources":list}))
}

fn staged(db: &Connection, name: &str) -> Result<Vec<String>> {
    let mut stmt=db.prepare("SELECT component_id||'@'||version FROM component_releases WHERE source=? AND status='staged' ORDER BY id")?;
    Ok(stmt
        .query_map([name], |r| r.get(0))?
        .collect::<rusqlite::Result<_>>()?)
}

impl Coordinator {
    pub fn source(&self, name: &str, action: SourceAction<'_>) -> Result<Value> {
        let command = match action {
            SourceAction::Add { .. } => "add",
            SourceAction::Trust(_) => "trust",
            SourceAction::Sync => "sync",
            SourceAction::Approve(_) => "approve",
        };
        let run = self.begin(Actor::Human, &format!("source {command} {name}"), false)?;
        let mut report = json!({"run_id":run.id,"source":name,"command":command,"attempts":[],"failed_attempts":[]});
        let outcome = self.apply_source(&run, name, action, &mut report);
        if let Err(error) = outcome {
            report["error"] = json!(format!("{error:#}"));
        }
        let ok = report["error"].is_null() && report["failed_attempts"] == json!([]);
        report["status"] = json!(if ok { "completed" } else { "failed" });
        self.finish(&run, ok, &report.to_string())?;
        Ok(report)
    }

    fn apply_source(
        &self,
        run: &Run,
        name: &str,
        action: SourceAction<'_>,
        report: &mut Value,
    ) -> Result<()> {
        vact::validate_token("source name", name)?;
        ensure!(!name.starts_with('-'), "invalid source name");
        if let SourceAction::Add { dir, keyring, auto } = action {
            ensure!(dir.is_absolute(), "source directory must be absolute");
            let location = dir.to_str().context("directory must be UTF-8")?;
            let snapshot = fs::read_to_string(keyring).context("read source keyring")?;
            Keyring::source(&snapshot)?;
            let hash = crate::memory::digest(&snapshot);
            self.lock()?.execute("INSERT INTO capability_sources(name,location,keyring,keyring_sha256,auto_approve,trust_run,added_run)
               VALUES(?1,?2,?3,?4,?5,?6,?6)",params![name,location,snapshot,hash,auto,run.id])?;
            report["auto_approve"] = json!(auto);
            report["keyring_sha256"] = json!(hash);
            report["location"] = json!(location);
            return Ok(());
        }
        let (dir,keys,auto,grant):(String,String,bool,i64)=self.lock()?.query_row(
            "SELECT location,keyring,auto_approve,trust_run FROM capability_sources WHERE name=?",[name],
            |r|Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?))).optional()?.with_context(||format!("unknown source {name}"))?;
        match action {
            SourceAction::Add { .. } => unreachable!(),
            SourceAction::Trust(on) => {
                self.lock()?.execute(
                    "UPDATE capability_sources SET auto_approve=?,trust_run=? WHERE name=?",
                    params![on, run.id, name],
                )?;
                report["auto_approve"] = json!(on);
                report["previous_trust_run"] = json!(grant);
            }
            SourceAction::Sync => {
                self.lock()?.execute(
                    "UPDATE capability_sources SET last_sync=? WHERE name=?",
                    params![run.id, name],
                )?;
                report["staged"] = json!(staged(&*self.lock()?, name)?);
                let keys = Keyring::source(&keys)?;
                let root = Path::new(&dir);
                let (digest, index) = vact::verify_index(root, &keys)?;
                report["index_digest"] = json!(digest);
                validate_tools(&index)?;
                for entry in index.releases {
                    let identity = format!("{}@{}", entry.component_id, entry.version);
                    self.source_attempt(run, report, &identity, |attempt| {
                        let doc = vact::listed_release(root, &entry)?;
                        let origin = Origin {
                            name,
                            index: &digest,
                            attempt,
                            auto_run: auto.then_some(grant),
                        };
                        let mut result = self.record_release(&doc, root, &keys, Some(origin))?;
                        result["outcome"] = if result["already_registered"] == true {
                            json!("skipped")
                        } else {
                            result["release"]["status"].clone()
                        };
                        Ok(result)
                    })?;
                }
            }
            SourceAction::Approve(target) => {
                let targets = match target {
                    Some(id) => vec![id.to_owned()],
                    None => staged(&*self.lock()?, name)?,
                };
                for identity in targets {
                    self.source_attempt(run,report,&identity,|_|{
                        let (component,version)=identity.split_once('@').context("expected component@version")?;
                        let mut db=self.lock()?;
                        let tx=db.transaction()?;
                        let (id,status):(i64,String)=tx.query_row("SELECT id,status FROM component_releases WHERE source=? AND component_id=? AND version=?",
                            params![name,component,version],|r|Ok((r.get(0)?,r.get(1)?))).optional()?.context("release is not registered from this source")?;
                        ensure!(status=="staged","{identity} is {status}, expected staged");
                        tx.execute("UPDATE component_releases SET status='approved',approved_by=?,approved_at=strftime('%Y-%m-%dT%H:%M:%fZ','now') WHERE id=?",params![format!("operator:run {}",run.id),id])?;
                        let summary=release_summary(&tx,id)?;
                        tx.commit()?;
                        Ok(json!({"outcome":"approved","release":summary}))
                    })?;
                }
            }
        }
        report["staged"] = json!(staged(&*self.lock()?, name)?);
        Ok(())
    }

    fn source_attempt(
        &self,
        run: &Run,
        report: &mut Value,
        identity: &str,
        operation: impl FnOnce(i64) -> Result<Value>,
    ) -> Result<()> {
        let args = json!({"source":report["source"],"release":identity,"index_digest":report["index_digest"]});
        let id = {
            let db = self.lock()?;
            db.execute("INSERT INTO attempts(run_id,capability,version,arguments,effect,decision) VALUES(?,?,'1',?,'manage_components','operator')",
                params![run.id,format!("source_{}",report["command"].as_str().unwrap()),args.to_string()])?;
            db.last_insert_rowid()
        };
        let (status, output) = match operation(id) {
            Ok(value) => ("completed", value),
            Err(error) => {
                report["failed_attempts"]
                    .as_array_mut()
                    .unwrap()
                    .push(json!(id));
                (
                    "failed",
                    json!({"outcome":"refused","error":format!("{error:#}")}),
                )
            }
        };
        finish_attempt(&*self.lock()?, id, status, &output)?;
        report["attempts"]
            .as_array_mut()
            .unwrap()
            .push(json!({"attempt_id":id,"release":identity,"result":output}));
        Ok(())
    }
}

fn validate_tools(index: &vact::SourceIndex) -> Result<()> {
    let mut tools = BTreeMap::new();
    for entry in &index.releases {
        let tool = sact::component_tool_name(&entry.component_id);
        if let Some(other) = tools.insert(tool.clone(), &entry.component_id) {
            ensure!(other == &entry.component_id, "duplicate tool name {tool}");
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn migration_keeps_component_calls_and_legacy_key_ownership() -> Result<()> {
        let mut db = Connection::open_in_memory()?;
        db.execute_batch("PRAGMA foreign_keys=ON;
            CREATE TABLE component_releases (
              id INTEGER PRIMARY KEY,component_id TEXT NOT NULL,version TEXT NOT NULL,tool TEXT NOT NULL,
              abi TEXT NOT NULL,effect TEXT NOT NULL,descriptor_digest TEXT NOT NULL REFERENCES artifacts(digest),
              artifact_digest TEXT NOT NULL REFERENCES artifacts(digest),wit_digest TEXT NOT NULL REFERENCES artifacts(digest),
              signing_key_id TEXT NOT NULL,signing_public_key TEXT NOT NULL,release TEXT NOT NULL,
              status TEXT NOT NULL,approved_by TEXT NOT NULL,approved_at TEXT NOT NULL, UNIQUE(component_id,version)) STRICT;")?;
        db.execute_batch(include_str!("schema.sql"))?;
        db.execute_batch("INSERT INTO artifacts(digest,bytes,origin) VALUES('artifact',10,'test');
            INSERT INTO component_releases VALUES(13,'csv','1','csv','old','derive_artifact',
            'artifact','artifact','artifact','dev','AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA=','{}','approved','operator','2026-12-01');
            INSERT INTO runs(actor,objective,full_granted,status) VALUES('human','csv',0,'completed');
            INSERT INTO attempts(run_id,capability,version,arguments,effect,status) VALUES(1,'csv','1','{}','derive_artifact','completed');
            INSERT INTO component_calls(attempt_id,release_id,input_digest,input_bytes,input_contract) VALUES(1,13,'artifact',10,'csv');
            INSERT INTO component_outputs VALUES(1,0,'test','artifact',10,1);")?;
        let old = release_summary(&db, 13)?;
        migrate(&mut db)?;
        migrate(&mut db)?;
        let new = release_summary(&db, 13)?;
        assert_eq!(old["owner"], new["owner"]);
        assert_eq!(new["owner"]["name"], "dev");
        assert!(new["source"].is_null() && new["registered_by_attempt"].is_null());
        assert_eq!(new["approved_at"], "2026-12-01");
        assert!(db.prepare("SELECT 1 FROM component_outputs JOIN component_calls USING(attempt_id)
                         JOIN component_releases ON release_id=id WHERE id=13 AND digest='artifact'")?.exists([])?);
        assert!(db.execute("DELETE FROM component_releases", []).is_err());
        Ok(())
    }

    #[test]
    fn colliding_tools_refuse_the_whole_listing() -> Result<()> {
        let entries = ["abc.xyz", "abc_xyz"]
            .into_iter()
            .map(|name| vact::IndexEntry {
                component_id: name.into(),
                version: "1".into(),
                release: format!("releases/{name}/1.json"),
                digest: vact::label(&vact::blake3(b"release")),
            })
            .collect();
        let listing = vact::SourceIndex {
            schema_version: 1,
            releases: entries,
        };
        listing.validate()?;
        assert!(validate_tools(&listing).is_err());
        Ok(())
    }
}
