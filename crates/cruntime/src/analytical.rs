//! Embedded DuckDB execution for CPM-approved dataset revisions.
//!
//! Publication writes a revision's table, links and joins read pinned
//! tables, and [`query`] defines pluggable read-only query executors;
//! [`duckdb_executor`] is the DuckDB one.
//!
//! Each operation opens its own DuckDB instance on `datasets.duckdb`. Two
//! instances in one process do not exclude each other through file locks,
//! so `STORAGE` does: a publication holds it for writing, and readers hold
//! it for reading. Separate processes are kept apart by CPM's writer lock.

pub mod duckdb_executor;
mod guard;
pub mod query;

use std::collections::HashSet;
use std::path::Path;
use std::sync::RwLock;

use anyhow::{Context, Result, ensure};
use duckdb::types::Value;
use duckdb::{AccessMode, Config, Connection, appender_params_from_iter, params};
use sact::{FieldDefinition, FieldType, TableDefinition};

pub const FILE_NAME: &str = "datasets.duckdb";
const STAGING: &str = "grundyoke_ingest";

/// Excludes reads of `datasets.duckdb` while this process writes it.
static STORAGE: RwLock<()> = RwLock::new(());

fn read_storage() -> std::sync::RwLockReadGuard<'static, ()> {
    STORAGE
        .read()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn identifier(name: &str) -> String {
    format!("\"{}\"", name.replace('"', "\"\""))
}

/// The DuckDB column type a validated field is stored as.
pub fn sql_type(field: &FieldDefinition) -> Result<String> {
    Ok(match field.field_type {
        FieldType::Text => "VARCHAR".to_owned(),
        FieldType::Integer | FieldType::Decimal => {
            ensure!(
                field.max_length <= 38,
                "{} exceeds DuckDB's supported precision of 38 digits",
                field.name
            );
            match field.field_type {
                FieldType::Integer if field.max_length <= 18 => "BIGINT".to_owned(),
                FieldType::Integer => "HUGEINT".to_owned(),
                _ => format!(
                    "DECIMAL({},{})",
                    field.max_length,
                    field.scale.context("decimal field has no scale")?
                ),
            }
        }
        FieldType::DateMmddyyyy => "DATE".to_owned(),
    })
}

/// Names are quoted as identifiers. Field types come from the checked contract.
/// The only existing table a writer may replace is an unpublished orphan
/// with the same name, left by a crash before the CPM receipt committed.
pub fn write_snapshot(
    state: &Path,
    table: &str,
    definition: &TableDefinition,
    records: impl FnOnce(&mut dyn FnMut(u64, Vec<String>) -> Result<()>) -> Result<u64>,
) -> Result<u64> {
    let mut names = HashSet::from(["source_line".to_owned()]);
    let mut staging_columns = vec!["source_line BIGINT NOT NULL".to_owned()];
    let mut typed_columns = vec!["source_line BIGINT NOT NULL".to_owned()];
    let mut projection = vec!["source_line".to_owned()];
    for field in &definition.fields {
        ensure!(
            names.insert(field.name.to_ascii_lowercase()),
            "DuckDB column {} is duplicated or reserved",
            field.name
        );
        let name = identifier(&field.name);
        let kind = sql_type(field)?;
        staging_columns.push(format!("{name} VARCHAR"));
        let required = if field.required { " NOT NULL" } else { "" };
        typed_columns.push(format!("{name} {kind}{required}"));
        projection.push(match field.field_type {
            FieldType::Text => name,
            FieldType::DateMmddyyyy => format!("strptime({name}, '%m%d%Y')::DATE"),
            _ => format!("CAST({name} AS {kind})"),
        });
    }

    let _storage = STORAGE
        .write()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let mut db = connect(state, AccessMode::ReadWrite)?;
    let tx = db.transaction()?;
    let table = identifier(table);
    tx.execute_batch(&format!(
        "CREATE TABLE {STAGING} ({})",
        staging_columns.join(", ")
    ))?;
    let rows = {
        let mut appender = tx.appender(STAGING)?;
        let rows = records(&mut |line, values| {
            let line = i64::try_from(line).context("source line exceeds BIGINT")?;
            let values =
                std::iter::once(Value::BigInt(line)).chain(values.into_iter().map(|value| {
                    if value.is_empty() {
                        Value::Null
                    } else {
                        Value::Text(value)
                    }
                }));
            appender.append_row(appender_params_from_iter(values))?;
            Ok(())
        })?;
        appender.flush()?;
        rows
    };
    ensure!(rows > 0, "cannot publish an empty snapshot");
    tx.execute_batch(&format!(
        "DROP TABLE IF EXISTS {table}; CREATE TABLE {table} ({})",
        typed_columns.join(", ")
    ))?;
    tx.execute_batch(&format!(
        "INSERT INTO {table} SELECT {} FROM {STAGING}",
        projection.join(", ")
    ))?;
    if let Some(key) = &definition.key {
        let key = identifier(key);
        let mut duplicates = tx.prepare(&format!(
            "SELECT CAST({key} AS VARCHAR), min(source_line), max(source_line)
             FROM {table} GROUP BY {key} HAVING count(*) > 1 ORDER BY min(source_line) LIMIT 1"
        ))?;
        if let Some(row) = duplicates.query([])?.next()? {
            let value: String = row.get(0)?;
            let first: i64 = row.get(1)?;
            let second: i64 = row.get(2)?;
            anyhow::bail!(
                "line {second}: duplicate key {} {value:?}, first at line {first}",
                definition.key.as_deref().unwrap_or_default()
            );
        }
    }
    tx.execute_batch(&format!("DROP TABLE {STAGING}"))?;
    tx.commit()?;
    Ok(rows)
}

fn connect(state: &Path, mode: AccessMode) -> Result<Connection> {
    let path = state.join(FILE_NAME);
    Connection::open_with_flags(&path, Config::default().access_mode(mode)?.threads(4)?)
        .with_context(|| format!("open analytical database {}", path.display()))
}

pub struct Join<'a> {
    pub left_table: &'a str,
    pub left_field: &'a str,
    pub right_table: &'a str,
    pub right_field: &'a str,
}

impl Join<'_> {
    fn join_clause(&self) -> String {
        format!(
            "FROM {} l LEFT JOIN {} r ON l.{} = r.{}",
            identifier(self.left_table),
            identifier(self.right_table),
            identifier(self.left_field),
            identifier(self.right_field)
        )
    }

    pub fn pairs(
        &self,
        state: &Path,
        mut visit: impl FnMut(i64, Option<String>, Option<i64>),
    ) -> Result<()> {
        let _storage = read_storage();
        let db = connect(state, AccessMode::ReadOnly)?;
        let mut statement = db.prepare(&format!(
            "SELECT l.source_line, CASE WHEN r.source_line IS NULL THEN CAST(l.{} AS VARCHAR) END,
                    r.source_line {} ORDER BY l.source_line",
            identifier(self.left_field),
            self.join_clause()
        ))?;
        let mut query = statement.query([])?;
        while let Some(row) = query.next()? {
            visit(row.get(0)?, row.get(1)?, row.get(2)?);
        }
        Ok(())
    }

    pub fn page(
        &self,
        state: &Path,
        left: &[String],
        right: &[String],
        offset: u64,
        limit: u64,
    ) -> Result<Vec<JoinedRow>> {
        let mut columns = vec!["l.source_line".to_owned(), "r.source_line".to_owned()];
        for (alias, fields) in [("l", left), ("r", right)] {
            columns.extend(
                fields
                    .iter()
                    .map(|field| format!("CAST({alias}.{} AS VARCHAR)", identifier(field))),
            );
        }
        let _storage = read_storage();
        let db = connect(state, AccessMode::ReadOnly)?;
        let mut statement = db.prepare(&format!(
            "SELECT {} FROM (SELECT * FROM {} ORDER BY source_line LIMIT ? OFFSET ?) l
             LEFT JOIN {} r ON l.{} = r.{} ORDER BY l.source_line",
            columns.join(", "),
            identifier(self.left_table),
            identifier(self.right_table),
            identifier(self.left_field),
            identifier(self.right_field)
        ))?;
        let mut query = statement.query(params![limit, offset])?;
        let mut result = Vec::new();
        while let Some(row) = query.next()? {
            let value = |start, size| {
                (start..start + size)
                    .map(|i| row.get(i))
                    .collect::<duckdb::Result<Vec<Option<String>>>>()
            };
            result.push(JoinedRow {
                left_line: row.get(0)?,
                right_line: row.get(1)?,
                left: value(2, left.len())?,
                right: value(2 + left.len(), right.len())?,
            });
        }
        Ok(result)
    }
}

pub struct JoinedRow {
    pub left_line: i64,
    pub right_line: Option<i64>,
    pub left: Vec<Option<String>>,
    pub right: Vec<Option<String>>,
}

/// Write a bounded frequency table. Labels are data, including model names.
pub fn write_counts(path: &Path, rows: &[(String, i64)]) -> Result<()> {
    let db = Connection::open_in_memory()?;
    db.execute_batch("CREATE TABLE counts(label VARCHAR, frequency BIGINT)")?;
    let mut insert = db.prepare("INSERT INTO counts VALUES (?,?)")?;
    for (label, n) in rows {
        insert.execute(params![label, n])?;
    }
    let file = path
        .to_str()
        .context("non UTF-8 Parquet path")?
        .replace('\'', "''");
    db.execute_batch(&format!("COPY counts TO '{file}' (FORMAT PARQUET)"))?;
    Ok(())
}
