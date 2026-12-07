//! # sact — shared capability contracts and action semantics
//!
//! **Status: partial.** It describes the three FEC INDIV tools and the
//! generic contract of operator-registered component tools.
//!
//! ## Purpose
//!
//! Sact is intended to define what a capability is and how it may be used,
//! independently of how or where it is executed:
//!
//! - Capability definitions.
//! - Input and output schemas.
//! - Preconditions and effects.
//! - Resource requirements.
//! - Capability compatibility.
//! - Invocation contracts.
//! - Retry and execution semantics.
//! - Contract validation.
//!
//! ## Ownership
//!
//! Sact owns the shared vocabulary for describing capabilities and their
//! contracts. It owns no runtime or durable state.
//!
//! ## Boundaries
//!
//! - Permitted internal dependencies: none. Every other crate may depend on
//!   Sact, so Sact must not depend on any of them.
//! - Must remain independent of databases, application state, inference
//!   providers, MCP, Starlark, and execution runtimes.
//! - The existing Sact implementation from Valle is a candidate for reuse,
//!   subject to a separate review of Valle-specific assumptions. Nothing has
//!   been ported.
//!
//! See `ARCHITECTURE.md` at the repository root.

use schemars::{JsonSchema, schema_for};
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, Copy)]
pub enum Capability {
    Search,
    Download,
    Import,
}

impl Capability {
    pub const ALL: [Self; 3] = [Self::Search, Self::Download, Self::Import];

    pub fn name(self) -> &'static str {
        match self {
            Self::Search => "fec_search",
            Self::Download => "fec_download",
            Self::Import => "fec_import",
        }
    }

    pub fn description(self) -> &'static str {
        match self {
            Self::Search => {
                "Find official FEC INDIV bulk archives by even election-cycle end year. Omit the year to browse available cycles."
            }
            Self::Download => {
                "Download a FEC INDIV archive for a cycle returned by fec_search. Returns the retained source SHA-256. An import row limit does not limit download bytes."
            }
            Self::Import => {
                "Import reported FEC INDIV rows from a retained archive into the local database. Returns a committed import receipt with row count and provenance. Specify max_rows for a sample, or full only when the operator has enabled a full import. Rows are filings as reported, including memo entries and amendments."
            }
        }
    }

    pub fn effect(self) -> &'static str {
        match self {
            Self::Search => "network_read",
            Self::Download => "retain_source",
            Self::Import => "write_dataset",
        }
    }

    pub fn schema(self) -> Value {
        match self {
            Self::Search => schema_for!(SearchArgs).to_value(),
            Self::Download => schema_for!(DownloadArgs).to_value(),
            Self::Import => schema_for!(ImportArgs).to_value(),
        }
    }
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SearchArgs {
    /// Optional even election-cycle end year, such as 1980 or 2026.
    pub cycle: Option<u16>,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DownloadArgs {
    /// Even election-cycle end year returned by fec_search.
    pub cycle: u16,
}

pub const DEFAULT_SAMPLE_ROWS: u64 = 1000;
pub const MAX_SAMPLE_ROWS: u64 = 100_000;

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ImportArgs {
    /// Cycle returned by fec_download.
    pub cycle: u16,
    /// SHA-256 returned by fec_download for that cycle.
    pub sha256: String,
    /// Number of initial rows to persist for a sample. Defaults to 1000, maximum 100000.
    pub max_rows: Option<u64>,
    /// Set true to request the entire archive. Requires operator permission and excludes max_rows.
    #[serde(default)]
    pub full: bool,
}

#[derive(Debug, Serialize)]
pub struct Archive {
    pub cycle: u16,
    pub url: String,
}

#[derive(Debug, Serialize)]
pub struct Source {
    pub cycle: u16,
    pub sha256: String,
    pub url: String,
    pub bytes: u64,
    pub member: String,
}

#[derive(Debug, Serialize)]
pub struct ImportReceipt {
    pub import_id: i64,
    pub cycle: u16,
    pub sha256: String,
    pub url: String,
    pub member: String,
    pub component_sha256: String,
    pub rows: u64,
    pub coverage: &'static str,
    pub max_rows: Option<u64>,
}

/// Effect of a registered component call: it reads one pinned artifact and
/// writes new content-addressed artifacts. It has no network or dataset
/// effects.
pub const DERIVE_ARTIFACT: &str = "derive_artifact";
pub const INVOKE_SERVICE: &str = "invoke_service";

/// Arguments for every operator-registered component tool.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ComponentArgs {
    /// Digest of an artifact Codiak already holds, written `blake3:<64 lowercase hex>`. Pass the digest, never the file contents.
    pub input: String,
    /// Input contract, such as `document.csv`. Required only when the release accepts more than one.
    pub contract: Option<String>,
    /// Approved release version to run. Defaults to the most recently approved version.
    pub version: Option<String>,
}

/// A registered component as an agent-facing tool. Its contract is the same
/// whether the component runs in-process or, later, behind a service.
#[derive(Debug, Serialize)]
pub struct ComponentTool {
    pub name: String,
    pub description: String,
    pub effect: &'static str,
}

impl ComponentTool {
    pub fn schema() -> Value {
        schema_for!(ComponentArgs).to_value()
    }
}

/// Derives a tool name that MCP clients and OpenAI-style function callers
/// both accept (`[A-Za-z0-9_-]`), for example `virgil.csv-to-json` becomes
/// `virgil_csv-to-json`.
pub fn component_tool_name(component_id: &str) -> String {
    component_id
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect()
}
