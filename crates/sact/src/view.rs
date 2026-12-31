//! Presentations of an immutable saved query result.

use schemars::JsonSchema;
use serde::Deserialize;

/// Rows a chart or graph may draw.
pub const MAX_VIEW_ROWS: u64 = 40;
/// Rows a table may list: one result page.
pub const MAX_TABLE_ROWS: u64 = crate::MAX_RESULT_PAGE as u64;

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ViewSaveArgs {
    pub title: String,
    /// ID returned by dataset_query with save enabled.
    #[serde(alias = "result_id")]
    pub result: i64,
    pub kind: ViewKind,
    /// Label column for a bar chart.
    pub label: Option<String>,
    /// Numeric value column for a bar chart.
    pub value: Option<String>,
    /// Source column for a connection graph.
    pub source: Option<String>,
    /// Target column for a connection graph.
    pub target: Option<String>,
    /// Optional column describing or measuring a connection.
    pub detail: Option<String>,
    /// Columns a table shows, in order. All of the result's columns when omitted.
    pub columns: Option<Vec<String>>,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ViewKind {
    Bar,
    Connections,
    Table,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ViewCatalogArgs {
    /// Only views saved by runs of this thread. Inside a thread it can only be that thread.
    pub thread: Option<i64>,
    /// Open one saved view by ID.
    pub view: Option<i64>,
    /// List views with an ID below this one.
    pub before: Option<i64>,
}
