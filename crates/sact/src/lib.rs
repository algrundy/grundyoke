//! # sact — shared capability contracts and action semantics
//!
//! **Status: partial.** It describes the FEC tools, the generic table
//! definition contract (`table`), the table link tools, read-only dataset
//! queries, saved results and queries, dialect descriptors, and run views
//! (`query`), the generic contract of
//! operator-registered component tools, and the capability contract every
//! tool advertises (`contract`).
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

pub mod contract;
pub mod document;
pub mod query;
pub mod table;
pub mod thread;
pub mod view;

use schemars::{JsonSchema, schema_for};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use contract::{
    Accepts, CapabilityContract, Execution, Reference, ReferenceKind as R, Syntax, TargetKind,
    reference,
};
pub use query::{
    DEFAULT_DIALECT, DEFAULT_QUERY_ROWS, DEFAULT_QUERY_TIMEOUT_SECONDS, DEFAULT_RESULT_PAGE,
    DEFAULT_RUN_ATTEMPTS, DEFAULT_RUN_LIST, DEFAULT_SAVE_PREVIEW_ROWS, DatasetQueryArgs,
    DialectDescriptor, LINKED_PREFIX, MAX_LABEL_CHARS, MAX_QUERY_ROWS, MAX_QUERY_SQL_BYTES,
    MAX_QUERY_TIMEOUT_SECONDS, MAX_RESULT_PAGE, MAX_RUN_ATTEMPTS, MAX_RUN_LIST,
    MAX_SAVED_RESULT_BYTES, MAX_SAVED_RESULT_ROWS, QUERY_RELATION, QuerySaveArgs, RESULT_ROW,
    ResultPageArgs, RunActor, RunInspectArgs, RunListArgs, RunStatus,
};
pub use table::{FieldDefinition, FieldType, TableDefinition};
pub use thread::{
    DEFAULT_THREAD_LIST, DEFAULT_THREAD_RUNS, MAX_THREAD_LIST, MAX_THREAD_RUNS, Profile,
    ThreadChangeArgs, ThreadInspectArgs, ThreadListArgs, ThreadNewArgs,
};
pub use view::{MAX_TABLE_ROWS, MAX_VIEW_ROWS, ViewCatalogArgs, ViewKind, ViewSaveArgs};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Capability {
    Search,
    Documentation,
    Download,
    Profile,
    ProposeTable,
    PublishTable,
    DatasetCatalog,
    Link,
    Join,
    SourceLines,
    ArtifactRead,
    ArtifactSearch,
    SecCompanyConcept,
    DatasetQuery,
    RunList,
    RunInspect,
    QuerySave,
    ResultPage,
    NoteRead,
    NoteWrite,
    ViewSave,
    ViewCatalog,
}

impl Capability {
    pub const ALL: [Self; 22] = [
        Self::Search,
        Self::Documentation,
        Self::Download,
        Self::Profile,
        Self::ProposeTable,
        Self::PublishTable,
        Self::DatasetCatalog,
        Self::Link,
        Self::Join,
        Self::SourceLines,
        Self::ArtifactRead,
        Self::ArtifactSearch,
        Self::SecCompanyConcept,
        Self::DatasetQuery,
        Self::RunList,
        Self::RunInspect,
        Self::QuerySave,
        Self::ResultPage,
        Self::NoteRead,
        Self::NoteWrite,
        Self::ViewSave,
        Self::ViewCatalog,
    ];

    /// The tools a read-only observer may serve: they read CPM's records and
    /// change nothing.
    pub const OBSERVE: [Self; 5] = [
        Self::RunList,
        Self::RunInspect,
        Self::DatasetCatalog,
        Self::ResultPage,
        Self::ViewCatalog,
    ];

    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|capability| capability.name() == name)
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Search => "fec_search",
            Self::Documentation => "fec_documentation",
            Self::Download => "fec_download",
            Self::Profile => "fec_profile",
            Self::ProposeTable => "fec_propose_table",
            Self::PublishTable => "fec_publish_table",
            Self::DatasetCatalog => "dataset_catalog",
            Self::Link => "table_link",
            Self::Join => "table_join",
            Self::SourceLines => "fec_source_lines",
            Self::ArtifactRead => "artifact_read",
            Self::ArtifactSearch => "artifact_search",
            Self::SecCompanyConcept => "sec_company_concept",
            Self::DatasetQuery => "dataset_query",
            Self::RunList => "run_list",
            Self::RunInspect => "run_inspect",
            Self::QuerySave => "query_save",
            Self::ResultPage => "result_page",
            Self::NoteRead => "note_read",
            Self::NoteWrite => "note_write",
            Self::ViewSave => "view_save",
            Self::ViewCatalog => "view_catalog",
        }
    }

    pub fn description(self) -> &'static str {
        match self {
            Self::Search => {
                "Find official FEC bulk archives for a dataset (individual_contributions, the default, or committee_master) by even election-cycle end year, and the catalog's links to that dataset's file description and header file. Omit the year to browse available cycles. In individual contributions each row is one reported transaction: its name fields are names as the filer reported them, not identified people, and TRANSACTION_AMT is the amount reported for that transaction."
            }
            Self::Documentation => {
                "Retain the official FEC file description page and header file for a dataset and return their artifact digests and the documented fields: header name, position, nullability, documented data type, and description."
            }
            Self::Download => {
                "Download a FEC bulk archive for a dataset and a cycle returned by fec_search. Returns the retained source SHA-256. Always fetches the archive again, which can take minutes: call dataset_catalog first, because a published revision may already answer the question. A row limit given to a later publication does not limit download bytes."
            }
            Self::Profile => {
                "Measure a bounded prefix of a retained FEC archive without loading it: field counts, and per field position the longest value, empty values, distinct values, and which types every value parses as. Values stay in Grundyoke."
            }
            Self::ProposeTable => {
                "Propose a table definition for a retained FEC archive, one entry per header field in order. Retain the documentation with fec_documentation and measure the archive with fec_profile first, then derive each claim from the documented field and check it against the profile. Deterministic checks compare every claim with the retained official documentation and a profile of the archive, and record the claims, documented values, and measurements. Types: text (max_length = documented VARCHAR2 width), integer (NUMBER(p): max_length p), decimal (NUMBER(p,s): max_length p, scale s), date_mmddyyyy (DATE, max_length 8). required is true exactly when the documentation says the field cannot be null. key names the field that identifies a row uniquely, if any. Returns the definition ID when every check passes; otherwise the failed checks."
            }
            Self::PublishTable => {
                "Append a snapshot of a retained FEC archive to the table of a validated definition. Every published value is validated and the key must be unique within the snapshot. Returns the committed revision receipt. Repeating an identical publication returns the original receipt. History is append-only: operation replace or delete is refused. Coverage must be stated: max_rows for a sample, or full for every row (needs the operator's full-import grant)."
            }
            Self::DatasetCatalog => {
                "Discover what this Grundyoke state already holds: published dataset revisions, saved links, saved query results, and saved queries, plus the query dialects installed. Call it before acquiring data. Returns the 20 newest entries per list with IDs, row counts, and coverage; use offset to page older entries. In a thread, saved results and saved queries are those made in this thread; revisions and links are shared. Each link resolves a field of one revision to the key of a reference revision of the same cycle. Pass revision or result to get that source's columns with SQL types, its coverage, the links that can join it, and the relation dataset_query reads it as; pass link to get the columns of the joined relation."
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
            Self::ArtifactRead => {
                "Read up to 4096 Unicode characters from a retained document-text-v1 page by its output digest and one-based page number. A raw PDF or web page cannot be read: extract it first and read the digest the extractor outputs. Use next_offset to continue. Supply the extractor's attempt ID in extraction_attempt_id to get a citation to the original artifact. Page 1 is the entire extracted text of a static webpage."
            }
            Self::ArtifactSearch => {
                "Search the text of documents extracted in this thread, ignoring case. query is literal text, where a space also matches a line break; set regex to use a Rust regular expression. All extracted documents are searched unless digest or extraction_attempt_id names one. Matches close together share a snippet, counted in matches. Each hit has a snippet and a location: read around it with artifact_read, passing location.text_digest, location.page, an offset, and location.extraction_attempt_id. coverage counts what was searched. pages_without_text are pages with no text layer, which search cannot see, so say so before concluding something is absent. Extract a document before searching it."
            }
            Self::SecCompanyConcept => {
                "Fetch and retain the official SEC XBRL Company Concept response for a known issuer CIK and taxonomy tag. XBRL facts here are numbers only, so it cannot return names, officers, or other text. Returns exact numeric values for the requested unit and period end, with each filing accession, period, JSON pointer, and source digest. Specify form and period_start to distinguish annual and interim observations. Report each value with its exact digits and reported unit, and cite its accession and the retained source digest."
            }
            Self::DatasetQuery => {
                "Query one published revision or saved result, which the statement reads as the relation dataset, in any dialect dataset_catalog lists (duckdb: the full DuckDB SELECT grammar, including CTEs, window functions, QUALIFY, GROUP BY ALL, UNPIVOT, list and struct functions). Give link to read the source joined through a recorded link: every row of the source, with the reference revision's columns prefixed ref_ (null where unmatched), and for a result its saved position as result_row. Anything outside that one source (other tables, files, the network) is refused with the reason. Decimals are returned exactly as strings. Set save to keep the whole result for later queries, result_page, and the desktop: the response then carries its result ID and the first rows. The receipt records the statement, the source, its coverage, and its digests. A prefix revision, and any result derived from one, covers only its first rows: state the coverage_note with the answer."
            }
            Self::RunList => {
                "List recent Grundyoke runs, newest first, with each run's status, actor, objective, timestamps, attempt count, and latest recorded tool attempt. Filter by status (for example running), actor, or before a run ID."
            }
            Self::RunInspect => {
                "Read one run's durable receipts: the run's objective, status, timestamps, and result, and each tool attempt's ID, tool, status, timestamps, error, and output references (IDs and digests). recorded_state says what the latest receipt shows. A running attempt has no outcome recorded yet. Give attempt to read that one attempt's whole recorded output in parts of 4000 characters."
            }
            Self::QuerySave => {
                "Save the statement of a completed dataset_query attempt under a name, so it can be rerun with dataset_query saved_query against any revision or result. In a thread, only this thread's attempts can be saved, and a name resolves to the latest version saved in this thread. Saving a name again adds a version; earlier versions are kept. Returns the saved query ID and version."
            }
            Self::ResultPage => {
                "Read a page of a saved query result in its saved order, without SQL: columns, rows (decimals exact as strings), the result's lineage and coverage. Use dataset_query with result to filter or aggregate it instead."
            }
            Self::NoteRead => {
                "Read this thread’s notes, newest first. Use history for superseded notes and before to page. Notes are assertions, not verified evidence."
            }
            Self::NoteWrite => {
                "Append a short working note in this thread. To cite an earlier run of this thread, give its run ID (never an attempt ID) in run; otherwise omit run and the note cites the current run. To correct an active note give supersedes. Never copy raw rows."
            }
            Self::ViewSave => {
                "Create a desktop view over a saved query result, named by result. Set kind to table (1 to 1000 rows) for records with several columns; columns picks and orders them, or omit it for all. Set kind to bar (1 to 40 rows) and pass label and value, or kind to connections (1 to 40 rows) and pass source, target and optional detail; each graph row is a connection. label, value, source, target and detail each take exactly one column name, never a list or a sentence. Prepare the rows with dataset_query and save enabled. Returns the view ID, title, and the pinned result."
            }
            Self::ViewCatalog => {
                "List the latest saved charts and connection graphs, or pass view to open a specific view. In a thread, only views saved in this thread are listed or opened. Each view pins its result ID and includes the title, column mapping and coverage. Use before to page back."
            }
        }
    }

    pub fn effect(self) -> &'static str {
        match self {
            Self::Search => "network_read",
            Self::Documentation | Self::Download | Self::SecCompanyConcept => "retain_source",
            Self::Profile
            | Self::DatasetCatalog
            | Self::Join
            | Self::SourceLines
            | Self::ArtifactRead
            | Self::ArtifactSearch => "read_source",
            Self::ProposeTable | Self::Link => "record_evidence",
            Self::PublishTable => "write_dataset",
            Self::DatasetQuery => "query_dataset",
            Self::NoteWrite => "write_notes",
            Self::NoteRead
            | Self::RunList
            | Self::RunInspect
            | Self::ResultPage
            | Self::ViewCatalog => "read_records",
            Self::QuerySave | Self::ViewSave => "record_evidence",
        }
    }

    pub fn schema(self) -> Value {
        match self {
            Self::Search => schema_for!(SearchArgs).to_value(),
            Self::Documentation => schema_for!(DocumentationArgs).to_value(),
            Self::Download => schema_for!(DownloadArgs).to_value(),
            Self::Profile => schema_for!(ProfileArgs).to_value(),
            Self::ProposeTable => schema_for!(ProposeTableArgs).to_value(),
            Self::PublishTable => schema_for!(PublishTableArgs).to_value(),
            Self::DatasetCatalog => schema_for!(DatasetCatalogArgs).to_value(),
            Self::Link => schema_for!(LinkArgs).to_value(),
            Self::Join => schema_for!(JoinArgs).to_value(),
            Self::SourceLines => schema_for!(SourceLinesArgs).to_value(),
            Self::ArtifactRead => schema_for!(document::ArtifactReadArgs).to_value(),
            Self::ArtifactSearch => schema_for!(document::ArtifactSearchArgs).to_value(),
            Self::SecCompanyConcept => schema_for!(SecCompanyConceptArgs).to_value(),
            Self::DatasetQuery => schema_for!(DatasetQueryArgs).to_value(),
            Self::RunList => schema_for!(RunListArgs).to_value(),
            Self::RunInspect => schema_for!(RunInspectArgs).to_value(),
            Self::QuerySave => schema_for!(QuerySaveArgs).to_value(),
            Self::ResultPage => schema_for!(ResultPageArgs).to_value(),
            Self::NoteRead => schema_for!(thread::NoteRead).to_value(),
            Self::NoteWrite => schema_for!(thread::Note).to_value(),
            Self::ViewSave => schema_for!(ViewSaveArgs).to_value(),
            Self::ViewCatalog => schema_for!(ViewCatalogArgs).to_value(),
        }
    }

    /// The capability's contract: its targets, syntax, and returned
    /// references. The pointers must match the output CPM commits.
    pub fn contract(self) -> CapabilityContract {
        use TargetKind as T;
        const FEC: &str = "FEC bulk data (www.fec.gov)";
        let archive = |argument| Accepts::new(T::RetainedArchive, argument);
        let (accepts, returns, syntax): (Vec<Accepts>, Vec<Reference>, Option<Syntax>) = match self
        {
            Self::Search => (
                vec![Accepts::external("dataset", FEC)],
                vec![reference(R::SourceUrl, "/result/archives/*/url")],
                None,
            ),
            Self::Documentation => (
                vec![Accepts::external("dataset", FEC)],
                vec![
                    reference(R::DocumentationId, "/result/documentation_id"),
                    reference(R::ArtifactDigest, "/result/description/digest"),
                    reference(R::ArtifactDigest, "/result/header/digest"),
                ],
                None,
            ),
            Self::Download => (
                vec![Accepts::external("cycle", FEC)],
                vec![reference(R::ArchiveSha256, "/result/sha256")],
                None,
            ),
            Self::Profile => (
                vec![archive("sha256")],
                vec![reference(R::ArchiveSha256, "/result/sha256")],
                None,
            ),
            Self::ProposeTable => (
                vec![archive("sha256")],
                vec![
                    reference(R::DefinitionId, "/result/definition_id"),
                    reference(R::CheckId, "/result/check_id"),
                ],
                None,
            ),
            Self::PublishTable => (
                vec![
                    archive("sha256"),
                    Accepts::new(T::TableDefinition, "definition"),
                ],
                vec![
                    reference(R::RevisionId, "/result/revision_id"),
                    reference(R::ArchiveSha256, "/result/source/sha256"),
                ],
                None,
            ),
            Self::DatasetCatalog => (
                vec![
                    Accepts::new(T::DatasetRevision, "revision"),
                    Accepts::new(T::QueryResult, "result"),
                    Accepts::new(T::TableLink, "link"),
                ],
                vec![
                    reference(R::RevisionId, "/result/revisions/*/revision_id"),
                    reference(R::LinkId, "/result/links/*/link_id"),
                    reference(R::ResultId, "/result/results/*/result_id"),
                    reference(R::SavedQueryId, "/result/saved_queries/*/saved_query_id"),
                    reference(R::RevisionId, "/result/revision/revision_id"),
                    reference(R::ResultId, "/result/saved_result/result_id"),
                    reference(R::LinkId, "/result/link/link_id"),
                ],
                None,
            ),
            Self::Link => (
                vec![
                    Accepts::new(T::DatasetRevision, "left_revision"),
                    Accepts::new(T::DatasetRevision, "right_revision"),
                ],
                vec![
                    reference(R::LinkId, "/result/link_id"),
                    reference(R::RevisionId, "/result/left/revision"),
                    reference(R::RevisionId, "/result/right/revision"),
                ],
                None,
            ),
            Self::Join => (
                vec![Accepts::new(T::TableLink, "link")],
                vec![
                    reference(R::LinkId, "/result/link_id"),
                    reference(R::RevisionId, "/result/left/revision"),
                    reference(R::RevisionId, "/result/right/revision"),
                ],
                None,
            ),
            Self::SourceLines => (
                vec![archive("sha256")],
                vec![
                    reference(R::ArchiveSha256, "/result/sha256"),
                    reference(R::SourceLine, "/result/lines/0/line"),
                ],
                None,
            ),
            Self::ArtifactRead => (
                vec![
                    Accepts::artifact("digest", vec![document::TEXT_CONTRACT.to_owned()]),
                    Accepts::new(T::Attempt, "extraction_attempt_id"),
                ],
                vec![
                    reference(R::ArtifactDigest, "/result/text_digest"),
                    reference(R::TextLocation, "/result/citation"),
                ],
                None,
            ),
            Self::ArtifactSearch => (
                vec![Accepts::new(T::Thread, "thread")],
                vec![reference(R::TextLocation, "/result/hits/*/location")],
                None,
            ),
            Self::SecCompanyConcept => (
                vec![Accepts::external(
                    "cik",
                    "SEC XBRL company concept API (data.sec.gov)",
                )],
                vec![reference(R::ArtifactDigest, "/result/source/digest")],
                None,
            ),
            Self::DatasetQuery => (
                vec![
                    Accepts::new(T::DatasetRevision, "revision"),
                    Accepts::new(T::QueryResult, "result"),
                    Accepts::new(T::TableLink, "link"),
                    Accepts::new(T::SavedQuery, "saved_query"),
                ],
                vec![
                    reference(R::RevisionId, "/result/source/revision/revision_id"),
                    reference(R::ResultId, "/result/source/result/result_id"),
                    reference(R::LinkId, "/result/source/link/link_id"),
                    reference(R::RevisionId, "/result/source/reference/revision_id"),
                    reference(R::ArchiveSha256, "/result/source/revision/source/sha256"),
                    reference(R::SavedQueryId, "/result/query/saved_query/saved_query_id"),
                    reference(R::ResultId, "/result/saved/result_id"),
                    reference(R::ArtifactDigest, "/result/saved/digest"),
                ],
                Some(Syntax {
                    argument: "sql",
                    language: "sql",
                    dialects: Vec::new(),
                    relation: QUERY_RELATION,
                    statement: "one read-only query",
                }),
            ),
            Self::RunList => (
                vec![Accepts::new(T::Run, "before")],
                vec![
                    reference(R::RunId, "/result/runs/*/run_id"),
                    reference(R::AttemptId, "/result/runs/*/latest_attempt/attempt_id"),
                ],
                None,
            ),
            Self::RunInspect => (
                vec![Accepts::new(T::Run, "run")],
                vec![
                    reference(R::RunId, "/result/run/run_id"),
                    reference(R::AttemptId, "/result/attempts/*/attempt_id"),
                ],
                None,
            ),
            Self::QuerySave => (
                vec![Accepts::new(T::Attempt, "attempt")],
                vec![
                    reference(R::SavedQueryId, "/result/saved_query_id"),
                    reference(R::AttemptId, "/result/from_attempt"),
                ],
                None,
            ),
            Self::ResultPage => (
                vec![Accepts::new(T::QueryResult, "result")],
                vec![
                    reference(R::ResultId, "/result/result_id"),
                    reference(R::ArtifactDigest, "/result/digest"),
                ],
                None,
            ),
            Self::NoteWrite => (
                vec![
                    Accepts::new(T::Run, "run"),
                    Accepts::new(T::Note, "supersedes"),
                ],
                vec![reference(R::NoteId, "/result/note_id")],
                None,
            ),
            Self::NoteRead => (
                vec![Accepts::new(T::Note, "before")],
                vec![reference(R::NoteId, "/result/notes/*/note_id")],
                None,
            ),
            Self::ViewSave => (
                vec![Accepts::new(T::QueryResult, "result")],
                vec![
                    reference(R::ViewId, "/result/view_id"),
                    reference(R::ResultId, "/result/result_id"),
                    reference(R::ArtifactDigest, "/result/digest"),
                ],
                None,
            ),
            Self::ViewCatalog => (
                vec![Accepts::new(T::SavedView, "view")],
                vec![
                    reference(R::ViewId, "/result/view_id"),
                    reference(R::ViewId, "/result/views/*/view_id"),
                    reference(R::ResultId, "/result/result_id"),
                ],
                None,
            ),
        };
        let mut returns = returns;
        returns.insert(0, reference(R::AttemptId, "/attempt_id"));
        CapabilityContract {
            name: self.name().to_owned(),
            effect: self.effect(),
            read_only: matches!(
                self.effect(),
                "read_source" | "query_dataset" | "read_records" | "network_read"
            ),
            execution: Execution::Native,
            accepts,
            syntax,
            returns,
        }
    }
}

/// Which attempts of a thread to export. An absent field does not filter.
#[derive(Debug, Default, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct DiagnosticsFilter {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub run: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tool: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub outcome: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub class: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thread: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    /// Attempts started at or after this UTC date or time.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub since: Option<String>,
    /// Attempts started before this UTC date or time.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub before: Option<String>,
    /// Text found in a run's objective or a call's tool, arguments, output or
    /// decision, ignoring case.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub search: Option<String>,
    /// Only calls that used a value with no recorded source.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unsourced: Option<bool>,
}

/// What "copy for review" covers: the named attempts, or a whole run.
#[derive(Default, Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DiagnosticsSelection {
    #[serde(default)]
    pub attempts: Vec<i64>,
    #[serde(default)]
    pub run: Option<i64>,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DatasetCatalogArgs {
    /// Number of entries to skip in each newest-first list.
    pub offset: Option<u32>,
    /// A revision ID. Returns that revision's receipt, documented columns, and query relation instead of the lists.
    pub revision: Option<i64>,
    /// A saved result ID. Returns its columns, lineage, coverage, and digest instead of the lists.
    pub result: Option<i64>,
    /// A recorded link ID. Returns the link's record and the columns of the relation dataset_query forms through it.
    pub link: Option<i64>,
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

/// An FEC bulk dataset that Grundyoke knows how to acquire.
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

pub const MAX_SAMPLE_ROWS: u64 = 100_000;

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

/// Effect of a registered component call: it reads one pinned artifact and
/// writes new content-addressed artifacts. It has no network or dataset
/// effects.
pub const DERIVE_ARTIFACT: &str = "derive_artifact";

/// Arguments for every operator-registered component tool.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ComponentArgs {
    /// Digest of an artifact Grundyoke already holds, written `blake3:<64 lowercase hex>`. Pass the digest, never the file contents.
    pub input: String,
    /// Input contract, such as `document.csv`. Required only when the release accepts more than one.
    pub contract: Option<String>,
    /// Approved release version to run. Defaults to the most recently approved version.
    pub version: Option<String>,
}

/// A registered component as an agent-facing tool.
#[derive(Debug, Serialize)]
pub struct ComponentTool {
    pub name: String,
    pub description: String,
    pub effect: &'static str,
    pub contract: CapabilityContract,
}

impl ComponentTool {
    /// The contract of a registered tool that derives artifacts from one
    /// pinned input artifact.
    pub fn registered_contract(
        name: &str,
        effect: &'static str,
        execution: Execution,
        accepts: Vec<String>,
    ) -> CapabilityContract {
        CapabilityContract {
            name: name.to_owned(),
            effect,
            read_only: false,
            execution,
            accepts: vec![Accepts::artifact("input", accepts)],
            syntax: None,
            returns: contract::registered_returns(),
        }
    }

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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_capability_has_a_contract_with_its_attempt_reference() {
        for capability in Capability::ALL {
            let contract = capability.contract();
            assert_eq!(contract.name, capability.name());
            assert_eq!(Capability::from_name(&contract.name), Some(capability));
            assert_eq!(contract.returns[0].pointer, "/attempt_id");
            assert!(
                !contract.accepts.is_empty(),
                "{} accepts nothing",
                contract.name
            );
            let schema = capability.schema();
            for accepts in &contract.accepts {
                assert!(
                    schema["properties"].get(accepts.argument).is_some(),
                    "{} has no argument {}",
                    contract.name,
                    accepts.argument
                );
            }
        }
    }

    #[test]
    fn the_query_contract_advertises_the_host_dialects_and_the_relation() {
        let contract = Capability::DatasetQuery
            .contract()
            .advertise(&["duckdb".to_owned()]);
        let contract = serde_json::to_value(contract).unwrap();
        assert_eq!(
            contract["syntax"]["dialects"],
            serde_json::json!(["duckdb"])
        );
        assert_eq!(contract["syntax"]["relation"], "dataset");
        assert_eq!(contract["read_only"], true);
        assert_eq!(contract["accepts"][0]["target"], "dataset_revision");
        for capability in Capability::OBSERVE {
            assert!(capability.contract().read_only);
        }
        assert!(!Capability::PublishTable.contract().read_only);
    }
}
