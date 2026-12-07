//! # cmcp — Model Context Protocol interface
//!
//! **Status: scaffold only.** This crate contains no implementation and no
//! MCP server.
//!
//! ## Purpose
//!
//! CMCP is intended to expose Codiak to agents over MCP:
//!
//! - Agent-facing capability discovery.
//! - Tool and resource exposure.
//! - Job submission.
//! - Project state inspection.
//! - Recipe and policy discovery.
//! - Execution result retrieval.
//!
//! ## Ownership
//!
//! Owns protocol translation only. It owns no operational state.
//!
//! ## Boundaries
//!
//! - Permitted internal dependencies: `cpm`, `sact`.
//! - CMCP is an interface to Codiak, not a separate implementation of its
//!   application logic. Every operation is carried out by CPM.
//! - Must not bypass CPM or maintain competing operational state.
//!
//! See `ARCHITECTURE.md` at the repository root.
