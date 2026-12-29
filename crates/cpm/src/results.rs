//! Saved query results and saved queries.
//!
//! A **saved result** is the whole output of one `dataset_query` called with
//! `save`. Its rows are a Parquet artifact under
//! `<state>/artifacts/blake3/<hex>`. Its `query_results` row records the
//! digest, the statement and dialect, the source it read (a revision or an
//! earlier result), and the source's coverage. A result is a query source
//! like a revision: `dataset_query {result}` reads it as the relation
//! `dataset`, and [`page`] returns rows in saved order without SQL.
//!
//! A **saved query** names the statement of a completed `dataset_query`
//! attempt. Saving a name again adds a version; nothing is replaced.
//!
//! Both tables are append-only (see `schema.sql`). Deleting or expiring
//! results is not implemented; that retention policy is the human lead's
//! decision.

use crate::diagnostics::ensure_argument;
use std::path::{Path, PathBuf};
use std::time::Duration;

use anyhow::{Context, Result, bail, ensure};
use cruntime::analytical::query::{self, Limits};
use rusqlite::{Connection, OptionalExtension, params};
use sact::{
    DEFAULT_QUERY_TIMEOUT_SECONDS, DEFAULT_RESULT_PAGE, MAX_RESULT_PAGE, QUERY_RELATION,
    QuerySaveArgs, ResultPageArgs,
};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use crate::components::{artifact_path, read_only};

const MAX_NAME_CHARS: usize = 100;

/// A saved result's facts from CPM's records.
pub(crate) struct SavedResult {
    pub id: i64,
    pub path: PathBuf,
    pub coverage_note: String,
    /// What a receipt pins about the result it read.
    pub receipt: Value,
}

/// Adds `query_results.source_link` to a state created before decision
/// 0019. Run by the writer at startup, after `schema.sql`.
pub(crate) fn migrate(db: &Connection) -> Result<()> {
    if !has_source_link(db)? {
        db.execute_batch(
            "ALTER TABLE query_results ADD COLUMN source_link INTEGER REFERENCES table_links(id)",
        )?;
    }
    // Inside prepare_state's transaction. Only the table itself references
    // query_results. SQLite retargets that self-reference on rename.
    if !has_snapshots(db)? {
        db.execute_batch(
            "ALTER TABLE query_results RENAME TO old_results;
            DROP TRIGGER query_results_immutable;
            DROP TRIGGER query_results_kept;",
        )?;
        db.execute_batch(include_str!("schema.sql"))?;
        db.execute_batch("INSERT INTO query_results(id,attempt_id,digest,rows,bytes,columns,dialect,sql,
                 sql_sha256,source_revision,source_result,source_link,coverage_note,label,created_at)
             SELECT id,attempt_id,digest,rows,bytes,columns,dialect,sql,
                 sql_sha256,source_revision,source_result,source_link,coverage_note,label,created_at
             FROM old_results;
             DROP TABLE old_results;")?;
        ensure!(
            !db.prepare("PRAGMA foreign_key_check")?.exists([])?,
            "foreign key failure rebuilding query_results"
        );
    }
    Ok(())
}

fn has_snapshots(db: &Connection) -> Result<bool> {
    Ok(db
        .prepare("SELECT 1 FROM pragma_table_info('query_results') WHERE name='source_thread'")?
        .exists([])?)
}

fn snapshot_fields(db: &Connection) -> Result<&'static str> {
    Ok(if has_snapshots(db)? {
        ", 'source_thread',source_thread,'snapshot_at',snapshot_at"
    } else {
        ""
    })
}

/// Whether `query_results` records links. A read-only observer may open a
/// state that no writer has migrated yet.
fn has_source_link(db: &Connection) -> Result<bool> {
    Ok(db.query_row(
        "SELECT count(*) > 0 FROM pragma_table_info('query_results') WHERE name = 'source_link'",
        [],
        |row| row.get(0),
    )?)
}

/// The `source_link` column, or NULL in a state not yet migrated.
fn source_link(db: &Connection) -> Result<&'static str> {
    Ok(if has_source_link(db)? {
        "source_link"
    } else {
        "NULL"
    })
}

/// The revision a saved result's rows were ultimately read from, following
/// `source_result` back through results saved from results.
pub(crate) fn root_revision(db: &Connection, result: i64) -> Result<Option<i64>> {
    db.query_row(
        "WITH RECURSIVE chain(revision, parent) AS (
             SELECT source_revision, source_result FROM query_results WHERE id = ?1
             UNION ALL
             SELECT q.source_revision, q.source_result FROM query_results q
             JOIN chain c ON q.id = c.parent)
         SELECT revision FROM chain WHERE parent IS NULL",
        [result],
        |row| row.get(0),
    )
    .optional()?
    .with_context(|| format!("no saved result {result}; dataset_catalog lists saved results"))
}

impl SavedResult {
    pub(crate) fn resolve(state: &Path, db: &Connection, id: i64) -> Result<Self> {
        let text: String = db
            .query_row(
                &format!(
                    "SELECT json_object('result_id', id, 'digest', digest, 'rows', rows, 'bytes', bytes,
                         'label', label, 'attempt_id', attempt_id, 'coverage_note', coverage_note,
                         'query', json_object('dialect', dialect, 'sql_sha256', sql_sha256),
                         'source', json_object('revision', source_revision, 'result', source_result,
                             'link', {}{}))
                     FROM query_results WHERE id=?1",
                    source_link(db)?, snapshot_fields(db)?
                ),
                [id],
                |row| row.get(0),
            )
            .optional()?
            .with_context(|| {
                format!("no saved result {id}; dataset_catalog lists saved results")
            })?;
        let mut receipt: Value = serde_json::from_str(&text)?;
        let coverage = receipt["coverage_note"].take();
        receipt
            .as_object_mut()
            .context("a result receipt is an object")?
            .remove("coverage_note");
        let digest = receipt["digest"]
            .as_str()
            .context("a saved result has a digest")?;
        let parsed = cruntime::vact::parse_label(digest)?;
        Ok(Self {
            id,
            path: artifact_path(state, &parsed),
            coverage_note: format!(
                "saved result {id}: {}",
                coverage.as_str().unwrap_or_default()
            ),
            receipt,
        })
    }
}

/// What a saved result's rows cover, recorded when it is saved.
pub(crate) fn coverage_of(rows: u64, source_note: &str) -> String {
    format!(
        "all {} rows of a query over {source_note}",
        crate::datasets::thousands(rows)
    )
}

/// `result_page` through a read-only connection, for the observer.
pub fn result_page(state: &Path, args: &ResultPageArgs) -> Result<Value> {
    page(state, &read_only(state)?, args)
}

/// `dataset_catalog` through a read-only connection, for the observer. The
/// observer is an operator surface, so its lists are not scoped to a thread.
pub fn dataset_catalog(state: &Path, args: &sact::DatasetCatalogArgs) -> Result<Value> {
    catalog(state, &read_only(state)?, args, None)
}

/// Dispatches the catalog's list and detail views.
///
/// `scope` is the calling run's thread from
/// [`crate::threads::discovery_scope`]. Revisions and links are the state's
/// shared data and are always listed. Saved results and saved queries are
/// listed only when made in the scope's thread, and the filter runs before
/// ordering and paging, so `offset` pages through that thread's work alone.
/// The detail views take an explicit ID and are not scoped: decision 0018
/// §4 lets a thread use another thread's result when its ID is given.
pub(crate) fn catalog(
    state: &Path,
    db: &Connection,
    args: &sact::DatasetCatalogArgs,
    scope: Option<i64>,
) -> Result<Value> {
    match (args.revision, args.result, args.link) {
        (Some(revision), None, None) => crate::datasets::revision_detail(db, revision),
        (None, Some(result), None) => detail(state, db, result),
        (None, None, Some(link)) => crate::datasets::link_detail(db, link),
        (None, None, None) => {
            let offset = args.offset.unwrap_or(0);
            let mut listed = crate::datasets::catalog(db, offset)?;
            // Column names travel with each source, so a caller can write a
            // statement without a detail call. Types are in the detail view.
            if let Some(revisions) = listed["revisions"].as_array_mut() {
                for revision in revisions {
                    let id = revision["revision_id"].as_i64().unwrap_or_default();
                    let detail = crate::datasets::revision_detail(db, id)?;
                    revision["columns"] = json!(
                        detail["columns"]
                            .as_array()
                            .into_iter()
                            .flatten()
                            .map(|column| column["name"].clone())
                            .collect::<Vec<_>>()
                    );
                }
            }
            listed["results"] = list(db, offset, scope)?;
            listed["saved_queries"] = saved_queries(db, offset, scope)?;
            listed["dialects"] = json!(query::installed().descriptors());
            if let Some(thread) = scope {
                listed["scope"] = json!({
                    "thread_id": thread,
                    "note": "results and saved queries are those made in this thread; revisions and links are shared by every thread",
                });
            }
            Ok(listed)
        }
        _ => Err(crate::diagnostics::InvalidArguments(
            "give at most one of revision, result, and link".into(),
        )
        .into()),
    }
}

fn list(db: &Connection, offset: u32, scope: Option<i64>) -> Result<Value> {
    let text: String = db.query_row(
        &format!(
            "SELECT json_group_array(json_object('result_id', id, 'label', label, 'rows', rows,
                 'bytes', bytes, 'dialect', dialect, 'source_revision', source_revision,
                 'source_result', source_result, 'source_link', {}{},
                 'coverage_note', coverage_note,
                 'columns', (SELECT json_group_array(json_extract(c.value, '$.name'))
                             FROM json_each(columns) c),
                 'created_at', created_at))
             FROM (SELECT * FROM query_results WHERE {} ORDER BY id DESC LIMIT 20 OFFSET ?1)",
            source_link(db)?,
            snapshot_fields(db)?,
            crate::threads::made_in("attempt_id", scope)
        ),
        [offset],
        |row| row.get(0),
    )?;
    Ok(serde_json::from_str(&text)?)
}

fn saved_queries(db: &Connection, offset: u32, scope: Option<i64>) -> Result<Value> {
    // The latest version of each name within the scope, newest first.
    let text: String = db.query_row(
        &format!(
            "SELECT json_group_array(json_object('saved_query_id', id, 'name', name,
                 'version', version, 'dialect', dialect, 'description', description, 'sql', sql))
             FROM (SELECT * FROM saved_queries s
                   WHERE {} AND version = (SELECT max(version) FROM saved_queries
                                          WHERE name = s.name AND {})
                   ORDER BY id DESC LIMIT 20 OFFSET ?1)",
            crate::threads::made_in("s.saved_by_attempt", scope),
            crate::threads::made_in("saved_by_attempt", scope)
        ),
        [offset],
        |row| row.get(0),
    )?;
    Ok(serde_json::from_str(&text)?)
}

/// One saved result: its columns, lineage, coverage, and how to query it.
fn detail(state: &Path, db: &Connection, id: i64) -> Result<Value> {
    let result = SavedResult::resolve(state, db, id)?;
    let (columns, sql): (String, String) = db.query_row(
        "SELECT columns, sql FROM query_results WHERE id=?1",
        [id],
        |row| Ok((row.get(0)?, row.get(1)?)),
    )?;
    let mut receipt = result.receipt;
    receipt["query"]["sql"] = json!(sql);
    let root = root_revision(db, id)?;
    let links = match root {
        Some(id) => json!(crate::datasets::links_from(db, id)?),
        None => json!([]),
    };
    let mut detail = json!({
        "coverage_note": result.coverage_note,
        "query": {
            "tool": "dataset_query",
            "relation": QUERY_RELATION,
            "dialects": query::installed().reading("parquet"),
        },
        "columns": serde_json::from_str::<Value>(&columns)?,
        "read_from_revision": root,
        "links": links,
        "saved_result": receipt,
    });
    if let Some(root) = root
        && detail["links"].as_array().is_some_and(Vec::is_empty)
    {
        detail["links_note"] = json!(crate::datasets::missing_link(db, root)?);
    }
    Ok(detail)
}

/// A page of a saved result in saved order.
pub(crate) fn page(state: &Path, db: &Connection, args: &ResultPageArgs) -> Result<Value> {
    let limit = args.limit.unwrap_or(DEFAULT_RESULT_PAGE);
    ensure_argument!(
        (1..=MAX_RESULT_PAGE).contains(&limit),
        "limit must be between 1 and {MAX_RESULT_PAGE}"
    );
    let offset = args.offset.unwrap_or(0);
    let result = SavedResult::resolve(state, db, args.result)?;
    let limits = Limits::new(
        Duration::from_secs(DEFAULT_QUERY_TIMEOUT_SECONDS.into()),
        limit as usize,
    );
    let output = query::page(&result.path, offset, &limits).map_err(|failure| {
        anyhow::anyhow!("read saved result {}: {}", result.id, failure.message)
    })?;
    let total = result.receipt["rows"].as_u64().unwrap_or(0);
    let next = offset + output.rows.len() as u64;
    Ok(json!({
        "result_id": result.id,
        "digest": result.receipt["digest"],
        "coverage_note": result.coverage_note,
        "rows_total": total,
        "offset": offset,
        "columns": output.columns,
        "rows": output.rows,
        "truncated": output.truncated,
        "next_offset": (next < total).then_some(next),
    }))
}

/// Records the statement of a completed `dataset_query` attempt under a name.
/// A scoped caller saves only statements run in its own thread: attempts are
/// part of runs, which `run_inspect` already keeps within the thread.
pub(crate) fn save_query(
    db: &Connection,
    args: &QuerySaveArgs,
    saved_by: i64,
    scope: Option<i64>,
) -> Result<Value> {
    let name = args.name.trim();
    ensure_argument!(
        !name.is_empty() && name.chars().count() <= MAX_NAME_CHARS,
        "name must be 1 to {MAX_NAME_CHARS} characters"
    );
    let (capability, status, output): (String, String, Option<String>) = db
        .query_row(
            &format!(
                "SELECT capability, status, output FROM attempts WHERE id=?1 AND {}",
                crate::threads::made_in("id", scope)
            ),
            [args.attempt],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .optional()?
        .with_context(|| match scope {
            Some(_) => format!("no attempt {} in this thread", args.attempt),
            None => format!("no attempt {}", args.attempt),
        })?;
    ensure_argument!(
        capability == sact::Capability::DatasetQuery.name() && status == "completed",
        "attempt {} is a {status} {capability} attempt; save the statement of a completed dataset_query",
        args.attempt
    );
    let output: Value = serde_json::from_str(output.as_deref().unwrap_or("null"))?;
    let pinned = &output["result"]["query"];
    let (Some(sql), Some(dialect)) = (pinned["sql"].as_str(), pinned["dialect"].as_str()) else {
        bail!("attempt {} recorded no statement", args.attempt);
    };
    // Versions are numbered per name across the state (UNIQUE(name, version)).
    let version: i64 = db.query_row(
        "SELECT coalesce(max(version), 0) + 1 FROM saved_queries WHERE name=?1",
        [name],
        |row| row.get(0),
    )?;
    let sql_sha256 = format!("{:x}", Sha256::digest(sql.as_bytes()));
    db.execute(
        "INSERT INTO saved_queries(name, version, dialect, sql, sql_sha256, description, from_attempt, saved_by_attempt)
         VALUES(?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
        params![name, version, dialect, sql, sql_sha256, args.description, args.attempt, saved_by],
    )?;
    Ok(json!({
        "saved_query_id": db.last_insert_rowid(),
        "name": name,
        "version": version,
        "dialect": dialect,
        "sql": sql,
        "sql_sha256": sql_sha256,
        "from_attempt": args.attempt,
    }))
}

/// A saved query's latest version, within the caller's thread when scoped.
pub(crate) struct SavedQuery {
    pub id: i64,
    pub name: String,
    pub version: i64,
    pub dialect: String,
    pub sql: String,
}

impl SavedQuery {
    /// A scoped caller resolves a name to the latest version saved in its
    /// own thread, so another thread saving the same name never changes the
    /// statement this thread runs.
    pub(crate) fn latest(db: &Connection, name: &str, scope: Option<i64>) -> Result<Self> {
        db.query_row(
            &format!(
                "SELECT id, name, version, dialect, sql FROM saved_queries WHERE name=?1 AND {}
                 ORDER BY version DESC LIMIT 1",
                crate::threads::made_in("saved_by_attempt", scope)
            ),
            [name.trim()],
            |row| {
                Ok(Self {
                    id: row.get(0)?,
                    name: row.get(1)?,
                    version: row.get(2)?,
                    dialect: row.get(3)?,
                    sql: row.get(4)?,
                })
            },
        )
        .optional()?
        .with_context(|| {
            let place = if scope.is_some() {
                " in this thread"
            } else {
                ""
            };
            format!("no saved query named {name}{place}; dataset_catalog lists saved queries")
        })
    }
}

#[test]
fn migration_preserves_result_chain_and_triggers() -> Result<()> {
    let mut db = Connection::open_in_memory()?;
    db.execute_batch("PRAGMA foreign_keys=ON;")?;
    let tx = db.transaction()?;
    let schema = include_str!("schema.sql");
    let start = schema.find("    source_thread INTEGER").unwrap();
    let end = start + schema[start..].find(") STRICT;").unwrap();
    tx.execute_batch(&format!(
        "{}CHECK ((source_revision IS NULL) <> (source_result IS NULL)){}",
        &schema[..start],
        &schema[end..]
    ))?;
    tx.execute_batch("INSERT INTO runs(actor,objective,full_granted) VALUES('human','test',0);
        INSERT INTO attempts(run_id,capability,version,arguments,effect) VALUES(1,'dataset_query','1','{}','read'),(1,'dataset_query','1','{}','read');
        INSERT INTO policies VALUES('p','policy');
        INSERT INTO table_definitions(name,digest,definition) VALUES('test','d','{}');
        INSERT INTO dataset_revisions(id,definition_id,table_name,scope,source_sha256,source_url,member,normalizer,limit_key,coverage,policy_sha256,decision,attempt_id)
        VALUES(7,1,'test','all','s','url','m','n',0,'all','p','ok',1);
        INSERT INTO artifacts(digest,bytes,origin) VALUES('d',0,'test');
        INSERT INTO query_results(id,attempt_id,digest,rows,bytes,columns,dialect,sql,sql_sha256,source_revision,source_result,coverage_note)
        VALUES(4,1,'d',0,0,'[]','sql','q','s',7,NULL,'all'),(9,2,'d',0,0,'[]','sql','q','s',NULL,4,'all');")?;
    migrate(&tx)?;
    migrate(&tx)?;
    assert_eq!(root_revision(&tx, 9)?, Some(7));
    assert!(
        tx.execute("UPDATE query_results SET label='changed'", [])
            .is_err()
    );
    assert!(
        tx.execute("DELETE FROM query_results WHERE id=9", [])
            .is_err()
    );
    tx.commit()?;
    Ok(())
}
