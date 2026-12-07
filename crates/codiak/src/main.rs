//! # codiak — application entry point and composition root
//!
//! **Status: scaffold only.** This binary currently does nothing and exits
//! successfully. No application behavior is implemented.
//!
//! ## Purpose
//!
//! `codiak` assembles the system. It is intended to become responsible for:
//!
//! - Application initialization.
//! - Configuration.
//! - Dependency construction.
//! - Subsystem lifecycle management.
//! - Startup and graceful shutdown.
//!
//! ## Ownership
//!
//! Owns process-level concerns only: configuration loading and the wiring of
//! subsystems. It does not own domain behavior or durable operational state;
//! those belong to the subsystem crates (principally `cpm`).
//!
//! ## Boundaries
//!
//! - Permitted internal dependencies: any application crate it needs to
//!   assemble. Dependencies are added only when composition requires them.
//! - Should contain minimal application logic. Logic that appears here and is
//!   not about assembling or running the system belongs in a subsystem crate.
//!
//! See `ARCHITECTURE.md` at the repository root.

fn main() {}
