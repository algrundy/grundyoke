//! Read-only queries over one published dataset revision, and the bounded
//! views of CPM's run records.
//!
//! A query names one source, a published revision or a saved result, and one
//! statement in a dialect an installed executor advertises. The statement
//! reads the source through the stable relation [`QUERY_RELATION`], whatever
//! its physical table or file is called, so the columns `dataset_catalog`
//! documents for a source are the columns a query sees.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// The relation a query statement reads. It is the selected revision or
/// result, joined to a link's reference revision when a link is given, and
/// nothing else.
pub const QUERY_RELATION: &str = "dataset";

/// Prefix of the reference revision's columns in a linked relation.
pub const LINKED_PREFIX: &str = "ref_";
/// A linked result's 1-based position in saved order.
pub const RESULT_ROW: &str = "result_row";

pub const DEFAULT_QUERY_ROWS: u32 = 100;
/// Rows returned with a saved result unless the caller asks for more: the
/// whole result is already kept, so the response is a preview.
pub const DEFAULT_SAVE_PREVIEW_ROWS: u32 = 10;
pub const MAX_QUERY_ROWS: u32 = 1000;
pub const DEFAULT_QUERY_TIMEOUT_SECONDS: u32 = 30;
pub const MAX_QUERY_TIMEOUT_SECONDS: u32 = 120;
pub const MAX_QUERY_SQL_BYTES: usize = 16 * 1024;

/// Bound on the rows of one saved result. A larger result fails rather
/// than being saved in part.
pub const MAX_SAVED_RESULT_ROWS: u64 = 5_000_000;
/// Bound on the Parquet bytes of one saved result.
pub const MAX_SAVED_RESULT_BYTES: u64 = 512 * 1024 * 1024;
pub const DEFAULT_RESULT_PAGE: u32 = 100;
pub const MAX_RESULT_PAGE: u32 = 1000;
pub const MAX_LABEL_CHARS: usize = 200;

/// What a query executor advertises: the dialect name a caller passes,
/// the storage it can read, and a summary of its grammar. Executors live in
/// `cruntime`; CPM lists their descriptors in `dataset_catalog` and in the
/// `dataset_query` contract, so a caller chooses among what is installed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct DialectDescriptor {
    /// The value of `dataset_query`'s `dialect` argument, such as `duckdb`.
    pub name: String,
    /// The language family, such as `sql`.
    pub language: String,
    /// Storage the executor reads: `duckdb` tables (published revisions)
    /// and `parquet` files (saved results).
    pub reads: Vec<String>,
    /// What a statement may contain, for the caller choosing how to query.
    pub grammar: String,
}

/// The dialect used when a call names none.
pub const DEFAULT_DIALECT: &str = "duckdb";

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DatasetQueryArgs {
    /// Revision ID from dataset_catalog. Give revision or result, not both.
    pub revision: Option<i64>,
    /// Saved result ID from dataset_catalog or an earlier dataset_query with save. The statement reads it as the relation `dataset`.
    pub result: Option<i64>,
    /// A recorded link ID (dataset_catalog lists links). The relation `dataset` then holds every row of the revision or result, left-joined to the link's reference revision, whose columns appear prefixed `ref_` (null where a key has no match). A revision must be the link's left revision; a result must derive from it.
    pub link: Option<i64>,
    /// With result and link: the result column holding the link's left-field values. Defaults to the left field's name.
    pub on: Option<String>,
    /// One read-only statement over the relation `dataset`, in the chosen dialect. Give sql or saved_query, not both.
    pub sql: Option<String>,
    /// Name of a saved query (query_save) to run instead of sql. Its latest version runs in its recorded dialect.
    pub saved_query: Option<String>,
    /// Query dialect, one of those dataset_catalog lists. Defaults to duckdb.
    pub dialect: Option<String>,
    /// Rows shown in this response only. Defaults to 100, or 10 with save; maximum 1000. It never limits what save keeps, so do not add a LIMIT to bound a save.
    pub max_rows: Option<u32>,
    /// Seconds before the query is interrupted. Defaults to 30, maximum 120.
    pub timeout_seconds: Option<u32>,
    /// Keep every row of the result (up to 5,000,000) as a saved result. The response then shows a short preview and the result ID; query the saved result with dataset_query result, page it with result_page, or let the human browse it.
    #[serde(default)]
    pub save: bool,
    /// A short label for the saved result.
    pub label: Option<String>,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct QuerySaveArgs {
    /// ID of a completed dataset_query attempt whose statement to save.
    pub attempt: i64,
    /// Name to save it under. Saving a name again adds a new version.
    pub name: String,
    /// What the query answers.
    pub description: Option<String>,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ResultPageArgs {
    /// Saved result ID.
    pub result: i64,
    /// Rows to skip, in the saved order. Defaults to 0.
    pub offset: Option<u64>,
    /// Rows to return. Defaults to 100, maximum 1000.
    pub limit: Option<u32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum RunStatus {
    Running,
    Completed,
    Failed,
    Cancelled,
    Interrupted,
}

impl RunStatus {
    pub fn name(self) -> &'static str {
        match self {
            Self::Running => "running",
            Self::Completed => "completed",
            Self::Failed => "failed",
            Self::Cancelled => "cancelled",
            Self::Interrupted => "interrupted",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum RunActor {
    Human,
    Wallace,
    McpClient,
}

impl RunActor {
    pub fn name(self) -> &'static str {
        match self {
            Self::Human => "human",
            Self::Wallace => "wallace",
            Self::McpClient => "mcp_client",
        }
    }
}

pub const DEFAULT_RUN_LIST: u32 = 10;
pub const MAX_RUN_LIST: u32 = 50;

#[derive(Default, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RunListArgs {
    /// Only runs with this status, such as running.
    pub status: Option<RunStatus>,
    /// Only runs started by this actor.
    pub actor: Option<RunActor>,
    /// Only prompt runs of this thread.
    pub thread: Option<i64>,
    /// Only runs with an ID below this one, to page older runs.
    pub before: Option<i64>,
    /// Runs to return, newest first. Defaults to 10, maximum 50.
    pub limit: Option<u32>,
}

pub const DEFAULT_RUN_ATTEMPTS: u32 = 25;
pub const MAX_RUN_ATTEMPTS: u32 = 100;

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RunInspectArgs {
    /// Run ID.
    pub run: i64,
    /// Attempts to skip, in the order they were recorded. Defaults to 0.
    pub attempt_offset: Option<u32>,
    /// Attempts to return. Defaults to 25, maximum 100.
    pub attempt_limit: Option<u32>,
    /// Read the whole recorded output of this one attempt of the run, in
    /// parts.
    pub attempt: Option<i64>,
    /// Character to start that part at. Use next_offset to continue.
    pub output_offset: Option<u64>,
}
