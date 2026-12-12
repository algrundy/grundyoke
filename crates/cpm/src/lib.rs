//! # cpm — Codiak Project Manager
//!
//! **Status: partial.** Implements local runs, policy-gated attempts, the FEC
//! INDIV import, table definitions with append-only dataset revisions and
//! links (see `datasets.rs`), and operator-registered Vact component calls
//! (see `components.rs`). Projects, objectives, recipes, retries, and cancellation
//! are not implemented.
//!
//! ## Purpose
//!
//! CPM is intended to be the authoritative operational subsystem of Codiak,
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

mod components;
mod datasets;
mod local;
mod services;

pub use components::{read_artifact, releases};
pub use cruntime::vact::{DEFAULT_LIMITS, HostConfig, HostStats};
pub use local::{Actor, Coordinator, Run, cancel, inspect};
