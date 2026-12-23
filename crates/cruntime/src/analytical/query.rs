//! Pluggable, read-only query execution over Grundyoke's analytical storage.
//!
//! A [`QueryExecutor`] implements one query dialect. It advertises a
//! [`DialectDescriptor`] that names the dialect, the storage it reads, and a
//! summary of its grammar. CPM lists the descriptors in `dataset_catalog`
//! and in the `dataset_query` contract, so a caller such as Wallace chooses
//! how to query among what is installed. Policy still decides which
//! dialects may run.
//!
//! CPM has already resolved and authorized the [`Source`] when it calls
//! [`QueryExecutor::run`]. A [`Linked`] source is still one relation: the
//! executor defines the join from CPM's resolved names, and the statement
//! sees only the result. The executor alone confines the statement to that
//! source: it must refuse anything that reaches other tables, files, the
//! network, or settings, enforce the [`Limits`], stop at the deadline, and
//! return exact values. When the request asks to save, it writes the whole
//! result to the given Parquet path within the saved-result bounds in
//! [`Limits`], or fails without leaving a file. For a linked saved result it
//! also reports [`Matches`].
//!
//! [`installed`] is the registry for this build. Executors are compiled in;
//! one that runs out of process would be registered here the same way,
//! behind an adapter that implements the trait.
//!
//! Saved results are Parquet whatever dialect produced them, so [`page`]
//! reads them without a dialect.

use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::Duration;

use sact::DialectDescriptor;
use serde::Serialize;
use serde_json::Value;

/// Bound on DuckDB's own memory for one query.
pub const MEMORY_LIMIT: &str = "1GB";
/// Worker threads for one query.
pub const THREADS: i64 = 4;
/// Bound on the JSON text of the rows one response returns. Responses are
/// read by models with small context windows, so this is a view, not the
/// data: a larger result is saved and paged.
pub const MAX_RESULT_BYTES: usize = 32 * 1024;

#[derive(Debug, Clone, Serialize)]
pub struct Limits {
    pub timeout_ms: u64,
    /// Rows returned in the response. A saved result keeps every row.
    pub max_rows: usize,
    pub max_result_bytes: usize,
    pub memory_limit: &'static str,
    pub threads: i64,
    /// Bounds on a saved result. A result over either is not kept.
    pub max_saved_rows: u64,
    pub max_saved_bytes: u64,
}

impl Limits {
    pub fn new(timeout: Duration, max_rows: usize) -> Self {
        Self {
            timeout_ms: timeout.as_millis() as u64,
            max_rows,
            max_result_bytes: MAX_RESULT_BYTES,
            memory_limit: MEMORY_LIMIT,
            threads: THREADS,
            max_saved_rows: sact::MAX_SAVED_RESULT_ROWS,
            max_saved_bytes: sact::MAX_SAVED_RESULT_BYTES,
        }
    }
}

/// What the statement's relation reads.
#[derive(Debug, Clone)]
pub enum Source {
    /// A published revision's table in `datasets.duckdb`.
    Table(String),
    /// A saved result's Parquet file in the artifact store.
    Parquet(PathBuf),
    /// A table or result left-joined through a recorded link to the
    /// reference revision's table. See [`Linked`].
    Linked(Box<Linked>),
}

/// A source joined through a validated many-to-one link (decision 0019).
///
/// CPM resolves every name here from its records; the caller supplies
/// none of them. The relation holds every row of `base`, unchanged, then
/// each of `reference_columns` as `ref_<name>` ([`sact::LINKED_PREFIX`]),
/// null where the key has no match. A Parquet base also gains
/// [`sact::RESULT_ROW`], its 1-based saved position, and the relation is in
/// that order. The link guarantees `reference_key` is unique in the
/// reference table, so the join never adds rows.
#[derive(Debug, Clone)]
pub struct Linked {
    /// A [`Source::Table`] or [`Source::Parquet`].
    pub base: Source,
    /// The base column holding the link's left-field values.
    pub on: String,
    pub reference_table: String,
    pub reference_key: String,
    /// The reference table's columns, including `source_line`.
    pub reference_columns: Vec<String>,
}

impl Source {
    /// The storage name executors list in [`DialectDescriptor::reads`].
    /// A linked source reports its base's storage; see [`Source::engines`].
    pub fn engine(&self) -> &'static str {
        match self {
            Self::Table(_) => "duckdb",
            Self::Parquet(_) => "parquet",
            Self::Linked(linked) => linked.base.engine(),
        }
    }

    /// Every storage the source reads. An executor must read all of them.
    pub fn engines(&self) -> Vec<&'static str> {
        match self {
            Self::Linked(linked) => {
                let mut engines = linked.base.engines();
                if !engines.contains(&"duckdb") {
                    engines.push("duckdb");
                }
                engines
            }
            _ => vec![self.engine()],
        }
    }

    /// The Parquet file the source reads, if any.
    pub fn parquet(&self) -> Option<&Path> {
        match self {
            Self::Parquet(path) => Some(path),
            Self::Linked(linked) => linked.base.parquet(),
            Self::Table(_) => None,
        }
    }

    /// Whether the source reads `datasets.duckdb`.
    pub fn reads_tables(&self) -> bool {
        matches!(self, Self::Table(_) | Self::Linked(_))
    }
}

/// How the rows of a linked saved result matched the reference, counted
/// over the whole relation before the statement runs. A linked revision's
/// counts are the link's recorded counts, so they are not recounted.
#[derive(Debug, Clone, Serialize)]
pub struct Matches {
    pub rows: u64,
    pub matched: u64,
    /// Rows whose key is present but not in the reference.
    pub unmatched: u64,
    /// Rows whose key is null.
    pub empty: u64,
    /// Up to 20 distinct unmatched keys, as text.
    pub unmatched_keys: Vec<String>,
}

pub struct Request<'a> {
    pub state: &'a Path,
    pub source: &'a Source,
    /// The name the statement reads the source as.
    pub relation: &'a str,
    pub sql: &'a str,
    pub limits: &'a Limits,
    /// Write the whole result to this Parquet file. The caller retains it.
    pub save: Option<&'a Path>,
}

#[derive(Debug, Serialize)]
pub struct Column {
    pub name: String,
    pub sql_type: String,
}

#[derive(Debug, Serialize)]
pub struct Saved {
    pub rows: u64,
    pub bytes: u64,
}

#[derive(Debug, Serialize)]
pub struct Output {
    pub engine: String,
    pub columns: Vec<Column>,
    pub rows: Vec<Vec<Value>>,
    /// Why fewer rows were returned than the statement produced, if so.
    pub truncated: Option<&'static str>,
    pub elapsed_ms: u64,
    /// The whole result written to the request's save path.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub saved: Option<Saved>,
    /// For a linked saved result, how its rows matched the reference.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub matches: Option<Matches>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum FailureKind {
    /// The statement reaches outside its source or is not a single
    /// read-only query. CPM records the attempt as denied.
    Refused,
    /// The executor could not parse or bind the statement.
    Invalid,
    /// The deadline passed and the statement was interrupted.
    Timeout,
    /// A publication held the analytical database for the whole deadline.
    StorageBusy,
    /// A result to save exceeded the saved-result bounds; nothing was kept.
    TooLarge,
    /// The executor failed while running the statement.
    Failed,
}

#[derive(Debug, Serialize)]
pub struct Failure {
    pub kind: FailureKind,
    pub message: String,
    pub elapsed_ms: u64,
}

/// One query dialect. See the module documentation for what an executor
/// must guarantee.
pub trait QueryExecutor: Send + Sync {
    fn descriptor(&self) -> &DialectDescriptor;
    fn run(&self, request: &Request<'_>) -> Result<Output, Failure>;
}

/// The installed executors, by dialect name.
pub struct Executors {
    executors: Vec<Box<dyn QueryExecutor>>,
}

impl Executors {
    pub fn new(executors: Vec<Box<dyn QueryExecutor>>) -> Self {
        Self { executors }
    }

    pub fn get(&self, dialect: &str) -> Option<&dyn QueryExecutor> {
        self.executors
            .iter()
            .find(|executor| executor.descriptor().name == dialect)
            .map(Box::as_ref)
    }

    pub fn descriptors(&self) -> Vec<DialectDescriptor> {
        self.executors
            .iter()
            .map(|executor| executor.descriptor().clone())
            .collect()
    }

    pub fn dialects(&self) -> Vec<String> {
        self.executors
            .iter()
            .map(|executor| executor.descriptor().name.clone())
            .collect()
    }

    /// Dialects whose executor reads `engine`.
    pub fn reading(&self, engine: &str) -> Vec<String> {
        self.executors
            .iter()
            .map(|executor| executor.descriptor())
            .filter(|descriptor| descriptor.reads.iter().any(|read| read == engine))
            .map(|descriptor| descriptor.name.clone())
            .collect()
    }
}

/// The executors this build provides.
pub fn installed() -> &'static Executors {
    static INSTALLED: OnceLock<Executors> = OnceLock::new();
    INSTALLED.get_or_init(|| Executors::new(vec![Box::new(super::duckdb_executor::DuckDb::new())]))
}

/// A page of a saved result, in its saved order.
pub fn page(path: &Path, offset: u64, limits: &Limits) -> Result<Output, Failure> {
    super::duckdb_executor::page(path, offset, limits)
}
