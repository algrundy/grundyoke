//! # crules — declarative rule and recipe evaluation
//!
//! **Status: scaffold only.** This crate contains no implementation and has
//! no Starlark dependency. Starlark is the selected initial language direction.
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
