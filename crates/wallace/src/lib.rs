//! # wallace — cognitive architecture and agent lifecycle
//!
//! **Status: scaffold only.** This crate contains no implementation. The
//! cognitive architecture has deliberately not been designed or formalized.
//!
//! ## Purpose
//!
//! Possible future responsibilities include:
//!
//! - Model-independent inference interfaces.
//! - Persistent memory.
//! - Context construction.
//! - Planning and action selection.
//! - Knowledge representation.
//! - Beliefs and uncertainty.
//! - Objective evaluation.
//! - Procedural knowledge.
//! - Learning and behavioral adaptation.
//!
//! Wallace is not the same thing as an LLM. Inference models are replaceable
//! capabilities within Wallace's broader architecture.
//!
//! ## Ownership
//!
//! Owns Wallace's decision-making: how to pursue an objective within the
//! permissions it has been given. It does not own whether work is
//! permitted, or the durable record of executed work; both belong to CPM.
//!
//! ## Boundaries
//!
//! - Permitted internal dependencies: `sact` and an MCP client interface.
//!   Which crate provides that client interface has not been decided (see
//!   `ARCHITECTURE.md`, open questions).
//! - Works within rules and permissions that are enforced from outside
//!   Wallace, while keeping the ability to choose how objectives are pursued.
//! - Uses the same operational interfaces as other agents and human
//!   operators. Must not manipulate CPM's internal state directly.
//!
//! See `ARCHITECTURE.md` at the repository root.
