//! # cpm — Grundyoke Project Manager
//!
//! **Status: partial.** Implements local runs, policy-gated attempts, the FEC
//! INDIV import, table definitions with append-only dataset revisions and
//! links (see `datasets.rs`), read-only queries of published revisions and
//! saved results (see `queries.rs`), saved results and saved queries (see
//! `results.rs`), bounded run views (see `runs.rs`), operator-registered Vact
//! component calls (see `components.rs`). External service calls were
//! removed under decision 0016; their recorded bindings and calls stay
//! readable through `inspect`. Projects, objectives, recipes, and retries are
//! not implemented. Cancellation is recorded by `cancel`.
//!
//! ## Purpose
//!
//! CPM is intended to be the authoritative operational subsystem of Grundyoke,
//! responsible for:
//!
//! - Projects, objectives, and tasks.
//! - Job submission and execution supervision.
//! - Durable execution state.
//! - Recovery, retries, and cancellation.
//! - Recipe and policy registration.
//! - Artifacts, evidence, and execution history.
//! - Authorization and operational constraints.
//!
//! CPM determines whether work is permissible and supervises its execution.
//! It does not determine which investigative actions are useful; that is the
//! concern of whoever submits the work (Wallace or a human).
//!
//! ## Ownership
//!
//! CPM is the single authoritative owner of durable operational state: jobs,
//! their progress, recovery state, and execution history. No other crate may
//! maintain a competing record of that state.
//!
//! ## Boundaries
//!
//! - Permitted internal dependencies: `sact`, `cruntime`, `crules`.
//! - Must remain domain-independent and usable without Wallace or an
//!   inference model.
//! - Uses `crules` to evaluate rules, recipes, and policies, and is
//!   responsible for enforcing the results.
//! - Uses `cruntime` to execute work it has authorized.
//!
//! See `ARCHITECTURE.md` at the repository root.

#[cfg(test)]
mod bounds;
mod components;
mod context;
mod datasets;
mod diagnostics;
mod diagnostics_lineage;
mod diagnostics_review;
mod documents;
mod imports;
mod local;
mod memory;
pub use imports::{decide_import, imports};
pub use memory::{replay_target, thread_note};
mod queries;
mod results;
#[cfg(test)]
mod retired_imports;
#[cfg(test)]
mod retired_services;
mod runs;
mod sources;
pub use sources::{SourceAction, sources};
#[cfg(test)]
mod thread_isolation;
mod threads;
mod views;

pub use components::{ArtifactLookup, lookup_artifact, read_artifact, releases};
pub use cruntime::vact::{DEFAULT_LIMITS, HostConfig, HostStats};
pub use diagnostics::{
    DiagnosticsFilter, DiagnosticsSelection, diagnostics_attempt, diagnostics_export,
    diagnostics_report, diagnostics_thread,
};
pub use diagnostics_review::diagnostics_review;
pub use local::{Actor, Coordinator, Refusal, Run, cancel, inspect, recover, try_inspect};
pub use results::{dataset_catalog, result_page};
pub use runs::{run_inspect, run_list};
pub use threads::{Admission, Prompt, thread_change, thread_inspect, thread_list, thread_new};
pub use views::thread_save_view;

/// Read the same bounded records from MCP and the local CLI without a writer.
pub fn observe(
    state: &std::path::Path,
    name: &str,
    arguments: serde_json::Value,
) -> anyhow::Result<serde_json::Value> {
    use sact::Capability;
    match Capability::from_name(name) {
        Some(Capability::RunList) => run_list(state, &serde_json::from_value(arguments)?),
        Some(Capability::RunInspect) => run_inspect(state, &serde_json::from_value(arguments)?),
        Some(Capability::DatasetCatalog) => {
            dataset_catalog(state, &serde_json::from_value(arguments)?)
        }
        Some(Capability::ResultPage) => result_page(state, &serde_json::from_value(arguments)?),
        // Thread views are read-only but are not Wallace tools (decision 0018).
        None if name == "thread_list" => thread_list(state, &serde_json::from_value(arguments)?),
        None if name == "thread_inspect" => {
            thread_inspect(state, &serde_json::from_value(arguments)?)
        }
        // The observer is an operator surface: its catalogs are not scoped.
        Some(Capability::ViewCatalog) => views::catalog(
            &components::read_only(state)?,
            &serde_json::from_value(arguments)?,
            None,
        ),
        _ => anyhow::bail!(
            "this read-only observer serves only {}, thread_list, and thread_inspect",
            Capability::OBSERVE.map(Capability::name).join(", ")
        ),
    }
}

/// A built-in capability's contract, with the dialects this build's query
/// executors advertise.
pub fn contract(capability: sact::Capability) -> sact::contract::CapabilityContract {
    capability
        .contract()
        .advertise(&cruntime::analytical::query::installed().dialects())
}
