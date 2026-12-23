//! The DuckDB query executor: DuckDB SQL over a published revision's table
//! or a saved result's Parquet file.
//!
//! CPM has already resolved and authorized the source. This module only
//! runs the statement, inside these boundaries:
//!
//! 1. A private in-memory DuckDB defines the relation as a temporary view of
//!    the one source. A table is read through `datasets.duckdb` attached
//!    read-only under a catalog that is not on the search path. A Parquet
//!    file is read through `read_parquet`. A linked source is the view of
//!    its base left-joined to the reference table by the link's key, with
//!    the reference's columns prefixed `ref_`; for a Parquet base, the view
//!    adds `result_row` and keeps saved order. Every name in the view comes
//!    from CPM's records, and its match counts are taken before the
//!    statement runs.
//! 2. `allowed_paths` then names only the files this query needs: the
//!    Parquet source and the save path. External access is then disabled
//!    and the configuration locked, so the statement can reach no other
//!    file, the network, or an extension, and cannot change a setting.
//!    Extension autoloading is off from the start. DuckDB still permits
//!    re-attaching the file already attached; the guard refuses every
//!    statement that is not a query.
//! 3. The `guard` module checks DuckDB's own statement tree: exactly one
//!    query, reading only the relation, CTEs in scope, and pure table
//!    functions. The checked text is the text that runs.
//! 4. To save, the checked statement is wrapped as
//!    `SELECT * FROM (<statement>) LIMIT <bound + 1>`. The wrapped text is
//!    checked again, then written with `COPY ... TO <save path>` as Parquet.
//!    Because the wrapped text parses as one query with balanced parentheses,
//!    the statement cannot escape the COPY. A result over the row or byte
//!    bound is deleted and reported as too large. The response rows are then
//!    read back from the saved file, so they are exactly what was kept.
//! 5. A watchdog interrupts the statement at the deadline. DuckDB acts on the
//!    interrupt at its next check between units of work, so a single long
//!    step can overrun; the receipt records the actual elapsed time. Memory
//!    and threads are bounded by DuckDB settings, and returned rows and bytes
//!    are bounded here. The duckdb crate materializes a response before the
//!    row bound applies; saving streams to the file instead.
//!
//! Values keep their exact text: decimals and 128-bit integers are strings,
//! 64-bit integers and floats are JSON numbers, and NULL is null.

use std::fs;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, mpsc};
use std::time::{Duration, Instant};

use duckdb::arrow::array::Array;
use duckdb::arrow::datatypes::DataType;
use duckdb::arrow::util::display::{ArrayFormatter, FormatOptions};
use duckdb::{Config, Connection};
use sact::DialectDescriptor;
use serde_json::{Number, Value};

use super::query::{
    Column, Failure, FailureKind, Limits, Linked, Matches, Output, QueryExecutor, Request, Saved,
    Source,
};
use super::{FILE_NAME, STORAGE, guard, identifier};

const SOURCE: &str = "grundyoke_source";
const PAGE_RELATION: &str = "saved_result";

/// What a caller choosing a dialect needs to know about DuckDB's grammar
/// here. Keep it in step with the guard and its tests.
const GRAMMAR: &str = "One DuckDB query over the relation dataset: SELECT or FROM-first syntax, CTEs (including recursive), self-joins of any kind (including ASOF, POSITIONAL, SEMI, ANTI, LATERAL), subqueries, set operations (including UNION BY NAME), window functions, QUALIFY, GROUP BY ALL, GROUPING SETS, ROLLUP, CUBE, FILTER clauses, UNPIVOT, VALUES, SAMPLE, the table functions unnest, generate_series, and range, and DuckDB's scalar, aggregate, list, struct, map, regex, text, and date functions. Not available: the PIVOT statement (use conditional aggregation, such as sum(x) FILTER (WHERE k = 'a')), other tables or files, DESCRIBE and SUMMARIZE (dataset_catalog lists the columns), and statements that are not queries.";

pub struct DuckDb {
    descriptor: DialectDescriptor,
}

impl DuckDb {
    pub fn new() -> Self {
        Self {
            descriptor: DialectDescriptor {
                name: "duckdb".to_owned(),
                language: "sql".to_owned(),
                reads: vec!["duckdb".to_owned(), "parquet".to_owned()],
                grammar: GRAMMAR.to_owned(),
            },
        }
    }
}

impl Default for DuckDb {
    fn default() -> Self {
        Self::new()
    }
}

impl QueryExecutor for DuckDb {
    fn descriptor(&self) -> &DialectDescriptor {
        &self.descriptor
    }

    fn run(&self, request: &Request<'_>) -> Result<Output, Failure> {
        let result = run(request);
        if result.is_err()
            && let Some(path) = request.save
        {
            let _ = fs::remove_file(path);
        }
        result
    }
}

fn run(request: &Request<'_>) -> Result<Output, Failure> {
    let (limits, relation) = (request.limits, request.relation);
    let started = Instant::now();
    let deadline = started + Duration::from_millis(limits.timeout_ms);
    let fail = |kind, message: String| Failure {
        kind,
        message,
        elapsed_ms: started.elapsed().as_millis() as u64,
    };
    let sql = request
        .sql
        .trim()
        .trim_end_matches(|c: char| c == ';' || c.is_whitespace());
    if sql.is_empty() {
        return Err(fail(FailureKind::Invalid, "the statement is empty".into()));
    }
    if sql.len() > sact::MAX_QUERY_SQL_BYTES {
        return Err(fail(
            FailureKind::Invalid,
            format!("the statement exceeds {} bytes", sact::MAX_QUERY_SQL_BYTES),
        ));
    }

    // A publication in this process writes datasets.duckdb; wait for it
    // within the deadline rather than read a file being written. Parquet
    // artifacts are immutable and need no lock.
    let _storage = if request.source.reads_tables() {
        Some(storage_read(deadline).ok_or_else(|| {
            fail(
                FailureKind::StorageBusy,
                "a dataset publication held the analytical database for the whole query deadline"
                    .into(),
            )
        })?)
    } else {
        None
    };

    let mut allowed = Vec::new();
    allowed.extend(request.source.parquet());
    allowed.extend(request.save);
    let db =
        sandbox(request.state, request.source, relation, limits, &allowed).map_err(|error| {
            fail(
                FailureKind::Failed,
                format!("prepare the query sandbox: {error:#}"),
            )
        })?;
    check(&db, sql, relation).map_err(|(kind, message)| fail(kind, message))?;
    let copy = match request.save {
        Some(path) => {
            let wrapped = format!(
                "SELECT * FROM (\n{sql}\n) AS grundyoke_result LIMIT {}",
                limits.max_saved_rows + 1
            );
            check(&db, &wrapped, relation).map_err(|(_, message)| {
                fail(
                    FailureKind::Refused,
                    format!("the statement cannot be saved as written: {message}"),
                )
            })?;
            Some((
                format!(
                    "COPY ({wrapped}) TO {} (FORMAT parquet, COMPRESSION zstd)",
                    literal(path)
                ),
                format!("SELECT * FROM read_parquet({})", literal(path)),
            ))
        }
        None => None,
    };
    let engine: String = db
        .query_row("SELECT version()", [], |row| row.get(0))
        .map_err(|error| fail(FailureKind::Failed, error.to_string()))?;

    let matches = match request.source {
        Source::Linked(linked) if matches!(linked.base, Source::Parquet(_)) => {
            match with_deadline(&db, deadline, || count_matches(&db, relation, linked)) {
                (Ok(matches), _) => Some(matches),
                (Err(_), true) => {
                    return Err(fail(
                        FailureKind::Timeout,
                        format!(
                            "counting the linked rows ran past the {} ms limit",
                            limits.timeout_ms
                        ),
                    ));
                }
                (Err(error), false) => {
                    return Err(fail(
                        FailureKind::Failed,
                        format!("count the linked rows: {error}"),
                    ));
                }
            }
        }
        _ => None,
    };

    let (result, fired) = with_deadline(&db, deadline, || match &copy {
        Some((copy, preview)) => {
            let rows = db.execute(copy, [])? as u64;
            execute(&db, preview, limits).map(|output| (output, Some(rows)))
        }
        None => execute(&db, sql, limits).map(|output| (output, None)),
    });
    let ((columns, rows, truncated), saved_rows) = match result {
        Ok(result) => result,
        Err(_) if fired => {
            return Err(fail(
                FailureKind::Timeout,
                format!(
                    "the query ran past its {} ms limit and was interrupted",
                    limits.timeout_ms
                ),
            ));
        }
        Err(error) => return Err(fail(FailureKind::Failed, error.to_string())),
    };
    let saved = match (saved_rows, request.save) {
        (Some(count), Some(path)) => {
            let bytes = fs::metadata(path)
                .map_err(|error| {
                    fail(
                        FailureKind::Failed,
                        format!("read the saved result: {error}"),
                    )
                })?
                .len();
            if count > limits.max_saved_rows || bytes > limits.max_saved_bytes {
                return Err(fail(
                    FailureKind::TooLarge,
                    format!(
                        "the result exceeds the saved-result bound of {} rows or {} bytes, so nothing was saved; filter or aggregate it first",
                        limits.max_saved_rows, limits.max_saved_bytes
                    ),
                ));
            }
            Some(Saved { rows: count, bytes })
        }
        _ => None,
    };
    Ok(Output {
        engine,
        columns,
        rows,
        truncated,
        elapsed_ms: started.elapsed().as_millis() as u64,
        saved,
        matches,
    })
}

/// How the rows of a linked relation matched its reference.
fn count_matches(db: &Connection, relation: &str, linked: &Linked) -> duckdb::Result<Matches> {
    let (relation, on) = (identifier(relation), identifier(&linked.on));
    let line = identifier(&format!("{}source_line", sact::LINKED_PREFIX));
    let (rows, matched, unmatched, empty) = db.query_row(
        &format!(
            "SELECT count(*), count(*) FILTER (WHERE {line} IS NOT NULL),
                    count(*) FILTER (WHERE {line} IS NULL AND {on} IS NOT NULL),
                    count(*) FILTER (WHERE {on} IS NULL)
             FROM {relation}"
        ),
        [],
        |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
    )?;
    let mut statement = db.prepare(&format!(
        "SELECT DISTINCT CAST({on} AS VARCHAR) AS k FROM {relation}
         WHERE {line} IS NULL AND {on} IS NOT NULL ORDER BY k LIMIT 20"
    ))?;
    let unmatched_keys = statement
        .query_map([], |row| row.get(0))?
        .collect::<duckdb::Result<Vec<String>>>()?;
    Ok(Matches {
        rows,
        matched,
        unmatched,
        empty,
        unmatched_keys,
    })
}

/// A page of a saved result, in the order it was saved.
pub(super) fn page(path: &Path, offset: u64, limits: &Limits) -> Result<Output, Failure> {
    let started = Instant::now();
    let deadline = started + Duration::from_millis(limits.timeout_ms);
    let fail = |kind, message: String| Failure {
        kind,
        message,
        elapsed_ms: started.elapsed().as_millis() as u64,
    };
    let source = Source::Parquet(path.to_owned());
    let db = sandbox(path, &source, PAGE_RELATION, limits, &[path]).map_err(|error| {
        fail(
            FailureKind::Failed,
            format!("open the saved result: {error:#}"),
        )
    })?;
    let sql = format!(
        "SELECT * FROM {PAGE_RELATION} LIMIT {} OFFSET {offset}",
        limits.max_rows
    );
    let engine: String = db
        .query_row("SELECT version()", [], |row| row.get(0))
        .map_err(|error| fail(FailureKind::Failed, error.to_string()))?;
    match with_deadline(&db, deadline, || execute(&db, &sql, limits)) {
        (Ok((columns, rows, truncated)), _) => Ok(Output {
            engine,
            columns,
            rows,
            truncated,
            elapsed_ms: started.elapsed().as_millis() as u64,
            saved: None,
            matches: None,
        }),
        (Err(_), true) => Err(fail(
            FailureKind::Timeout,
            format!("reading the page ran past {} ms", limits.timeout_ms),
        )),
        (Err(error), false) => Err(fail(FailureKind::Failed, error.to_string())),
    }
}

fn storage_read(deadline: Instant) -> Option<std::sync::RwLockReadGuard<'static, ()>> {
    loop {
        match STORAGE.try_read() {
            Ok(guard) => return Some(guard),
            Err(std::sync::TryLockError::Poisoned(poisoned)) => return Some(poisoned.into_inner()),
            Err(std::sync::TryLockError::WouldBlock) if Instant::now() < deadline => {
                std::thread::sleep(Duration::from_millis(20));
            }
            Err(std::sync::TryLockError::WouldBlock) => return None,
        }
    }
}

/// Parses `sql` with DuckDB and applies the guard.
fn check(db: &Connection, sql: &str, relation: &str) -> Result<(), (FailureKind, String)> {
    let serialized: String = db
        .query_row("SELECT json_serialize_sql(?::VARCHAR)", [sql], |row| {
            row.get(0)
        })
        .map_err(|error| (FailureKind::Failed, format!("parse the statement: {error}")))?;
    let serialized: Value = serde_json::from_str(&serialized).map_err(|error| {
        (
            FailureKind::Failed,
            format!("read DuckDB's statement tree: {error}"),
        )
    })?;
    guard::check(&serialized, relation).map_err(|reason| {
        let kind = if serialized["error"] == Value::Bool(true)
            && serialized["error_type"] != "not implemented"
        {
            FailureKind::Invalid
        } else {
            FailureKind::Refused
        };
        (kind, reason)
    })
}

/// Runs `work` with a watchdog that interrupts `db` at `deadline`. Returns
/// the result and whether the watchdog fired.
fn with_deadline<T>(
    db: &Connection,
    deadline: Instant,
    work: impl FnOnce() -> duckdb::Result<T>,
) -> (duckdb::Result<T>, bool) {
    let interrupt = db.interrupt_handle();
    let fired = Arc::new(AtomicBool::new(false));
    let (done, finished) = mpsc::channel::<()>();
    let watchdog = {
        let fired = Arc::clone(&fired);
        let remaining = deadline.saturating_duration_since(Instant::now());
        std::thread::spawn(move || {
            if let Err(mpsc::RecvTimeoutError::Timeout) = finished.recv_timeout(remaining) {
                fired.store(true, Ordering::SeqCst);
                interrupt.interrupt();
            }
        })
    };
    let result = work();
    drop(done);
    let _ = watchdog.join();
    (result, fired.load(Ordering::SeqCst))
}

fn literal(path: &Path) -> String {
    format!("'{}'", path.display().to_string().replace('\'', "''"))
}

/// A private database that can read only `source`, as `relation`, and
/// touch only the `allowed` files.
fn sandbox(
    state: &Path,
    source: &Source,
    relation: &str,
    limits: &Limits,
    allowed: &[&Path],
) -> duckdb::Result<Connection> {
    let config = Config::default()
        .enable_autoload_extension(false)?
        .max_memory(limits.memory_limit)?
        .threads(limits.threads)?
        .with("temp_directory", "")?;
    let db = Connection::open_in_memory_with_flags(config)?;
    let attach = if source.reads_tables() {
        format!(
            "ATTACH {} AS {SOURCE} (READ_ONLY);",
            literal(&state.join(FILE_NAME))
        )
    } else {
        String::new()
    };
    let view = format!(
        "{attach}
         CREATE TEMP VIEW {} AS {};",
        identifier(relation),
        definition(source)
    );
    let allowed = if allowed.is_empty() {
        String::new()
    } else {
        format!(
            "SET allowed_paths = [{}];",
            allowed
                .iter()
                .map(|path| literal(path))
                .collect::<Vec<_>>()
                .join(", ")
        )
    };
    db.execute_batch(&format!(
        "{view}
         {allowed}
         SET enable_external_access = false;
         SET lock_configuration = true;"
    ))?;
    Ok(db)
}

/// The query that defines the relation over `source`.
fn definition(source: &Source) -> String {
    let table = |table: &str| format!("{SOURCE}.main.{}", identifier(table));
    match source {
        Source::Table(name) => format!("SELECT * FROM {}", table(name)),
        Source::Parquet(path) => format!("SELECT * FROM read_parquet({})", literal(path)),
        Source::Linked(linked) => {
            let reference = linked
                .reference_columns
                .iter()
                .map(|column| {
                    format!(
                        "k.{} AS {}",
                        identifier(column),
                        identifier(&format!("{}{column}", sact::LINKED_PREFIX))
                    )
                })
                .collect::<Vec<_>>()
                .join(", ");
            let join = format!(
                "LEFT JOIN {} AS k ON k.{} = b.{}",
                table(&linked.reference_table),
                identifier(&linked.reference_key),
                identifier(&linked.on)
            );
            match &linked.base {
                Source::Parquet(path) => format!(
                    "SELECT b.* EXCLUDE (file_row_number), b.file_row_number + 1 AS {}, {reference}
                     FROM read_parquet({}, file_row_number = true) AS b {join}
                     ORDER BY b.file_row_number",
                    identifier(sact::RESULT_ROW),
                    literal(path)
                ),
                base => format!(
                    "SELECT b.*, {reference} FROM ({}) AS b {join}",
                    definition(base)
                ),
            }
        }
    }
}

type Rows = (Vec<Column>, Vec<Vec<Value>>, Option<&'static str>);

fn execute(db: &Connection, sql: &str, limits: &Limits) -> duckdb::Result<Rows> {
    let mut statement = db.prepare(sql)?;
    let batches = statement.query_arrow([])?;
    let schema = batches.get_schema();
    let columns = schema
        .fields()
        .iter()
        .map(|field| Column {
            name: field.name().clone(),
            sql_type: sql_type(field.data_type()),
        })
        .collect();
    let mut rows = Vec::new();
    let mut bytes = 0;
    let options = FormatOptions::default();
    for batch in batches {
        let formatters = batch
            .columns()
            .iter()
            .map(|array| ArrayFormatter::try_new(array.as_ref(), &options))
            .collect::<Result<Vec<_>, _>>()
            .map_err(|error| duckdb::Error::ToSqlConversionFailure(Box::new(error)))?;
        for index in 0..batch.num_rows() {
            if rows.len() == limits.max_rows {
                return Ok((columns, rows, Some("max_rows")));
            }
            let row = batch
                .columns()
                .iter()
                .zip(&formatters)
                .map(|(array, formatter)| {
                    if array.is_null(index) {
                        Value::Null
                    } else {
                        json_value(array.data_type(), formatter.value(index).to_string())
                    }
                })
                .collect::<Vec<_>>();
            bytes += serde_json::to_string(&row).map_or(0, |text| text.len());
            if bytes > limits.max_result_bytes {
                return Ok((columns, rows, Some("max_result_bytes")));
            }
            rows.push(row);
        }
    }
    Ok((columns, rows, None))
}

/// Numbers that JSON represents exactly stay numbers. Everything else keeps
/// DuckDB's text, so a DECIMAL sum is never rounded.
fn json_value(data_type: &DataType, text: String) -> Value {
    match data_type {
        DataType::Boolean => Value::Bool(text == "true"),
        DataType::Int8 | DataType::Int16 | DataType::Int32 | DataType::Int64 => text
            .parse::<i64>()
            .map_or(Value::String(text), |value| Value::Number(value.into())),
        DataType::UInt8 | DataType::UInt16 | DataType::UInt32 | DataType::UInt64 => text
            .parse::<u64>()
            .map_or(Value::String(text), |value| Value::Number(value.into())),
        DataType::Float32 | DataType::Float64 => text
            .parse::<f64>()
            .ok()
            .and_then(Number::from_f64)
            .map_or(Value::String(text), Value::Number),
        _ => Value::String(text),
    }
}

/// DuckDB's name for the type its Arrow export produced. HUGEINT arrives
/// as DECIMAL(38,0).
fn sql_type(data_type: &DataType) -> String {
    match data_type {
        DataType::Boolean => "BOOLEAN".into(),
        DataType::Int8 => "TINYINT".into(),
        DataType::Int16 => "SMALLINT".into(),
        DataType::Int32 => "INTEGER".into(),
        DataType::Int64 => "BIGINT".into(),
        DataType::UInt8 => "UTINYINT".into(),
        DataType::UInt16 => "USMALLINT".into(),
        DataType::UInt32 => "UINTEGER".into(),
        DataType::UInt64 => "UBIGINT".into(),
        DataType::Float32 => "FLOAT".into(),
        DataType::Float64 => "DOUBLE".into(),
        DataType::Decimal128(precision, scale) => format!("DECIMAL({precision},{scale})"),
        DataType::Utf8 | DataType::LargeUtf8 | DataType::Utf8View => "VARCHAR".into(),
        DataType::Date32 | DataType::Date64 => "DATE".into(),
        DataType::Timestamp(..) => "TIMESTAMP".into(),
        other => other.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analytical::query::installed;

    fn state() -> tempfile::TempDir {
        let directory = tempfile::tempdir().unwrap();
        let db = Connection::open(directory.path().join(FILE_NAME)).unwrap();
        db.execute_batch(
            "CREATE TABLE t_r1 (source_line BIGINT, NAME VARCHAR, AMT DECIMAL(14,2), DT DATE);
             INSERT INTO t_r1 VALUES (1, 'A', 0.10, DATE '2025-01-02'), (2, 'A', 0.10, NULL),
                                     (3, 'B', 0.10, DATE '2025-03-04'), (4, NULL, -5.25, NULL);
             CREATE TABLE secret_r2 AS SELECT 42 AS x;
             CREATE TABLE ref_r3 (source_line BIGINT, KEY VARCHAR, LABEL VARCHAR);
             INSERT INTO ref_r3 VALUES (1, 'A', 'Alpha'), (2, 'B', 'Alpha'), (3, 'C', 'Gamma');",
        )
        .unwrap();
        directory
    }

    fn limits() -> Limits {
        Limits::new(Duration::from_secs(10), 100)
    }

    fn table() -> Source {
        Source::Table("t_r1".to_owned())
    }

    fn run_on(
        state: &Path,
        source: &Source,
        sql: &str,
        limits: &Limits,
        save: Option<&Path>,
    ) -> Result<Output, Failure> {
        installed().get("duckdb").unwrap().run(&Request {
            state,
            source,
            relation: "dataset",
            sql,
            limits,
            save,
        })
    }

    fn query(state: &Path, sql: &str) -> Result<Output, Failure> {
        run_on(state, &table(), sql, &limits(), None)
    }

    #[test]
    fn analytical_sql_runs_with_exact_values() {
        let state = state();
        let output = query(
            state.path(),
            "SELECT NAME, count(*) AS records, sum(AMT) AS total FROM dataset
             WHERE NAME IS NOT NULL GROUP BY NAME ORDER BY records DESC, NAME LIMIT 10;",
        )
        .unwrap();
        assert_eq!(
            output
                .columns
                .iter()
                .map(|column| (column.name.as_str(), column.sql_type.as_str()))
                .collect::<Vec<_>>(),
            [
                ("NAME", "VARCHAR"),
                ("records", "BIGINT"),
                ("total", "DECIMAL(38,2)")
            ]
        );
        assert_eq!(
            output.rows,
            [
                vec![Value::from("A"), Value::from(2), Value::from("0.20")],
                vec![Value::from("B"), Value::from(1), Value::from("0.10")],
            ]
        );
        assert_eq!(output.truncated, None);
        assert_eq!(output.engine, "v1.5.3");
    }

    /// The grammar the descriptor advertises runs. Each statement stays
    /// inside the relation.
    #[test]
    fn the_advertised_grammar_runs() {
        let state = state();
        for sql in [
            "SELECT * FROM dataset",
            "FROM dataset SELECT NAME, row_number() OVER (PARTITION BY NAME ORDER BY DT) AS rn QUALIFY rn = 1",
            "FROM dataset LIMIT 2",
            "WITH named AS (SELECT * FROM dataset WHERE NAME IS NOT NULL), totals AS (SELECT NAME, sum(AMT) s FROM named GROUP BY NAME) SELECT * FROM totals ORDER BY s DESC",
            "WITH RECURSIVE r(n) AS (SELECT 1 UNION ALL SELECT n + 1 FROM r WHERE n < 3) SELECT count(*) FROM r",
            "WITH m AS MATERIALIZED (SELECT * FROM dataset) SELECT count(*) FROM m",
            "SELECT DISTINCT NAME FROM dataset d WHERE EXISTS (SELECT 1 FROM dataset e WHERE e.NAME = d.NAME AND e.AMT > 0)",
            "SELECT d.NAME FROM dataset d LEFT JOIN (SELECT NAME, max(AMT) m FROM dataset GROUP BY NAME) e USING (NAME)",
            "SELECT * FROM dataset a ASOF JOIN dataset b ON a.NAME = b.NAME AND a.source_line >= b.source_line",
            "SELECT * FROM dataset a POSITIONAL JOIN dataset b",
            "SELECT * FROM dataset a ANTI JOIN dataset b ON a.source_line = b.source_line + 1",
            "SELECT NAME FROM dataset UNION ALL BY NAME SELECT NAME FROM dataset EXCEPT SELECT 'B'",
            "SELECT strftime(DT, '%Y') AS y, count(*) FROM dataset GROUP BY ALL ORDER BY ALL",
            "SELECT NAME, count(*) FROM dataset GROUP BY GROUPING SETS ((NAME), ())",
            "SELECT NAME, DT IS NULL, count(*) FROM dataset GROUP BY CUBE (NAME, DT IS NULL)",
            "SELECT count(*) FILTER (WHERE AMT > 0) AS positive, sum(AMT) FILTER (WHERE NAME = 'A') AS a FROM dataset",
            "SELECT * FROM (VALUES (1), (2)) v(x), dataset LIMIT 1 OFFSET 1",
            "SELECT * FROM dataset USING SAMPLE 50%",
            "SELECT AMT::DECIMAL(10,1), [1, 2]::INTEGER[], {'a': NAME}::STRUCT(a VARCHAR), CAST(NAME AS VARCHAR(3)) FROM dataset",
            "SELECT list_transform([1, 2, 3], x -> x * 2), regexp_extract(NAME, '([A-Z])', 1) FROM dataset",
            "SELECT * EXCLUDE (DT) REPLACE (AMT * 2 AS AMT) FROM dataset",
            "SELECT COLUMNS('^A') FROM dataset",
            "UNPIVOT (SELECT source_line, AMT::DOUBLE AS amt, source_line::DOUBLE AS line FROM dataset) ON amt, line INTO NAME k VALUE v",
            "SELECT d.NAME, u.x FROM dataset d, unnest([1, 2]) AS u(x)",
            "SELECT * FROM generate_series(1, 3)",
            "SELECT * FROM range(3) r, dataset",
            "SELECT arg_max(NAME, AMT), quantile_cont(AMT, 0.5), histogram(NAME) FROM dataset",
            "SELECT 1",
        ] {
            assert!(
                query(state.path(), sql).is_ok(),
                "{sql}: {:?}",
                query(state.path(), sql)
            );
        }
    }

    #[test]
    fn statements_outside_the_source_are_refused() {
        let state = state();
        let path = state.path().join(FILE_NAME).display().to_string();
        for (sql, reason) in [
            (
                "SELECT * FROM secret_r2",
                "secret_r2 is not the selected source",
            ),
            ("SELECT * FROM t_r1", "t_r1 is not the selected source"),
            (
                "SELECT * FROM grundyoke_source.main.secret_r2",
                "outside the selected source",
            ),
            (
                "SELECT * FROM grundyoke_source.secret_r2",
                "outside the selected source",
            ),
            ("SELECT * FROM main.dataset", "outside the selected source"),
            (
                "SELECT * FROM information_schema.tables",
                "outside the selected source",
            ),
            ("SELECT * FROM sqlite_master", "not the selected source"),
            ("SELECT * FROM duckdb_tables()", "duckdb_tables is not"),
            (
                "SELECT * FROM query('SELECT * FROM grundyoke_source.secret_r2')",
                "query is not",
            ),
            (
                &format!("SELECT * FROM read_csv('{path}')"),
                "read_csv is not",
            ),
            (
                &format!("SELECT * FROM read_parquet('{path}')"),
                "read_parquet is not",
            ),
            (
                &format!("SELECT * FROM '{path}'"),
                "is not the selected source",
            ),
            (
                "SELECT * FROM unnest((SELECT list(x) FROM secret_r2))",
                "secret_r2 is not",
            ),
            ("DESCRIBE dataset", "DESCRIBE and SUMMARIZE"),
            ("SUMMARIZE dataset", "DESCRIBE and SUMMARIZE"),
            ("PIVOT dataset ON NAME USING sum(AMT)", "FILTER"),
            (
                "SELECT 1; SELECT * FROM grundyoke_source.secret_r2",
                "exactly one query",
            ),
            (
                "SET enable_external_access = true; SELECT 1",
                "only a read-only query",
            ),
            ("DROP VIEW dataset", "only a read-only query"),
            ("ATTACH 'x.duckdb' AS x", "only a read-only query"),
            ("COPY (SELECT 1) TO 'out.csv'", "only a read-only query"),
            ("INSTALL httpfs", "only a read-only query"),
            // A CTE is not visible to an earlier sibling or outside its subquery.
            (
                "WITH a AS (SELECT * FROM secret_r2), secret_r2 AS (SELECT 1) SELECT * FROM a",
                "secret_r2 is not",
            ),
            (
                "SELECT * FROM (WITH s AS (SELECT 1) SELECT * FROM s) q, s",
                "s is not",
            ),
            (
                "WITH secret_r2 AS (SELECT * FROM secret_r2) SELECT * FROM secret_r2",
                "secret_r2 is not",
            ),
        ] {
            let failure = query(state.path(), sql).expect_err(sql);
            assert_eq!(
                failure.kind,
                FailureKind::Refused,
                "{sql}: {}",
                failure.message
            );
            assert!(
                failure.message.contains(reason),
                "{sql}: {}",
                failure.message
            );
        }
        let invalid = query(state.path(), "SELEC 1").unwrap_err();
        assert_eq!(invalid.kind, FailureKind::Invalid);
        assert_eq!(
            query(state.path(), " ; ").unwrap_err().kind,
            FailureKind::Invalid
        );
    }

    #[test]
    fn the_sandbox_blocks_external_access_without_the_guard() {
        let state = state();
        let allowed = state.path().join("allowed.parquet");
        let db = sandbox(state.path(), &table(), "dataset", &limits(), &[&allowed]).unwrap();
        let path = state.path().join(FILE_NAME).display().to_string();
        let other = state.path().join("other.duckdb").display().to_string();
        Connection::open(&other).unwrap();
        // The already attached file stays attachable; the guard refuses ATTACH.
        for sql in [
            format!("SELECT * FROM read_csv('{path}')"),
            "SET enable_external_access = true".to_owned(),
            "SET allowed_paths = ['/']".to_owned(),
            "LOAD httpfs".to_owned(),
            format!("ATTACH '{other}' AS other (READ_ONLY)"),
            format!("COPY (SELECT 1) TO '{other}.csv'"),
            "SELECT * FROM read_csv('/etc/passwd')".to_owned(),
        ] {
            assert!(db.execute_batch(&sql).is_err(), "{sql} was allowed");
        }
        // Only the allowed path can be written.
        db.execute_batch(&format!(
            "COPY (SELECT 1 AS x) TO {} (FORMAT parquet)",
            literal(&allowed)
        ))
        .unwrap();
        let count: i64 = db
            .query_row("SELECT count(*) FROM dataset", [], |row| row.get(0))
            .unwrap();
        assert_eq!(count, 4);
    }

    #[test]
    fn a_saved_result_keeps_every_row_in_order_and_reads_back() {
        let state = state();
        let saved = state.path().join("result.parquet");
        let output = run_on(
            state.path(),
            &table(),
            "SELECT source_line, NAME, AMT FROM dataset ORDER BY AMT, source_line DESC -- trailing comment",
            &Limits::new(Duration::from_secs(10), 2),
            Some(&saved),
        )
        .unwrap();
        let kept = output.saved.as_ref().unwrap();
        assert_eq!(kept.rows, 4);
        assert!(kept.bytes > 0 && kept.bytes == fs::metadata(&saved).unwrap().len());
        // The response is the first rows of the saved file.
        assert_eq!(output.truncated, Some("max_rows"));
        assert_eq!(
            output.rows,
            [
                vec![Value::from(4), Value::Null, Value::from("-5.25")],
                vec![Value::from(3), Value::from("B"), Value::from("0.10")],
            ]
        );

        // The saved file is a source like a revision, and pages in order.
        let parquet = Source::Parquet(saved.clone());
        let narrowed = run_on(
            state.path(),
            &parquet,
            "SELECT NAME, sum(AMT) AS total FROM dataset WHERE NAME IS NOT NULL GROUP BY ALL ORDER BY ALL",
            &limits(),
            None,
        )
        .unwrap();
        assert_eq!(
            narrowed.rows,
            [
                vec![Value::from("A"), Value::from("0.20")],
                vec![Value::from("B"), Value::from("0.10")],
            ]
        );
        let lines = page(&saved, 1, &Limits::new(Duration::from_secs(10), 2)).unwrap();
        assert_eq!(
            lines
                .rows
                .iter()
                .map(|row| row[0].clone())
                .collect::<Vec<_>>(),
            [Value::from(3), Value::from(2)]
        );
        assert_eq!(lines.columns[2].sql_type, "DECIMAL(14,2)");

        // A saved file reads nothing else.
        let failure = run_on(
            state.path(),
            &parquet,
            "SELECT * FROM secret_r2",
            &limits(),
            None,
        )
        .unwrap_err();
        assert_eq!(failure.kind, FailureKind::Refused);
    }

    fn linked(base: Source, on: &str) -> Source {
        Source::Linked(Box::new(Linked {
            base,
            on: on.to_owned(),
            reference_table: "ref_r3".to_owned(),
            reference_key: "KEY".to_owned(),
            reference_columns: vec!["source_line".into(), "KEY".into(), "LABEL".into()],
        }))
    }

    #[test]
    fn a_linked_revision_is_every_row_with_its_reference_columns() {
        let state = state();
        let source = linked(table(), "NAME");
        let output = run_on(
            state.path(),
            &source,
            "SELECT source_line, NAME, ref_LABEL, ref_source_line FROM dataset ORDER BY source_line",
            &limits(),
            None,
        )
        .unwrap();
        assert_eq!(
            output.rows,
            [
                vec![1.into(), "A".into(), "Alpha".into(), 1.into()],
                vec![2.into(), "A".into(), "Alpha".into(), 1.into()],
                vec![3.into(), "B".into(), "Alpha".into(), 2.into()],
                vec![4.into(), Value::Null, Value::Null, Value::Null],
            ]
        );
        // A linked revision's counts are the link's recorded counts.
        assert!(output.matches.is_none());
        // The reference table is still not a relation the statement may name.
        for sql in [
            "SELECT * FROM ref_r3",
            "SELECT * FROM grundyoke_source.main.ref_r3",
        ] {
            let failure = run_on(state.path(), &source, sql, &limits(), None).unwrap_err();
            assert_eq!(failure.kind, FailureKind::Refused, "{sql}");
        }
    }

    #[test]
    fn a_linked_result_keeps_its_rows_order_and_unmatched_keys() {
        let state = state();
        let saved = state.path().join("pairs.parquet");
        run_on(
            state.path(),
            &table(),
            "SELECT * FROM (VALUES ('B', 1), ('Z', 7), ('A', 2), (NULL, 1)) AS v(who, n)",
            &limits(),
            Some(&saved),
        )
        .unwrap();
        let source = linked(Source::Parquet(saved.clone()), "who");
        let labels = state.path().join("labels.parquet");
        let output = run_on(
            state.path(),
            &source,
            "SELECT result_row, who, n, ref_LABEL,
                    coalesce(ref_LABEL || ' (' || who || ')', who || ' (unmatched)') AS label
             FROM dataset ORDER BY result_row",
            &limits(),
            Some(&labels),
        )
        .unwrap();
        assert_eq!(output.saved.as_ref().unwrap().rows, 4);
        assert_eq!(
            output.rows,
            [
                vec![
                    1.into(),
                    "B".into(),
                    1.into(),
                    "Alpha".into(),
                    "Alpha (B)".into()
                ],
                vec![
                    2.into(),
                    "Z".into(),
                    7.into(),
                    Value::Null,
                    "Z (unmatched)".into()
                ],
                vec![
                    3.into(),
                    "A".into(),
                    2.into(),
                    "Alpha".into(),
                    "Alpha (A)".into()
                ],
                vec![4.into(), Value::Null, 1.into(), Value::Null, Value::Null],
            ]
        );
        let matches = output.matches.unwrap();
        assert_eq!(
            (
                matches.rows,
                matches.matched,
                matches.unmatched,
                matches.empty
            ),
            (4, 2, 1, 1)
        );
        assert_eq!(matches.unmatched_keys, ["Z"]);

        // Without ORDER BY the relation is still in saved order.
        let plain = run_on(
            state.path(),
            &source,
            "SELECT who FROM dataset",
            &limits(),
            None,
        )
        .unwrap();
        assert_eq!(
            plain.rows,
            [
                vec!["B".into()],
                vec!["Z".into()],
                vec!["A".into()],
                vec![Value::Null]
            ]
        );
    }

    #[test]
    fn a_result_over_the_saved_bound_is_not_kept() {
        let state = state();
        let saved = state.path().join("result.parquet");
        let mut small = limits();
        small.max_saved_rows = 3;
        let failure = run_on(
            state.path(),
            &table(),
            "SELECT * FROM dataset",
            &small,
            Some(&saved),
        )
        .unwrap_err();
        assert_eq!(failure.kind, FailureKind::TooLarge, "{}", failure.message);
        assert!(!saved.exists());
        // A failure of any kind leaves no file.
        let failure = run_on(
            state.path(),
            &table(),
            "SELECT * FROM dataset WHERE NAME::INTEGER > 0",
            &limits(),
            Some(&saved),
        )
        .unwrap_err();
        assert_eq!(failure.kind, FailureKind::Failed, "{}", failure.message);
        assert!(!saved.exists());
        // A statement that would break out of the COPY wrapper is refused.
        for sql in [
            "SELECT 1) TO '/tmp/x.csv' (FORMAT csv); SELECT (1",
            "SELECT 1 /* unclosed",
        ] {
            let failure = run_on(state.path(), &table(), sql, &limits(), Some(&saved)).unwrap_err();
            assert_ne!(failure.kind, FailureKind::TooLarge, "{sql}");
            assert!(!saved.exists());
        }
    }

    #[test]
    fn rows_bytes_time_and_storage_are_bounded() {
        let state = state();
        let few = run_on(
            state.path(),
            &table(),
            "SELECT * FROM dataset ORDER BY source_line",
            &Limits::new(Duration::from_secs(10), 2),
            None,
        )
        .unwrap();
        assert_eq!((few.rows.len(), few.truncated), (2, Some("max_rows")));
        let mut small = limits();
        small.max_result_bytes = 40;
        let bytes = run_on(
            state.path(),
            &table(),
            "SELECT * FROM dataset",
            &small,
            None,
        )
        .unwrap();
        assert_eq!(bytes.truncated, Some("max_result_bytes"));
        assert!(bytes.rows.len() < 4);

        let started = Instant::now();
        let slow = run_on(
            state.path(),
            &table(),
            &format!(
                "SELECT count(*) FROM {}",
                (0..18)
                    .map(|i| format!("dataset d{i}"))
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
            &Limits::new(Duration::from_millis(300), 10),
            None,
        )
        .unwrap_err();
        assert_eq!(slow.kind, FailureKind::Timeout, "{}", slow.message);
        assert!(started.elapsed() < Duration::from_secs(5));

        let writing = STORAGE.write().unwrap();
        let busy = run_on(
            state.path(),
            &table(),
            "SELECT 1",
            &Limits::new(Duration::from_millis(100), 10),
            None,
        )
        .unwrap_err();
        drop(writing);
        assert_eq!(busy.kind, FailureKind::StorageBusy);
    }
}
