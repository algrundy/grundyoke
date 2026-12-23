//! # cruntime — capability execution environment
//!
//! **Status: partial.** Hosts the FEC tooling (`fec`: acquisition,
//! documentation, the INDIV parser, the line normalizer, and proposal checks),
//! analytical storage and pluggable sandboxed read-only query executors
//! (`analytical`, with DuckDB as the one installed dialect), and
//! released signed components (`vact`) with Wasmtime. Native adapters are
//! not implemented. The external service adapter was removed under decision
//! 0016.
//!
//! ## Purpose
//!
//! Cruntime is intended to execute authorized work:
//!
//! - WASM component hosting.
//! - Component loading and registration.
//! - Capability invocation.
//! - Host-provided resources.
//! - Resource limits and execution isolation.
//! - Shared resource pools and caches.
//! - Native capability and service adapters.
//!
//! ## Ownership
//!
//! Owns live execution resources only: loaded components, host resource pools,
//! caches, and in-flight invocations. This state is not durable and not
//! authoritative; if the process stops, CPM's durable record decides what
//! happens next.
//!
//! ## Boundaries
//!
//! - Permitted internal dependencies: `sact`.
//! - Executes work that CPM has already authorized. Does not own project
//!   objectives, durable job state, or investigative planning.
//! - The capability contract (from `sact`) is the same whether a capability is
//!   implemented as a WASM component, a native library, or an independently
//!   managed service reached through an adapter.
//!
//! See `ARCHITECTURE.md` at the repository root.

pub mod analytical;
pub mod fec;
pub mod sec;
pub mod vact;
