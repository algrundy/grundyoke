//! Capability contracts: what a tool accepts, in what syntax, and what it
//! returns.
//!
//! Every capability, whether native or a signed component, is described by
//! one [`CapabilityContract`]. MCP serves the
//! contract with each tool (`_meta["grundyoke/contract"]`), so a model, a human,
//! or another program can decide whether a tool applies without knowing how
//! it runs. CPM reads the same contract back to extract the references a
//! recorded attempt returned.
//!
//! The vocabulary is deliberately small. Add a [`TargetKind`] or
//! [`ReferenceKind`] when a capability needs one, not before.

use serde::Serialize;

#[derive(Debug, Clone, Serialize)]
pub struct CapabilityContract {
    /// The MCP tool name.
    pub name: String,
    /// The policy effect CPM evaluates before admitting a call.
    pub effect: &'static str,
    /// True when a call changes nothing except its own attempt record.
    pub read_only: bool,
    pub execution: Execution,
    /// What the call operates on and which argument names it.
    pub accepts: Vec<Accepts>,
    /// The language and dialects of a free-form argument, if any.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub syntax: Option<Syntax>,
    /// IDs and evidence references in the tool's structured output.
    pub returns: Vec<Reference>,
}

/// How the capability runs. The interface is the same for each.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Execution {
    /// Host code in the Grundyoke process.
    Native,
    /// A signed Vact WASM release hosted in-process.
    Component,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum TargetKind {
    /// An investigation thread.
    Thread,
    Note,
    /// An official source outside Grundyoke, reached over the network.
    ExternalSource,
    /// A source archive Grundyoke retained, named by SHA-256.
    RetainedArchive,
    /// A content-addressed artifact Grundyoke holds, named by `blake3:<hex>`.
    Artifact,
    /// A recorded table definition.
    TableDefinition,
    /// A published, immutable dataset revision.
    DatasetRevision,
    /// A recorded link between two revisions.
    TableLink,
    /// A CPM run and its attempts.
    Run,
    /// A saved query result: a Parquet artifact recorded with its lineage.
    QueryResult,
    /// A completed tool attempt.
    Attempt,
    /// A named, versioned saved query.
    SavedQuery,
    /// A saved presentation of a query result.
    SavedView,
}

#[derive(Debug, Clone, Serialize)]
pub struct Accepts {
    pub target: TargetKind,
    /// Argument that names the target. Several arguments may name one kind.
    pub argument: &'static str,
    /// For an external source, which one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source: Option<&'static str>,
    /// For an artifact, the input contracts the capability accepts.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub contracts: Vec<String>,
}

impl Accepts {
    pub fn new(target: TargetKind, argument: &'static str) -> Self {
        Self {
            target,
            argument,
            source: None,
            contracts: Vec::new(),
        }
    }

    pub fn external(argument: &'static str, source: &'static str) -> Self {
        Self {
            source: Some(source),
            ..Self::new(TargetKind::ExternalSource, argument)
        }
    }

    pub fn artifact(argument: &'static str, contracts: Vec<String>) -> Self {
        Self {
            contracts,
            ..Self::new(TargetKind::Artifact, argument)
        }
    }
}

/// A free-form argument's language. The dialects are those of the
/// installed executors: [`Capability::contract`](crate::Capability::contract)
/// leaves them empty and the host fills them with
/// [`CapabilityContract::advertise`].
#[derive(Debug, Clone, Serialize)]
pub struct Syntax {
    /// The argument that carries the text.
    pub argument: &'static str,
    pub language: &'static str,
    pub dialects: Vec<String>,
    /// The one relation a statement may read.
    pub relation: &'static str,
    /// What a statement may be.
    pub statement: &'static str,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ReferenceKind {
    AttemptId,
    RunId,
    RevisionId,
    DefinitionId,
    CheckId,
    LinkId,
    /// A row of the retired `fec_import` tool. Only old receipts carry it.
    ImportId,
    DocumentationId,
    /// SHA-256 of a retained source archive.
    ArchiveSha256,
    /// A content-addressed artifact digest, `algorithm:hex`.
    ArtifactDigest,
    /// A one-based physical line of a retained archive.
    SourceLine,
    /// A page and text range tied to a completed extraction attempt.
    TextLocation,
    /// An official source URL.
    SourceUrl,
    /// A saved query result ID.
    ResultId,
    /// A saved query ID (one version of a name).
    SavedQueryId,
    ViewId,
    NoteId,
}

/// Where a reference appears in the structured output: a JSON pointer in
/// which `*` stands for every element of an array.
#[derive(Debug, Clone, Copy, Serialize)]
pub struct Reference {
    pub kind: ReferenceKind,
    pub pointer: &'static str,
}

pub const fn reference(kind: ReferenceKind, pointer: &'static str) -> Reference {
    Reference { kind, pointer }
}

impl CapabilityContract {
    /// Fills a statement-taking contract's dialects with those the host's
    /// installed executors advertise. Contracts without syntax are unchanged.
    pub fn advertise(mut self, dialects: &[String]) -> Self {
        if let Some(syntax) = &mut self.syntax {
            syntax.dialects = dialects.to_vec();
        }
        self
    }
}

/// Every value at `pointer` in `value`. A `*` segment expands an array.
/// Missing paths yield nothing: a contract states where a reference can
/// appear, and a failed call returns none.
pub fn resolve<'a>(value: &'a serde_json::Value, pointer: &str) -> Vec<&'a serde_json::Value> {
    let mut current = vec![value];
    for segment in pointer.split('/').skip(1) {
        let mut next = Vec::new();
        for value in current {
            match (segment, value) {
                ("*", serde_json::Value::Array(items)) => next.extend(items.iter()),
                (key, serde_json::Value::Object(map)) => next.extend(map.get(key)),
                (index, serde_json::Value::Array(items)) => {
                    next.extend(index.parse::<usize>().ok().and_then(|i| items.get(i)))
                }
                _ => {}
            }
        }
        current = next;
    }
    current.retain(|value| !value.is_null());
    current
}

/// The references in a recorded attempt whose tool Grundyoke no longer
/// serves as a built-in. Retiring a tool does not hide what its receipts
/// point to (invariant 12), so its pointers move here from its contract.
pub fn retired_returns(tool: &str) -> Vec<Reference> {
    match tool {
        "fec_import" => vec![
            reference(ReferenceKind::ImportId, "/result/import_id"),
            reference(ReferenceKind::ArchiveSha256, "/result/sha256"),
        ],
        _ => registered_returns(),
    }
}

/// The references every operator-registered component returns. Attempts of
/// tools no longer served, such as retired service calls, are read with
/// the same references.
pub fn registered_returns() -> Vec<Reference> {
    vec![
        reference(ReferenceKind::AttemptId, "/attempt_id"),
        reference(ReferenceKind::ArtifactDigest, "/receipt/input/digest"),
        reference(ReferenceKind::ArtifactDigest, "/receipt/outputs/*/digest"),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn pointers_expand_arrays_and_skip_missing_values() {
        let output = json!({
            "attempt_id": 4,
            "result": {"runs": [{"run_id": 1}, {"run_id": 2}, {"other": 3}], "revision": null}
        });
        let ids: Vec<_> = resolve(&output, "/result/runs/*/run_id");
        assert_eq!(ids, [&json!(1), &json!(2)]);
        assert!(resolve(&output, "/result/revision/revision_id").is_empty());
        assert!(resolve(&output, "/result/missing").is_empty());
        assert_eq!(resolve(&output, "/attempt_id"), [&json!(4)]);
        assert_eq!(resolve(&output, "/result/runs/1/run_id"), [&json!(2)]);
    }
}
