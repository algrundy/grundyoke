//! # sact — shared capability contracts and action semantics
//!
//! **Status: partial.** It describes the FEC tools, the generic table
//! definition contract (`table`), the table link tools, and the generic
//! contract of operator-registered component tools.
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

pub mod table;

use schemars::{JsonSchema, schema_for};
use serde::{Deserialize, Serialize};
use serde_json::Value;

pub use table::{FieldDefinition, FieldType, TableDefinition};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Capability {
    Search,
    Documentation,
    Download,
    Profile,
    Import,
    ProposeTable,
    PublishTable,
    DatasetCatalog,
    Link,
    Join,
    SourceLines,
    SecCompanyConcept,
}

impl Capability {
    pub const ALL: [Self; 12] = [
        Self::Search,
        Self::Documentation,
        Self::Download,
        Self::Profile,
        Self::Import,
        Self::ProposeTable,
        Self::PublishTable,
        Self::DatasetCatalog,
        Self::Link,
        Self::Join,
        Self::SourceLines,
        Self::SecCompanyConcept,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::Search => "fec_search",
            Self::Documentation => "fec_documentation",
            Self::Download => "fec_download",
            Self::Profile => "fec_profile",
            Self::Import => "fec_import",
            Self::ProposeTable => "fec_propose_table",
            Self::PublishTable => "fec_publish_table",
            Self::DatasetCatalog => "dataset_catalog",
            Self::Link => "table_link",
            Self::Join => "table_join",
            Self::SourceLines => "fec_source_lines",
            Self::SecCompanyConcept => "sec_company_concept",
        }
    }

    pub fn description(self) -> &'static str {
        match self {
            Self::Search => {
                "Find official FEC bulk archives for a dataset (individual_contributions, the default, or committee_master) by even election-cycle end year, and the catalog's links to that dataset's file description and header file. Omit the year to browse available cycles."
            }
            Self::Documentation => {
                "Retain the official FEC file description page and header file for a dataset and return their artifact digests and the documented fields: header name, position, nullability, documented data type, and description."
            }
            Self::Download => {
                "Download a FEC bulk archive for a dataset and a cycle returned by fec_search. Returns the retained source SHA-256. An import row limit does not limit download bytes."
            }
            Self::Profile => {
                "Measure a bounded prefix of a retained FEC archive without loading it: field counts, and per field position the longest value, empty values, distinct values, and which types every value parses as. Values stay in Codiak."
            }
            Self::Import => {
                "Legacy fixed-schema INDIV import into the fec_indiv table. To publish rows under a proposed table definition, use fec_publish_table instead. Returns a committed import receipt with row count and provenance. Specify max_rows for a sample, or full only when the operator has enabled a full import."
            }
            Self::ProposeTable => {
                "Propose a table definition for a retained FEC archive, one entry per header field in order. Deterministic checks compare every claim with the retained official documentation and a profile of the archive, and record the claims, documented values, and measurements. Types: text (max_length = documented VARCHAR2 width), integer (NUMBER(p): max_length p), decimal (NUMBER(p,s): max_length p, scale s), date_mmddyyyy (DATE, max_length 8). required is true exactly when the documentation says the field cannot be null. key names the field that identifies a row uniquely, if any. Returns the definition ID when every check passes; otherwise the failed checks."
            }
            Self::PublishTable => {
                "Append a snapshot of a retained FEC archive to the table of a validated definition. Every published value is validated and the key must be unique within the snapshot. Returns the committed revision receipt. Repeating an identical publication returns the original receipt. History is append-only: operation replace or delete is refused. Coverage must be stated: max_rows for a sample, or full for every row (needs the operator's full-import grant)."
            }
            Self::DatasetCatalog => {
                "Discover published dataset revisions and saved links in this Codiak state. Returns 20 newest entries per list, including row counts, coverage, revision IDs, and link IDs. Use offset to page older entries."
            }
            Self::Link => {
                "Propose and check a many-to-one link from a field of one published revision (such as contributions) to the key field of a different revision of the same cycle (such as Committee Master). Records both pinned revision IDs, match and miss counts, and a digest of the joined source lines. Returns the link ID and counts."
            }
            Self::Join => {
                "Read a page of left-joined rows from a recorded link's pinned revisions. Returns both source lines, selected values, and the recorded match counts. Set verify to true to recompute the full join digest."
            }
            Self::SourceLines => {
                "Reopen physical lines of a retained FEC archive by its SHA-256 and one-based line number, after verifying the archive's digest."
            }
            Self::SecCompanyConcept => {
                "Fetch and retain the official SEC XBRL Company Concept response for a known issuer CIK and taxonomy tag. Returns exact numeric values for the requested unit and period end, with each filing accession, period, JSON pointer, and source digest. Specify form and period_start to distinguish annual and interim observations."
            }
        }
    }

    pub fn effect(self) -> &'static str {
        match self {
            Self::Search => "network_read",
            Self::Documentation | Self::Download | Self::SecCompanyConcept => "retain_source",
            Self::Profile | Self::DatasetCatalog | Self::Join | Self::SourceLines => "read_source",
            Self::ProposeTable | Self::Link => "record_evidence",
            Self::Import | Self::PublishTable => "write_dataset",
        }
    }

    pub fn schema(self) -> Value {
        match self {
            Self::Search => schema_for!(SearchArgs).to_value(),
            Self::Documentation => schema_for!(DocumentationArgs).to_value(),
            Self::Download => schema_for!(DownloadArgs).to_value(),
            Self::Profile => schema_for!(ProfileArgs).to_value(),
            Self::Import => schema_for!(ImportArgs).to_value(),
            Self::ProposeTable => schema_for!(ProposeTableArgs).to_value(),
            Self::PublishTable => schema_for!(PublishTableArgs).to_value(),
            Self::DatasetCatalog => schema_for!(DatasetCatalogArgs).to_value(),
            Self::Link => schema_for!(LinkArgs).to_value(),
            Self::Join => schema_for!(JoinArgs).to_value(),
            Self::SourceLines => schema_for!(SourceLinesArgs).to_value(),
            Self::SecCompanyConcept => schema_for!(SecCompanyConceptArgs).to_value(),
        }
    }
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DatasetCatalogArgs {
    /// Number of entries to skip in each newest-first list.
    pub offset: Option<u32>,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SecCompanyConceptArgs {
    /// SEC issuer CIK, such as 1043277 for C.H. Robinson.
    pub cik: u64,
    /// XBRL taxonomy, such as us-gaap.
    pub taxonomy: String,
    /// Exact XBRL concept tag.
    pub concept: String,
    /// Reported unit, such as USD.
    pub unit: String,
    /// Exact reporting period end in YYYY-MM-DD form.
    pub period_end: String,
    /// Reporting period start in YYYY-MM-DD form. Omit when only the end date is known.
    pub period_start: Option<String>,
    /// Filing form, such as 10-K. Omit to include observations from all forms.
    pub form: Option<String>,
}

/// An FEC bulk dataset that Codiak knows how to acquire.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Dataset {
    /// Contributions by individuals (INDIV, itcont.txt).
    #[default]
    IndividualContributions,
    /// Committee Master (cm.txt): one row per registered committee.
    CommitteeMaster,
}

impl Dataset {
    pub fn name(self) -> &'static str {
        match self {
            Self::IndividualContributions => "individual_contributions",
            Self::CommitteeMaster => "committee_master",
        }
    }

    pub fn parse(name: &str) -> Option<Self> {
        [Self::IndividualContributions, Self::CommitteeMaster]
            .into_iter()
            .find(|dataset| dataset.name() == name)
    }
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SearchArgs {
    /// Dataset to find. Defaults to individual_contributions.
    #[serde(default)]
    pub dataset: Dataset,
    /// Optional even election-cycle end year, such as 1980 or 2026.
    pub cycle: Option<u16>,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DocumentationArgs {
    pub dataset: Dataset,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DownloadArgs {
    /// Dataset to download. Defaults to individual_contributions.
    #[serde(default)]
    pub dataset: Dataset,
    /// Even election-cycle end year returned by fec_search.
    pub cycle: u16,
}

pub const DEFAULT_PROFILE_ROWS: u64 = 10_000;
pub const MAX_PROFILE_ROWS: u64 = 100_000;

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ProfileArgs {
    /// Cycle returned by fec_download.
    pub cycle: u16,
    /// SHA-256 returned by fec_download for that cycle.
    pub sha256: String,
    /// Rows to measure from the start of the member. Defaults to 10000, maximum 100000.
    pub max_rows: Option<u64>,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ProposeTableArgs {
    /// Cycle of the retained archive the definition describes.
    pub cycle: u16,
    /// SHA-256 returned by fec_download for that archive.
    pub sha256: String,
    /// One entry per header field, in header order.
    pub fields: Vec<FieldDefinition>,
    /// Name of the field that uniquely identifies a row, if any.
    pub key: Option<String>,
}

/// What a publication asks to do to a table's history.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Operation {
    /// Add a new snapshot and keep every earlier one.
    #[default]
    Append,
    /// Replace earlier snapshots. Refused by policy.
    Replace,
    /// Remove earlier snapshots. Refused by policy.
    Delete,
}

impl Operation {
    pub fn name(self) -> &'static str {
        match self {
            Self::Append => "append",
            Self::Replace => "replace",
            Self::Delete => "delete",
        }
    }
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PublishTableArgs {
    /// Definition ID returned by fec_propose_table.
    pub definition: i64,
    /// Cycle returned by fec_download.
    pub cycle: u16,
    /// SHA-256 returned by fec_download for that cycle.
    pub sha256: String,
    /// Number of initial rows to publish as a sample, at most 100000. Give either max_rows or full.
    pub max_rows: Option<u64>,
    /// Set true to publish every row, as a reference table such as Committee Master needs. Requires operator permission and excludes max_rows.
    #[serde(default)]
    pub full: bool,
    /// Defaults to append.
    #[serde(default)]
    pub operation: Operation,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct LinkArgs {
    /// Revision ID on the many side, such as a contributions snapshot.
    pub left_revision: i64,
    /// Field of the left revision holding the referenced identifier.
    pub left_field: String,
    /// Revision ID on the one side. Its definition's key must be right_field.
    pub right_revision: i64,
    /// Key field of the right revision.
    pub right_field: String,
}

pub const DEFAULT_JOIN_ROWS: u64 = 25;
pub const MAX_JOIN_ROWS: u64 = 100;

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct JoinArgs {
    /// Link ID returned by table_link.
    pub link: i64,
    /// Left rows to skip, in source-line order. Defaults to 0.
    pub offset: Option<u64>,
    /// Left rows to return. Defaults to 25, maximum 100.
    pub limit: Option<u64>,
    /// Left field values to show. Defaults to the first two fields.
    pub left_fields: Option<Vec<String>>,
    /// Right field values to show. Defaults to the first two fields.
    pub right_fields: Option<Vec<String>>,
    /// Recompute the entire join and compare it to the recorded digest.
    #[serde(default)]
    pub verify: bool,
}

pub const MAX_SOURCE_LINES: u64 = 50;

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SourceLinesArgs {
    /// SHA-256 of a retained archive.
    pub sha256: String,
    /// First one-based physical line to return.
    pub line: u64,
    /// Lines to return. Defaults to 1, maximum 50.
    pub count: Option<u64>,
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
    pub dataset: Dataset,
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
