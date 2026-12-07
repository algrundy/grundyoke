//! # sact — shared capability contracts and action semantics
//!
//! **Status: scaffold only.** This crate contains no implementation.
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
