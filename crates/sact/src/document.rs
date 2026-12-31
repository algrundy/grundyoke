//! Contract for bounded reads of normalized, retained document text.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

pub const TEXT_CONTRACT: &str = "document-text-v1";
/// At most 24 KiB of escaped text in a tool response, plus its receipt.
pub const MAX_READ_CHARS: usize = 4096;
pub const DEFAULT_SEARCH_HITS: usize = 6;
pub const MAX_SEARCH_HITS: usize = 20;
pub const MAX_QUERY_CHARS: usize = 256;

fn full_window() -> usize {
    MAX_READ_CHARS
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ArtifactReadArgs {
    /// Digest of a retained document-text-v1 artifact.
    pub digest: String,
    /// One-based page number. Use 1 for static HTML.
    #[schemars(range(min = 1))]
    pub page: u32,
    /// Zero-based Unicode scalar offset in the retained page text. Default 0.
    #[serde(default)]
    pub offset: usize,
    /// Maximum number of Unicode scalar values to return. Default 4096.
    #[serde(default = "full_window")]
    #[schemars(range(min = 1, max = MAX_READ_CHARS))]
    pub length: usize,
    /// Completed extraction attempt whose output is the named digest.
    #[schemars(range(min = 1))]
    pub extraction_attempt_id: Option<i64>,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ArtifactSearchArgs {
    /// Text to find. Case is ignored. A space also matches a line break.
    #[schemars(length(min = 1, max = MAX_QUERY_CHARS))]
    pub query: String,
    /// Read query as a Rust regular expression instead of literal text.
    /// `^` and `$` match at line ends.
    #[serde(default)]
    pub regex: bool,
    /// Maximum number of hits to return.
    #[schemars(range(min = 1, max = MAX_SEARCH_HITS))]
    pub limit: Option<usize>,
    /// Search only one document, named by the digest of the original file or
    /// of its extracted text.
    pub digest: Option<String>,
    /// Search only what this extraction attempt produced.
    #[schemars(range(min = 1))]
    pub extraction_attempt_id: Option<i64>,
    /// Thread to search. An operator must name one; Wallace searches its own.
    #[schemars(range(min = 1))]
    pub thread: Option<i64>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DocumentText {
    pub version: u32,
    pub pages: Vec<Page>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Page {
    pub page: u32,
    pub text: String,
    pub status: PageStatus,
    pub spans: Option<Vec<Span>>,
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum PageStatus {
    Text,
    NoText,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Span {
    pub start: usize,
    pub end: usize,
    pub bbox: [f64; 4],
    pub confidence: f64,
}
