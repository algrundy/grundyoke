//! # crules — declarative rule and recipe evaluation
//!
//! **Status: partial.** Evaluates local Starlark policies for the built-in
//! tools (FEC, SEC, and run records), dataset publication, read-only dataset
//! queries, and signed Vact components.
//!
//! ## Purpose
//!
//! Crules is intended to evaluate declarative definitions:
//!
//! - Starlark evaluation.
//! - Recipe definitions.
//! - Adaptive strategies.
//! - Policy evaluation.
//! - Capability relationship constraints.
//! - Preconditions and validation rules.
//! - Evaluation of proposed actions.
//!
//! ## Ownership
//!
//! Owns evaluation only. It produces results; it does not act on them.
//! Recipe and policy definitions are registered and persisted by CPM.
//!
//! ## Boundaries
//!
//! - Permitted internal dependencies: `sact`.
//! - Must not perform investigative work, execute components directly, or own
//!   durable execution state.
//! - Outputs must be inspectable, deterministic within their defined
//!   evaluation environment, and suitable for enforcement by CPM.
//! - No custom language, grammar, interpreter, or workflow engine.
//!
//! See `ARCHITECTURE.md` at the repository root.

use anyhow::{Context, Result};
use sha2::{Digest, Sha256};
use starlark::environment::{Globals, Module};
use starlark::eval::Evaluator;
use starlark::syntax::{AstModule, Dialect};

pub const LOCAL_FEC_POLICY: &str = include_str!("../../../policies/local-fec.star");
/// Governs calls to operator-registered Vact component releases.
pub const LOCAL_COMPONENT_POLICY: &str = include_str!("../../../policies/local-components.star");
/// Governs appending dataset revisions.
pub const LOCAL_DATASET_POLICY: &str = include_str!("../../../policies/local-datasets.star");
/// Governs whether one full publication may run.
pub const LOCAL_IMPORT_POLICY: &str = include_str!("../../../policies/local-imports.star");
/// Governs read-only queries of published revisions.
pub const LOCAL_QUERY_POLICY: &str = include_str!("../../../policies/local-queries.star");

pub fn policy_digest() -> String {
    digest(LOCAL_FEC_POLICY)
}

pub fn component_policy_digest() -> String {
    digest(LOCAL_COMPONENT_POLICY)
}

pub fn dataset_policy_digest() -> String {
    digest(LOCAL_DATASET_POLICY)
}

pub fn import_policy_digest() -> String {
    digest(LOCAL_IMPORT_POLICY)
}

pub fn query_policy_digest() -> String {
    digest(LOCAL_QUERY_POLICY)
}

fn digest(source: &str) -> String {
    format!("{:x}", Sha256::digest(source))
}

pub struct Decision {
    pub allowed: bool,
    pub reason: String,
}

pub fn decide(
    actor: &str,
    effect: &str,
    full_requested: bool,
    full_granted: bool,
) -> Result<Decision> {
    evaluate(
        "local-fec.star",
        LOCAL_FEC_POLICY,
        &[
            Arg::Str(actor),
            Arg::Str(effect),
            Arg::Bool(full_requested),
            Arg::Bool(full_granted),
        ],
    )
}

/// Decides whether `actor` may run a release with CPM's recorded status.
pub fn decide_component(actor: &str, effect: &str, release_status: &str) -> Result<Decision> {
    evaluate(
        "local-components.star",
        LOCAL_COMPONENT_POLICY,
        &[Arg::Str(actor), Arg::Str(effect), Arg::Str(release_status)],
    )
}

/// Facts CPM resolved for one requested publication.
pub struct Publication<'a> {
    pub actor: &'a str,
    pub operation: &'a str,
    pub definition_status: &'a str,
    pub scope: &'a str,
    pub source_sha256: &'a str,
    pub normalizer: &'a str,
    pub full_requested: bool,
    pub full_granted: bool,
}

pub fn decide_publication(publication: &Publication<'_>) -> Result<Decision> {
    evaluate(
        "local-datasets.star",
        LOCAL_DATASET_POLICY,
        &[
            Arg::Str(publication.actor),
            Arg::Str(publication.operation),
            Arg::Str(publication.definition_status),
            Arg::Str(publication.scope),
            Arg::Str(publication.source_sha256),
            Arg::Str(publication.normalizer),
            Arg::Bool(publication.full_requested),
            Arg::Bool(publication.full_granted),
        ],
    )
}

/// Facts CPM resolved about one full publication.
pub struct Import<'a> {
    pub actor: &'a str,
    pub server_grant: bool,
    /// The operator's decision on this exact import: empty, `approved`, or
    /// `refused`.
    pub decision: &'a str,
    pub unattended: bool,
    pub member_bytes: u64,
    pub budget_bytes: u64,
}

pub fn decide_import(import: &Import<'_>) -> Result<Decision> {
    evaluate(
        "local-imports.star",
        LOCAL_IMPORT_POLICY,
        &[
            Arg::Str(import.actor),
            Arg::Bool(import.server_grant),
            Arg::Str(import.decision),
            Arg::Bool(import.unattended),
            Arg::Int(import.member_bytes),
            Arg::Int(import.budget_bytes),
        ],
    )
}

/// Facts CPM resolved for one requested query.
pub struct Query<'a> {
    pub actor: &'a str,
    pub effect: &'a str,
    /// `revision` or `result`.
    pub source_kind: &'a str,
    /// A revision's status, or `saved` for a recorded result.
    pub source_status: &'a str,
    /// Empty when the source has no analytical storage.
    pub storage_engine: &'a str,
    pub dialect: &'a str,
    pub saves_result: bool,
    /// Empty without a link; otherwise the status of the link's reference
    /// revision.
    pub reference_status: &'a str,
}

pub fn decide_query(query: &Query<'_>) -> Result<Decision> {
    evaluate(
        "local-queries.star",
        LOCAL_QUERY_POLICY,
        &[
            Arg::Str(query.actor),
            Arg::Str(query.effect),
            Arg::Str(query.source_kind),
            Arg::Str(query.source_status),
            Arg::Str(query.storage_engine),
            Arg::Str(query.dialect),
            Arg::Bool(query.saves_result),
            Arg::Str(query.reference_status),
        ],
    )
}

enum Arg<'a> {
    Str(&'a str),
    Bool(bool),
    Int(u64),
}

/// Evaluates a policy module and calls its `decide` function, which must
/// return `(allowed, reason)`.
fn evaluate(name: &str, source: &str, arguments: &[Arg<'_>]) -> Result<Decision> {
    let ast = AstModule::parse(name, source.to_owned(), &Dialect::Standard)
        .map_err(|error| error.into_anyhow())?;
    Module::with_temp_heap(|module| {
        let mut evaluator = Evaluator::new(&module);
        evaluator
            .eval_module(ast, &Globals::standard())
            .map_err(|error| error.into_anyhow())?;
        let function = module
            .get("decide")
            .context("missing Starlark decide function")?;
        let heap = module.heap();
        let arguments: Vec<_> = arguments
            .iter()
            .map(|argument| match argument {
                Arg::Str(value) => heap.alloc(*value),
                Arg::Bool(value) => heap.alloc(*value),
                Arg::Int(value) => heap.alloc(*value),
            })
            .collect();
        let value = evaluator
            .eval_function(function, &arguments, &[])
            .map_err(|error| error.into_anyhow())?;
        let (allowed, reason): (bool, String) = serde_json::from_value(value.to_json_value()?)?;
        Ok(Decision { allowed, reason })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn component_policy_requires_an_approved_release_and_known_actor() -> Result<()> {
        assert!(decide_component("wallace", "derive_artifact", "approved")?.allowed);
        assert!(!decide_component("wallace", "derive_artifact", "revoked")?.allowed);
        assert!(!decide_component("stranger", "derive_artifact", "approved")?.allowed);
        assert!(!decide_component("human", "write_dataset", "approved")?.allowed);
        assert!(decide("human", "write_dataset", false, false)?.allowed);
        assert!(decide("wallace", "read_records", false, false)?.allowed);
        assert!(!decide("wallace", "query_dataset", false, false)?.allowed);
        Ok(())
    }

    #[test]
    fn query_policy_allows_only_published_sources_in_known_dialects() -> Result<()> {
        let allowed = Query {
            actor: "wallace",
            effect: "query_dataset",
            source_kind: "revision",
            source_status: "published",
            storage_engine: "duckdb",
            dialect: "duckdb",
            saves_result: false,
            reference_status: "",
        };
        assert!(decide_query(&allowed)?.allowed);
        let result = Query {
            source_kind: "result",
            source_status: "saved",
            storage_engine: "parquet",
            saves_result: true,
            ..allowed
        };
        assert!(decide_query(&result)?.allowed);
        let linked = Query {
            reference_status: "published",
            ..result
        };
        assert!(decide_query(&linked)?.allowed);
        for denied in [
            Query {
                reference_status: "staging",
                ..linked
            },
            Query {
                actor: "stranger",
                ..allowed
            },
            Query {
                effect: "write_dataset",
                ..allowed
            },
            Query {
                source_status: "staging",
                ..allowed
            },
            Query {
                source_status: "published",
                ..result
            },
            Query {
                source_kind: "table",
                ..allowed
            },
            Query {
                storage_engine: "",
                ..allowed
            },
            Query {
                dialect: "postgres",
                ..allowed
            },
        ] {
            assert!(!decide_query(&denied)?.allowed);
        }
        Ok(())
    }

    #[test]
    fn dataset_policy_allows_only_pinned_appends() -> Result<()> {
        let sha = "a".repeat(64);
        let allowed = Publication {
            actor: "wallace",
            operation: "append",
            definition_status: "validated",
            scope: "1980",
            source_sha256: &sha,
            normalizer: "fec-pipe-lines@sha256:00",
            full_requested: true,
            full_granted: true,
        };
        assert!(decide_publication(&allowed)?.allowed);
        for denied in [
            Publication {
                operation: "replace",
                ..allowed
            },
            Publication {
                operation: "delete",
                ..allowed
            },
            Publication {
                definition_status: "rejected",
                ..allowed
            },
            Publication {
                scope: "",
                ..allowed
            },
            Publication {
                source_sha256: "",
                ..allowed
            },
            Publication {
                normalizer: "",
                ..allowed
            },
            Publication {
                full_granted: false,
                ..allowed
            },
            Publication {
                actor: "stranger",
                ..allowed
            },
        ] {
            assert!(!decide_publication(&denied)?.allowed);
        }
        Ok(())
    }
}
