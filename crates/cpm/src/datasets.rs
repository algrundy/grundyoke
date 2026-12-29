//! Table definitions, append-only dataset revisions, and links between
//! pinned revisions.
//!
//! ## Ownership
//!
//! CPM owns every record here. The module is source-independent: a caller
//! (today the FEC tools in `local.rs`) resolves the source, normalizer, and
//! record stream, and this module checks, records, and publishes.
//!
//! ## Publication
//!
//! 1. Resolve the facts `policies/local-datasets.star` needs from CPM's own
//!    records and evaluate it. A denial returns [`Denied`] and writes nothing.
//! 2. Return the existing receipt, or stage the SQLite revision and approve
//!    its DuckDB table name. The runtime validates and commits typed rows.
//! 3. Seal the revision and commit the SQLite receipt. Only committed
//!    receipts expose tables. A retry can replace an unreferenced table
//!    left by a stop between the two commits.
//!
//! ## Links
//!
//! A link names a field of a left revision and the key field of a right
//! revision of the same scope. Its record pins both revision IDs and the
//! digest of the joined source-line pairs. Because published revisions
//! never change, an explicit recheck can compare the recomputed digest.

use crate::diagnostics::ensure_check;
use std::path::Path;

use anyhow::{Context, Result, ensure};
use cruntime::analytical;
use rusqlite::{Connection, OptionalExtension, Transaction, params};
use sact::{Operation, TableDefinition};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

/// A publication refused by policy. CPM records the attempt as `denied`.
#[derive(Debug)]
pub(crate) struct Denied {
    pub reason: String,
    pub evidence: Value,
}

impl std::fmt::Display for Denied {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "denied by dataset policy: {}", self.reason)
    }
}

impl std::error::Error for Denied {}

pub(crate) fn digest(definition: &TableDefinition) -> Result<String> {
    Ok(format!(
        "{:x}",
        Sha256::digest(serde_json::to_string(definition)?)
    ))
}

/// Records a definition (once per digest) and one check of it.
pub(crate) fn record_check(
    tx: &Transaction<'_>,
    definition: &TableDefinition,
    attempt: i64,
    actor: &str,
    evidence: &Value,
    results: &Value,
    passed: bool,
) -> Result<(i64, String, i64)> {
    let digest = digest(definition)?;
    tx.execute(
        "INSERT OR IGNORE INTO table_definitions(name, digest, definition) VALUES(?1, ?2, ?3)",
        params![definition.name, digest, serde_json::to_string(definition)?],
    )?;
    let id: i64 = tx.query_row(
        "SELECT id FROM table_definitions WHERE digest=?1",
        [&digest],
        |row| row.get(0),
    )?;
    tx.execute(
        "INSERT INTO definition_checks(definition_id, attempt_id, proposed_by, evidence, results, passed)
         VALUES(?1, ?2, ?3, ?4, ?5, ?6)",
        params![id, attempt, actor, evidence.to_string(), results.to_string(), passed],
    )?;
    Ok((id, digest, tx.last_insert_rowid()))
}

pub(crate) struct Definition {
    pub id: i64,
    pub definition: TableDefinition,
    /// `validated` when a recorded check passed, otherwise `unvalidated`.
    pub status: &'static str,
}

pub(crate) fn definition(db: &Connection, id: i64) -> Result<Definition> {
    let (text, validated): (String, bool) = db
        .query_row(
            "SELECT definition,
                EXISTS(SELECT 1 FROM definition_checks c WHERE c.definition_id=d.id AND c.passed)
             FROM table_definitions d WHERE id=?1",
            [id],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()?
        .with_context(|| format!("no table definition {id}"))?;
    Ok(Definition {
        id,
        definition: serde_json::from_str(&text)?,
        status: if validated {
            "validated"
        } else {
            "unvalidated"
        },
    })
}

/// Everything a publication pins.
pub(crate) struct Publication<'a> {
    pub definition: &'a Definition,
    pub scope: String,
    pub source_sha256: &'a str,
    pub source_url: &'a str,
    pub member: &'a str,
    pub normalizer: &'a str,
    /// `None` publishes the complete member.
    pub limit: Option<u64>,
    pub operation: Operation,
    pub actor: &'a str,
    pub full_granted: bool,
    pub attempt: i64,
}

pub(crate) struct Authorized {
    policy_sha256: String,
    decision: String,
}

/// Evaluates the dataset policy for a publication. Writes nothing.
pub(crate) fn authorize(publication: &Publication<'_>) -> Result<Authorized> {
    let facts = crules::Publication {
        actor: publication.actor,
        operation: publication.operation.name(),
        definition_status: publication.definition.status,
        scope: &publication.scope,
        source_sha256: publication.source_sha256,
        normalizer: publication.normalizer,
        full_requested: publication.limit.is_none(),
        full_granted: publication.full_granted,
    };
    let decision = crules::decide_publication(&facts).context("evaluate dataset policy")?;
    let policy_sha256 = crules::dataset_policy_digest();
    if !decision.allowed {
        return Err(Denied {
            reason: decision.reason.clone(),
            evidence: json!({
                "policy_sha256": policy_sha256,
                "decision": decision.reason,
                "facts": {
                    "actor": facts.actor,
                    "operation": facts.operation,
                    "definition": publication.definition.id,
                    "definition_status": facts.definition_status,
                    "scope": facts.scope,
                    "source_sha256": facts.source_sha256,
                    "normalizer": facts.normalizer,
                    "full_requested": facts.full_requested,
                    "full_granted": facts.full_granted,
                },
            }),
        }
        .into());
    }
    Ok(Authorized {
        policy_sha256,
        decision: decision.reason,
    })
}

/// Publishes one revision. `records` must call its argument once per record,
/// in source-line order, with the record's one-based physical line.
pub(crate) fn publish(
    tx: &Transaction<'_>,
    state: &Path,
    publication: &Publication<'_>,
    authorized: Authorized,
    records: impl FnOnce(&mut dyn FnMut(u64, Vec<String>) -> Result<()>) -> Result<u64>,
) -> Result<Value> {
    let definition = &publication.definition.definition;
    let limit_key = publication.limit.unwrap_or(0) as i64;
    if let Some(id) = tx
        .query_row(
            "SELECT id FROM dataset_revisions WHERE definition_id=?1 AND source_sha256=?2
             AND member=?3 AND normalizer=?4 AND limit_key=?5",
            params![
                publication.definition.id,
                publication.source_sha256,
                publication.member,
                publication.normalizer,
                limit_key
            ],
            |row| row.get::<_, i64>(0),
        )
        .optional()?
    {
        let mut receipt = revision(tx, id)?;
        receipt["existing"] = json!(true);
        return Ok(receipt);
    }

    tx.execute(
        "INSERT INTO dataset_revisions(definition_id, table_name, scope, source_sha256, source_url,
            member, normalizer, limit_key, coverage, policy_sha256, decision, attempt_id)
         VALUES(?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)",
        params![
            publication.definition.id,
            definition.name,
            publication.scope,
            publication.source_sha256,
            publication.source_url,
            publication.member,
            publication.normalizer,
            limit_key,
            if publication.limit.is_some() {
                "prefix"
            } else {
                "complete"
            },
            authorized.policy_sha256,
            authorized.decision,
            publication.attempt,
        ],
    )?;
    let revision_id = tx.last_insert_rowid();
    let rows = store_rows(
        tx,
        state,
        revision_id,
        definition,
        publication.member,
        records,
    )?;
    let distinct = definition.key.as_ref().map(|_| rows);
    tx.execute(
        "UPDATE dataset_revisions SET status='published', rows=?1, distinct_keys=?2 WHERE id=?3",
        params![rows, distinct, revision_id],
    )?;
    let mut receipt = revision(tx, revision_id)?;
    receipt["existing"] = json!(false);
    Ok(receipt)
}

fn store_rows(
    tx: &Transaction<'_>,
    state: &Path,
    revision: i64,
    definition: &TableDefinition,
    member: &str,
    records: impl FnOnce(&mut dyn FnMut(u64, Vec<String>) -> Result<()>) -> Result<u64>,
) -> Result<u64> {
    let table = format!("{}_r{revision}", definition.name);
    // Writer lock and SQLite's unique mapping prevent replacing a published table.
    tx.execute(
        "INSERT INTO dataset_storage VALUES(?1, ?2)",
        params![revision, table],
    )?;
    analytical::write_snapshot(state, &table, definition, |append| {
        records(&mut |line, values| {
            definition
                .validate_row(&values)
                .map_err(|error| anyhow::anyhow!("{member} line {line}: {error}"))?;
            append(line, values)
        })
    })
    .with_context(|| format!("write {member} to DuckDB table {table}"))
}

/// Bring forward snapshots from the JSON prototype while retaining their receipts and bytes.
pub(crate) fn migrate_rows(db: &mut Connection, state: &Path) -> Result<()> {
    let pending = db
        .prepare(
            "SELECT r.id, r.definition_id, r.member, r.rows FROM dataset_revisions r
         WHERE r.status='published' AND NOT EXISTS
             (SELECT 1 FROM dataset_storage s WHERE s.revision_id=r.id)
         ORDER BY r.id",
        )?
        .query_map([], |row| {
            Ok((
                row.get::<_, i64>(0)?,
                row.get::<_, i64>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, u64>(3)?,
            ))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    for (revision, id, member, expected) in pending {
        let definition = definition(db, id)?;
        let tx = db.transaction()?;
        let rows = store_rows(
            &tx,
            state,
            revision,
            &definition.definition,
            &member,
            |append| {
                let mut statement = tx.prepare(
                "SELECT source_line, fields FROM dataset_rows WHERE revision_id=?1 ORDER BY source_line"
            )?;
                let mut query = statement.query([revision])?;
                let mut rows = 0;
                while let Some(row) = query.next()? {
                    let text: String = row.get(1)?;
                    append(row.get(0)?, serde_json::from_str(&text)?)?;
                    rows += 1;
                }
                ensure!(
                    rows == expected,
                    "revision {revision} expects {expected} legacy rows, found {rows}"
                );
                Ok(rows)
            },
        )?;
        ensure!(
            rows == expected,
            "revision {revision} migration row count changed"
        );
        tx.commit()?;
    }
    Ok(())
}

/// Bounded discovery of committed revisions and links from operational state.
pub(crate) fn catalog(db: &Connection, offset: u32) -> Result<Value> {
    let text: String = db.query_row(
        "SELECT json_object('offset',?1,'page_size',20,
             'revisions',json((SELECT json_group_array(json_object('revision_id',id,'table',table_name,
                 'cycle',scope,'coverage',coverage,'rows',rows)) FROM (
                     SELECT id,table_name,scope,coverage,rows FROM dataset_revisions WHERE status='published'
                     ORDER BY id DESC LIMIT 20 OFFSET ?1))),
             'links',json((SELECT json_group_array(json_object('link_id',id,
                 'left',json_object('revision',left_revision,'field',left_field,
                     'dataset',(SELECT table_name FROM dataset_revisions WHERE id=left_revision)),
                 'right',json_object('revision',right_revision,'field',right_field,
                     'dataset',(SELECT table_name FROM dataset_revisions WHERE id=right_revision)),
                 'cycle',(SELECT scope FROM dataset_revisions WHERE id=left_revision),
                 'matched',matched,'unmatched',unmatched,'empty',empty)) FROM (
                     SELECT id,left_revision,left_field,right_revision,right_field,matched,unmatched,empty
                     FROM table_links ORDER BY id DESC LIMIT 20 OFFSET ?1))))",
        [offset],
        |row| row.get(0),
    )?;
    Ok(serde_json::from_str(&text)?)
}

/// One revision's receipt, its documented columns, and how to query it.
///
/// Column titles come from the latest passing definition check, which
/// records each field's documented values. A source whose checks record no
/// title leaves it null.
pub(crate) fn revision_detail(db: &Connection, id: i64) -> Result<Value> {
    let receipt = revision(db, id)?;
    let definition_id = receipt["definition"]
        .as_i64()
        .context("revision has no definition")?;
    let definition = definition(db, definition_id)?.definition;
    let checked: Option<String> = db
        .query_row(
            "SELECT results FROM definition_checks WHERE definition_id=?1 AND passed
             ORDER BY id DESC LIMIT 1",
            [definition_id],
            |row| row.get(0),
        )
        .optional()?;
    let checked: Value = checked
        .as_deref()
        .map(serde_json::from_str)
        .transpose()?
        .unwrap_or_default();
    let title = |name: &str| {
        checked["fields"]
            .as_array()
            .and_then(|fields| fields.iter().find(|field| field["name"] == name))
            .map(|field| field["documented"]["title"].clone())
            .unwrap_or_default()
    };
    let mut columns = definition
        .fields
        .iter()
        .map(|field| {
            Ok(json!({
                "name": field.name,
                "type": field.field_type.name(),
                "sql_type": analytical::sql_type(field)?,
                "required": field.required,
                "title": title(&field.name),
            }))
        })
        .collect::<Result<Vec<_>>>()?;
    columns.push(json!({
        "name": "source_line",
        "type": "integer",
        "sql_type": "BIGINT",
        "required": true,
        "title": "One-based physical line of the record in the retained source member",
    }));
    let dialects = receipt["storage"]["engine"]
        .as_str()
        .map(|engine| cruntime::analytical::query::installed().reading(engine))
        .unwrap_or_default();
    Ok(json!({
        "coverage_note": coverage_note(&receipt),
        "query": {"tool": "dataset_query", "relation": sact::QUERY_RELATION, "dialects": dialects},
        "columns": columns,
        "links": links_from(db, id)?,
        "revision": receipt,
    }))
}

/// The recorded links that can join a source whose rows were read from
/// revision `root`: those whose left revision is `root`.
pub(crate) fn links_from(db: &Connection, root: i64) -> Result<Value> {
    let text: String = db.query_row(
        "SELECT json_group_array(json_object('link_id',l.id,'field',l.left_field,
             'resolves_to',json_object('revision',l.right_revision,'dataset',r.table_name,
                 'field',l.right_field,'cycle',r.scope,'coverage',r.coverage,'rows',r.rows),
             'matched',l.matched,'unmatched',l.unmatched,'empty',l.empty))
         FROM table_links l JOIN dataset_revisions r ON r.id=l.right_revision
         WHERE l.left_revision=?1",
        [root],
        |row| row.get(0),
    )?;
    Ok(serde_json::from_str(&text)?)
}

/// Says what is missing when no recorded link starts from revision `root`:
/// what links from the same dataset resolve to in other cycles, and the
/// reference revision that would be needed. Built from records only; it
/// names no dataset of its own.
pub(crate) fn missing_link(db: &Connection, root: i64) -> Result<String> {
    let left = side(db, root)?;
    let mut statement = db.prepare(
        "SELECT l.id, l.left_field, r.table_name, l.right_revision, r.scope
         FROM table_links l JOIN dataset_revisions lr ON lr.id=l.left_revision
         JOIN dataset_revisions r ON r.id=l.right_revision
         WHERE lr.table_name=?1 AND l.left_revision<>?2 ORDER BY l.id DESC LIMIT 20",
    )?;
    let related = statement
        .query_map(params![left.definition.name, root], |row| {
            Ok((
                row.get::<_, i64>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, i64>(3)?,
                row.get::<_, String>(4)?,
            ))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let name = &left.definition.name;
    let mut message = format!(
        "no recorded link starts from revision {root} ({name}, cycle {})",
        left.scope
    );
    if related.is_empty() {
        message.push_str(&format!(
            "; no link from any {name} revision is recorded either. Link a field of revision {root} to the key of a published reference revision of cycle {} with table_link",
            left.scope
        ));
        return Ok(message);
    }
    let mut needed = Vec::new();
    for (link, field, dataset, revision, cycle) in &related {
        message.push_str(&format!(
            ". Link {link} resolves {name}.{field} to {dataset} (revision {revision}, cycle {cycle})"
        ));
        if !needed.contains(dataset) {
            needed.push(dataset.clone());
        }
    }
    for dataset in needed {
        let published: Option<i64> = db
            .query_row(
                "SELECT id FROM dataset_revisions WHERE table_name=?1 AND scope=?2
                 AND status='published' ORDER BY id DESC LIMIT 1",
                params![dataset, left.scope],
                |row| row.get(0),
            )
            .optional()?;
        message.push_str(&match published {
            Some(revision) => format!(
                ". Revision {revision} ({dataset}, cycle {}) is published but not linked from revision {root}: link them with table_link",
                left.scope
            ),
            None => format!(
                ". A {dataset} revision for cycle {}, linked from revision {root}, is needed; none is published",
                left.scope
            ),
        });
    }
    Ok(message)
}

/// A link's record and the columns of the relation it forms over its left
/// revision, for `dataset_catalog {link}`.
pub(crate) fn link_detail(db: &Connection, id: i64) -> Result<Value> {
    let record = recorded_link(db, id)?;
    let left = side(
        db,
        record["left"]["revision"]
            .as_i64()
            .context("link has no left")?,
    )?;
    let right = side(
        db,
        record["right"]["revision"]
            .as_i64()
            .context("link has no right")?,
    )?;
    let mut columns = left
        .columns()?
        .into_iter()
        .map(|(name, sql_type)| json!({"name": name, "sql_type": sql_type}))
        .collect::<Vec<_>>();
    columns.extend(right.columns()?.into_iter().map(|(name, sql_type)| {
        json!({"name": format!("{}{name}", sact::LINKED_PREFIX), "sql_type": sql_type})
    }));
    Ok(json!({
        "link": record,
        "query": {
            "tool": "dataset_query",
            "relation": sact::QUERY_RELATION,
            "with_revision": {"revision": left.id, "link": id},
            "with_result": {
                "result": format!("<a saved result read from revision {}>", left.id),
                "link": id,
                "on": format!(
                    "<the result column holding {} values>",
                    record["left"]["field"].as_str().unwrap_or_default()
                ),
                "adds": sact::RESULT_ROW,
            },
        },
        "columns": columns,
        "note": format!(
            "Every row of the source, with the reference revision's columns prefixed {}; they are null where the key has no match",
            sact::LINKED_PREFIX
        ),
    }))
}

/// What rows a revision holds, in words a reader can repeat with a result.
pub(crate) fn coverage_note(receipt: &Value) -> String {
    let rows = receipt["rows"]
        .as_u64()
        .map_or_else(|| "an unrecorded number of".to_owned(), thousands);
    let member = receipt["source"]["member"].as_str().unwrap_or("the source");
    let id = &receipt["revision_id"];
    let cycle = receipt["cycle"].as_str().unwrap_or("unknown");
    if receipt["coverage"] == "complete" {
        format!("all {rows} rows of {member} (revision {id}, cycle {cycle})")
    } else {
        format!(
            "first {rows} rows of {member} (revision {id}, cycle {cycle}); a prefix sample, not the complete cycle"
        )
    }
}

pub(crate) fn thousands(value: u64) -> String {
    let digits = value.to_string();
    let mut out = String::new();
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            out.push(',');
        }
        out.push(digit);
    }
    out
}

/// A revision's receipt.
pub(crate) fn revision(db: &Connection, id: i64) -> Result<Value> {
    let text: String = db
        .query_row(
            "SELECT json_object('revision_id',r.id,'table',r.table_name,'definition',r.definition_id,
                'definition_digest',d.digest,'cycle',r.scope,'status',r.status,
                'source',json_object('sha256',r.source_sha256,'url',r.source_url,'member',r.member),
                'normalizer',r.normalizer,'coverage',r.coverage,
                'max_rows',CASE WHEN r.limit_key > 0 THEN r.limit_key END,
                'rows',r.rows,'key',json_extract(d.definition,'$.key'),'distinct_keys',r.distinct_keys,
                'policy',json_object('sha256',r.policy_sha256,'decision',r.decision),
                'attempt_id',r.attempt_id,'run_id',a.run_id,'created_at',r.created_at,
                'storage',CASE WHEN s.duckdb_table IS NOT NULL THEN
                    json_object('engine','duckdb','database','datasets.duckdb','table',s.duckdb_table) END)
             FROM dataset_revisions r JOIN table_definitions d ON d.id=r.definition_id
             JOIN attempts a ON a.id=r.attempt_id
             LEFT JOIN dataset_storage s ON s.revision_id=r.id WHERE r.id=?1",
            [id],
            |row| row.get(0),
        )
        .optional()?
        .with_context(|| format!("no dataset revision {id}"))?;
    Ok(serde_json::from_str(&text)?)
}

pub(crate) struct Side {
    pub(crate) id: i64,
    pub(crate) scope: String,
    pub(crate) definition: TableDefinition,
    pub(crate) table: String,
    rows: i64,
    distinct_keys: Option<i64>,
}

impl Side {
    /// The revision's queryable columns and their SQL types: its fields in
    /// order, then `source_line`.
    pub(crate) fn columns(&self) -> Result<Vec<(String, String)>> {
        let mut columns = self
            .definition
            .fields
            .iter()
            .map(|field| Ok((field.name.clone(), analytical::sql_type(field)?)))
            .collect::<Result<Vec<_>>>()?;
        columns.push(("source_line".to_owned(), "BIGINT".to_owned()));
        Ok(columns)
    }
}

pub(crate) fn side(db: &Connection, id: i64) -> Result<Side> {
    let (scope, status, definition, table, rows, distinct_keys): (
        _,
        _,
        String,
        Option<String>,
        _,
        _,
    ) = db
        .query_row(
            "SELECT r.scope, r.status, d.definition, s.duckdb_table, r.rows, r.distinct_keys
             FROM dataset_revisions r JOIN table_definitions d ON d.id=r.definition_id
             LEFT JOIN dataset_storage s ON s.revision_id=r.id WHERE r.id=?1",
            [id],
            |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get(2)?,
                    row.get(3)?,
                    row.get::<_, i64>(4)?,
                    row.get::<_, Option<i64>>(5)?,
                ))
            },
        )
        .optional()?
        .with_context(|| format!("no dataset revision {id}"))?;
    ensure!(status == "published", "revision {id} is not published");
    Ok(Side {
        id,
        scope,
        definition: serde_json::from_str(&definition)?,
        table: table.with_context(|| format!("revision {id} has no DuckDB table"))?,
        rows,
        distinct_keys,
    })
}

fn field_index(side: &Side, name: &str) -> Result<usize> {
    side.definition
        .field(name)
        .map(|(index, _)| index)
        .with_context(|| {
            format!(
                "{} (revision {}) has no field {name}",
                side.definition.name, side.id
            )
        })
}

const UNMATCHED_SAMPLE: usize = 20;

struct Joined {
    left_rows: u64,
    matched: u64,
    unmatched: u64,
    empty: u64,
    unmatched_keys: Vec<String>,
    digest: String,
}

/// Left-joins every row of `left` to `right` by key and digests the result.
fn join(
    state: &Path,
    left: &Side,
    left_index: usize,
    right: &Side,
    query: &analytical::Join<'_>,
) -> Result<Joined> {
    let mut hash = Sha256::new();
    hash.update(format!(
        "left={};right={};field={left_index}\n",
        left.id, right.id
    ));
    let mut joined = Joined {
        left_rows: 0,
        matched: 0,
        unmatched: 0,
        empty: 0,
        unmatched_keys: Vec::new(),
        digest: String::new(),
    };
    query.pairs(state, |line, value, right_line| {
        joined.left_rows += 1;
        if right_line.is_some() {
            joined.matched += 1;
        } else if let Some(value) = value {
            joined.unmatched += 1;
            if joined.unmatched_keys.len() < UNMATCHED_SAMPLE
                && !joined.unmatched_keys.contains(&value)
            {
                joined.unmatched_keys.push(value);
            }
        } else {
            joined.empty += 1;
        }
        hash.update(format!(
            "{line}\t{}\n",
            right_line.map(|line| line.to_string()).unwrap_or_default()
        ));
    })?;
    joined.digest = format!("{:x}", hash.finalize());
    Ok(joined)
}

/// Checks and records a many-to-one link between two pinned revisions.
pub(crate) fn link(
    tx: &Transaction<'_>,
    state: &Path,
    left_revision: i64,
    left_field: &str,
    right_revision: i64,
    right_field: &str,
    attempt: i64,
) -> Result<Value> {
    ensure_check!(
        left_revision != right_revision || left_field != right_field,
        "linking {left_field} of revision {left_revision} to itself relates every row only to itself"
    );
    let left = side(tx, left_revision)?;
    let right = side(tx, right_revision)?;
    let left_index = field_index(&left, left_field)?;
    field_index(&right, right_field)?;
    ensure_check!(
        right.definition.key.as_deref() == Some(right_field),
        "a many-to-one link must target the key of {} ({}), not {right_field}",
        right.definition.name,
        right.definition.key.as_deref().unwrap_or("no key declared")
    );
    ensure_check!(
        left.scope == right.scope,
        "revision {} is cycle {} but revision {} is cycle {}; link the snapshot of the same cycle",
        left.id,
        left.scope,
        right.id,
        right.scope
    );
    let right_rows = right.rows;
    let right_distinct = right
        .distinct_keys
        .context("right revision has no distinct key count")?;
    ensure_check!(
        right_rows == right_distinct,
        "revision {} has {right_rows} rows but {right_distinct} distinct {right_field} values",
        right.id
    );
    ensure_check!(
        left.definition.fields[left_index].field_type
            == right.definition.fields[field_index(&right, right_field)?].field_type,
        "link fields must have the same declared type"
    );
    let query = analytical::Join {
        left_table: &left.table,
        left_field,
        right_table: &right.table,
        right_field,
    };
    let joined = join(state, &left, left_index, &right, &query)?;

    let existing: Option<i64> = tx
        .query_row(
            "SELECT id FROM table_links WHERE left_revision=?1 AND left_field=?2
             AND right_revision=?3 AND right_field=?4",
            params![left.id, left_field, right.id, right_field],
            |row| row.get(0),
        )
        .optional()?;
    let id = match existing {
        Some(id) => id,
        None => {
            tx.execute(
                "INSERT INTO table_links(attempt_id, cardinality, left_revision, left_field,
                    right_revision, right_field, left_rows, matched, unmatched, empty,
                    right_rows, right_distinct, unmatched_keys, result_digest)
                 VALUES(?1, 'many_to_one', ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)",
                params![
                    attempt,
                    left.id,
                    left_field,
                    right.id,
                    right_field,
                    joined.left_rows,
                    joined.matched,
                    joined.unmatched,
                    joined.empty,
                    right_rows,
                    right_distinct,
                    serde_json::to_string(&joined.unmatched_keys)?,
                    joined.digest,
                ],
            )?;
            tx.last_insert_rowid()
        }
    };
    let mut record = link_record(tx, id, Some(&joined))?;
    record["existing"] = json!(existing.is_some());
    Ok(record)
}

/// A recorded link: both pinned revisions and fields, counts, and digest.
pub(crate) fn recorded_link(db: &Connection, id: i64) -> Result<Value> {
    link_record(db, id, None)
}

/// A link's record. With `recheck`, also the freshly recomputed result.
fn link_record(db: &Connection, id: i64, recheck: Option<&Joined>) -> Result<Value> {
    let text: String = db
        .query_row(
            "SELECT json_object('link_id',id,'cardinality',cardinality,
                'left',json_object('revision',left_revision,'field',left_field),
                'right',json_object('revision',right_revision,'field',right_field),
                'left_rows',left_rows,'matched',matched,'unmatched',unmatched,'empty',empty,
                'right_rows',right_rows,'right_distinct',right_distinct,
                'unmatched_keys',json(unmatched_keys),'result_digest',result_digest,
                'attempt_id',attempt_id,'created_at',created_at)
             FROM table_links WHERE id=?1",
            [id],
            |row| row.get(0),
        )
        .optional()?
        .with_context(|| format!("no table link {id}"))?;
    let mut record: Value = serde_json::from_str(&text)?;
    for side in ["left", "right"] {
        let revision_id = record[side]["revision"].as_i64().unwrap_or_default();
        let receipt = revision(db, revision_id)?;
        record[side]["table"] = receipt["table"].clone();
        record[side]["cycle"] = receipt["cycle"].clone();
        record[side]["source"] = receipt["source"].clone();
        record[side]["rows"] = receipt["rows"].clone();
        record[side]["storage"] = receipt["storage"].clone();
    }
    if let Some(joined) = recheck {
        record["recheck"] = json!({
            "result_digest": joined.digest,
            "matched": joined.matched,
            "unmatched": joined.unmatched,
            "unchanged": record["result_digest"] == json!(joined.digest),
        });
    }
    Ok(record)
}

/// Reads a page from the pinned tables. Full digest verification is explicit.
pub(crate) fn rejoin(
    db: &Connection,
    state: &Path,
    args: sact::JoinArgs,
    limit: u64,
) -> Result<Value> {
    let (left_id, left_field, right_id, right_field): (i64, String, i64, String) = db
        .query_row(
            "SELECT left_revision, left_field, right_revision, right_field FROM table_links WHERE id=?1",
            [args.link], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
        ).optional()?.with_context(|| format!("no table link {}", args.link))?;
    let left = side(db, left_id)?;
    let right = side(db, right_id)?;
    let query = analytical::Join {
        left_table: &left.table,
        left_field: &left_field,
        right_table: &right.table,
        right_field: &right_field,
    };
    let pick = |side: &Side, names: Option<Vec<String>>| -> Result<Vec<String>> {
        let names = names.filter(|names| !names.is_empty()).unwrap_or_else(|| {
            side.definition
                .fields
                .iter()
                .take(2)
                .map(|field| field.name.clone())
                .collect()
        });
        for name in &names {
            field_index(side, name)?;
        }
        Ok(names)
    };
    let left_fields = pick(&left, args.left_fields)?;
    let right_fields = pick(&right, args.right_fields)?;
    let offset = args.offset.unwrap_or(0);
    let verified = args
        .verify
        .then(|| {
            join(
                state,
                &left,
                field_index(&left, &left_field)?,
                &right,
                &query,
            )
        })
        .transpose()?;
    let mut record = link_record(db, args.link, verified.as_ref())?;
    let select = |fields: &[String], values: Vec<Option<String>>| -> Value {
        Value::Object(
            fields
                .iter()
                .cloned()
                .zip(values.into_iter().map(|value| json!(value)))
                .collect(),
        )
    };
    let rows = query
        .page(state, &left_fields, &right_fields, offset, limit)?
        .into_iter()
        .map(|row| {
            json!({
                "left_line": row.left_line,
                "left": select(&left_fields, row.left),
                "right_line": row.right_line,
                "right": row.right_line.map(|_| select(&right_fields, row.right)),
            })
        })
        .collect::<Vec<_>>();
    record["offset"] = json!(offset);
    record["rows"] = json!(rows);
    Ok(record)
}

/// Dataset receipts and recorded link evidence for one run.
pub(crate) fn evidence(db: &Connection, run_id: i64) -> Result<Value> {
    let mut checks = Vec::new();
    let mut statement = db.prepare(
        "SELECT json_object('check_id',c.id,'attempt_id',c.attempt_id,'definition_id',d.id,
            'table',d.name,'definition_digest',d.digest,'definition',json(d.definition),
            'proposed_by',c.proposed_by,'passed',CASE WHEN c.passed THEN json('true') ELSE json('false') END,
            'evidence',json(c.evidence),'results',json(c.results),'created_at',c.created_at)
         FROM definition_checks c JOIN table_definitions d ON d.id=c.definition_id
         JOIN attempts a ON a.id=c.attempt_id WHERE a.run_id=?1 ORDER BY c.id",
    )?;
    for row in statement.query_map([run_id], |row| row.get::<_, String>(0))? {
        checks.push(serde_json::from_str::<Value>(&row?)?);
    }
    let mut revisions = Vec::new();
    let mut statement = db.prepare(
        "SELECT r.id FROM dataset_revisions r JOIN attempts a ON a.id=r.attempt_id
         WHERE a.run_id=?1 ORDER BY r.id",
    )?;
    for id in statement.query_map([run_id], |row| row.get::<_, i64>(0))? {
        revisions.push(revision(db, id?)?);
    }
    let mut links = Vec::new();
    let mut statement = db.prepare(
        "SELECT l.id FROM table_links l JOIN attempts a ON a.id=l.attempt_id
         WHERE a.run_id=?1 ORDER BY l.id",
    )?;
    for id in statement.query_map([run_id], |row| row.get::<_, i64>(0))? {
        links.push(link_record(db, id?, None)?);
    }
    Ok(json!({
        "definition_checks": checks,
        "revisions": revisions,
        "links": links,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use sact::{FieldDefinition, FieldType};

    fn state() -> Result<Connection> {
        let db = Connection::open_in_memory()?;
        db.execute_batch(include_str!("schema.sql"))?;
        db.execute(
            "INSERT INTO policies VALUES(?1, ?2)",
            params![
                crules::dataset_policy_digest(),
                crules::LOCAL_DATASET_POLICY
            ],
        )?;
        db.execute_batch(
            "INSERT INTO runs(actor, objective, full_granted) VALUES('human', 'test', 1);
             INSERT INTO attempts(run_id, capability, version, arguments, effect) VALUES(1, 't', '0', '{}', 'write_dataset');",
        )?;
        Ok(db)
    }

    fn committee_definition(db: &mut Connection) -> Result<Definition> {
        let definition = TableDefinition {
            name: "committees".to_owned(),
            fields: vec![
                FieldDefinition {
                    name: "ID".to_owned(),
                    field_type: FieldType::Text,
                    max_length: 3,
                    scale: None,
                    required: true,
                },
                FieldDefinition {
                    name: "NAME".to_owned(),
                    field_type: FieldType::Text,
                    max_length: 10,
                    scale: None,
                    required: false,
                },
            ],
            key: Some("ID".to_owned()),
        };
        let tx = db.transaction()?;
        let (id, _, _) = record_check(&tx, &definition, 1, "human", &json!({}), &json!({}), true)?;
        tx.commit()?;
        definition_by_id(db, id)
    }

    fn definition_by_id(db: &Connection, id: i64) -> Result<Definition> {
        definition(db, id)
    }

    fn publish_lines(
        db: &mut Connection,
        state: &Path,
        definition: &Definition,
        sha: &str,
        lines: &[&str],
    ) -> Result<Value> {
        let publication = Publication {
            definition,
            scope: "1980".to_owned(),
            source_sha256: sha,
            source_url: "test",
            member: "cm.txt",
            normalizer: "test-normalizer",
            limit: None,
            operation: Operation::Append,
            actor: "human",
            full_granted: true,
            attempt: 1,
        };
        let authorized = authorize(&publication)?;
        let tx = db.transaction()?;
        let receipt = publish(&tx, state, &publication, authorized, |visit| {
            for (index, line) in lines.iter().enumerate() {
                visit(
                    index as u64 + 1,
                    line.split('|').map(str::to_owned).collect(),
                )?;
            }
            Ok(lines.len() as u64)
        })?;
        tx.commit()?;
        Ok(receipt)
    }

    #[test]
    fn publication_is_validated_idempotent_and_append_only() -> Result<()> {
        let mut db = state()?;
        let directory = tempfile::tempdir()?;
        let state = directory.path();
        let definition = committee_definition(&mut db)?;
        let sha_a = "a".repeat(64);
        let sha_b = "b".repeat(64);

        let first = publish_lines(&mut db, state, &definition, &sha_a, &["C01|ALPHA", "C02|"])?;
        assert_eq!(
            (first["rows"].as_i64(), first["existing"].as_bool()),
            (Some(2), Some(false))
        );
        let again = publish_lines(&mut db, state, &definition, &sha_a, &["C01|ALPHA", "C02|"])?;
        assert_eq!(again["revision_id"], first["revision_id"]);
        assert_eq!(again["existing"], json!(true));

        // Each failure leaves no revision and no rows behind.
        let counts = |db: &Connection| -> Result<(i64, i64)> {
            Ok(db.query_row(
                "SELECT (SELECT count(*) FROM dataset_revisions), (SELECT count(*) FROM dataset_rows)",
                [],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )?)
        };
        let before = counts(&db)?;
        assert_eq!(before, (1, 0));
        assert_eq!(first["storage"]["table"], json!("committees_r1"));
        let duplicate =
            publish_lines(&mut db, state, &definition, &sha_b, &["C01|A", "C01|B"]).unwrap_err();
        assert!(format!("{duplicate:#}").contains("duplicate key ID \"C01\", first at line 1"));
        let malformed =
            publish_lines(&mut db, state, &definition, &sha_b, &["C01|A", "C002|B"]).unwrap_err();
        assert!(format!("{malformed:#}").contains("line 2: ID: length 4 exceeds max_length 3"));
        let short = publish_lines(&mut db, state, &definition, &sha_b, &["C01"]).unwrap_err();
        assert!(format!("{short:#}").contains("expected 2 fields, found 1"));
        assert_eq!(counts(&db)?, before);

        // A different source appends a second snapshot; the first is unchanged.
        let second = publish_lines(&mut db, state, &definition, &sha_b, &["C01|RENAMED"])?;
        assert_ne!(second["revision_id"], first["revision_id"]);
        assert_eq!(
            revision(&db, first["revision_id"].as_i64().unwrap())?["rows"],
            json!(2)
        );

        // The schema refuses changes to published history.
        for statement in [
            "UPDATE dataset_storage SET duckdb_table='other'",
            "DELETE FROM dataset_storage",
            "UPDATE dataset_revisions SET rows=0",
            "DELETE FROM dataset_revisions",
            "UPDATE table_definitions SET definition='{}'",
            "DELETE FROM definition_checks",
            "INSERT INTO dataset_rows VALUES(1, 99, 'C99', '[\"C99\",\"\"]')",
        ] {
            assert!(
                db.execute_batch(statement).is_err(),
                "{statement} was allowed"
            );
        }
        Ok(())
    }

    #[test]
    fn policy_refuses_overwrite_and_unvalidated_definitions() -> Result<()> {
        let mut db = state()?;
        let definition = committee_definition(&mut db)?;
        let sha = "a".repeat(64);
        let mut publication = Publication {
            definition: &definition,
            scope: "1980".to_owned(),
            source_sha256: &sha,
            source_url: "test",
            member: "cm.txt",
            normalizer: "test-normalizer",
            limit: None,
            operation: Operation::Replace,
            actor: "wallace",
            full_granted: true,
            attempt: 1,
        };
        let denied = authorize(&publication).err().expect("replace is denied");
        assert!(denied.downcast_ref::<Denied>().is_some());
        publication.operation = Operation::Append;
        let unvalidated = Definition {
            status: "unvalidated",
            ..definition_by_id(&db, definition.id)?
        };
        publication.definition = &unvalidated;
        assert!(authorize(&publication).is_err());
        Ok(())
    }

    #[test]
    fn links_pin_revisions_and_report_misses() -> Result<()> {
        let mut db = state()?;
        let directory = tempfile::tempdir()?;
        let state = directory.path();
        let committees = committee_definition(&mut db)?;
        let right = publish_lines(
            &mut db,
            state,
            &committees,
            &"a".repeat(64),
            &["C01|ALPHA", "C02|BETA"],
        )?;
        // A contribution-like table: its first field references committees.
        let contributions = TableDefinition {
            name: "contributions".to_owned(),
            fields: vec![FieldDefinition {
                name: "CMTE".to_owned(),
                field_type: FieldType::Text,
                max_length: 3,
                scale: None,
                required: false,
            }],
            key: None,
        };
        let tx = db.transaction()?;
        let (id, _, _) = record_check(
            &tx,
            &contributions,
            1,
            "human",
            &json!({}),
            &json!({}),
            true,
        )?;
        tx.commit()?;
        let contributions = definition_by_id(&db, id)?;
        let left = publish_lines(
            &mut db,
            state,
            &contributions,
            &"c".repeat(64),
            &["C02", "C09", "", "C01"],
        )?;
        let (left, right) = (
            left["revision_id"].as_i64().unwrap(),
            right["revision_id"].as_i64().unwrap(),
        );

        let tx = db.transaction()?;
        let record = link(&tx, state, left, "CMTE", right, "ID", 1)?;
        tx.commit()?;
        assert_eq!(
            (
                record["matched"].clone(),
                record["unmatched"].clone(),
                record["empty"].clone()
            ),
            (json!(2), json!(1), json!(1))
        );
        assert_eq!(record["unmatched_keys"], json!(["C09"]));
        let detail = revision_detail(&db, left)?;
        assert_eq!(detail["query"]["relation"], json!("dataset"));
        assert_eq!(detail["query"]["dialects"], json!(["duckdb"]));
        assert_eq!(
            detail["columns"][0],
            json!({"name": "CMTE", "type": "text", "sql_type": "VARCHAR", "required": false, "title": null})
        );
        assert_eq!(detail["columns"][1]["name"], json!("source_line"));
        assert_eq!(
            detail["coverage_note"],
            json!(format!(
                "all 4 rows of cm.txt (revision {left}, cycle 1980)"
            ))
        );
        let page = rejoin(
            &db,
            state,
            sact::JoinArgs {
                link: 1,
                offset: None,
                limit: Some(10),
                left_fields: None,
                right_fields: Some(vec!["NAME".to_owned()]),
                verify: true,
            },
            10,
        )?;
        assert_eq!(page["recheck"]["unchanged"], json!(true));
        assert_eq!(page["rows"][0]["right"], json!({"NAME": "BETA"}));
        assert_eq!(page["rows"][1]["right_line"], Value::Null);

        // The right side must be the key, and the link must not cross scopes.
        let tx = db.transaction()?;
        assert!(link(&tx, state, left, "CMTE", right, "NAME", 1).is_err());
        assert!(link(&tx, state, right, "ID", left, "CMTE", 1).is_err());
        assert!(link(&tx, state, right, "ID", right, "ID", 1).is_err());
        Ok(())
    }
}

#[cfg(test)]
mod coverage_tests {
    use super::*;

    #[test]
    fn coverage_notes_state_prefix_samples() {
        let prefix = json!({"rows": 50000, "coverage": "prefix", "revision_id": 1, "cycle": "2026",
            "source": {"member": "itcont.txt"}});
        assert_eq!(
            coverage_note(&prefix),
            "first 50,000 rows of itcont.txt (revision 1, cycle 2026); a prefix sample, not the complete cycle"
        );
        assert_eq!(thousands(1234567), "1,234,567");
        assert_eq!(thousands(999), "999");
    }
}
