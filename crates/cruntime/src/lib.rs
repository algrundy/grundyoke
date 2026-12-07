//! # cruntime — capability execution environment
//!
//! **Status: scaffold only.** This crate contains no implementation and has
//! no WASM runtime dependency.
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
