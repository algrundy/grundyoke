//! # `preference`: which tool to call next, learned from grundy-sim traces
//!
//! For a given state (the previous tool and how it ended), this crate builds a
//! Dirichlet posterior over the next tool from successful runs. It then picks
//! one tool by Thompson sampling. The crate is pure CPU: it has no model
//! client, no network and no async code, and nothing in it reads the system
//! clock.
//!
//! ## Boundaries
//!
//! - **Input is a file format.** grundy-sim writes run traces as Parquet, one
//!   row per transition. This crate reads them in place with an in-memory
//!   DuckDB (`read_parquet`). It does not import, copy or write anything, and
//!   no Grundyoke state directory is involved. The trace schema is documented in
//!   `docs/runbooks/components/preference.md`.
//! - **Owned state: none.** The Parquet corpus is the source of truth. A
//!   [`Corpus`] is a read-only view of it that lasts as long as the value.
//! - **Internal dependencies: none.** Nothing in Grundyoke depends on this crate
//!   yet. See decision 0010.
//!
//! ## Control flow
//!
//! 1. [`Corpus::open`] binds a Parquet glob and checks the required columns.
//! 2. [`Corpus::posterior`] runs one `GROUP BY to_tool` query. It is filtered
//!    by state, by exactly one `model_id`, optionally by `env_id`, and by
//!    `run_verdict = 'success'`. Each row's weight is
//!    `decay^age_days * (1/run_cost)^lambda`. [`PosteriorConfig`] turns the
//!    summed weights into concentrations.
//! 3. [`Posterior::sample`] draws one Gamma variate per tool from an RNG that
//!    the caller supplies, and returns the tool with the largest draw.
//!
//! Pooling more than one model is deliberately a separate call,
//! [`Corpus::posterior_pooled`].

mod corpus;
mod posterior;
mod sample;
mod types;

pub use corpus::Corpus;
pub use posterior::PosteriorConfig;
pub use types::{Outcome, Posterior, State, Verdict};

/// Everything that can go wrong. Failures are surfaced, never papered over:
/// a corpus that breaks the trace contract is an error, not an empty result.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// DuckDB failed. This includes a glob that matches no files and a
    /// required column that is missing.
    #[error("duckdb: {0}")]
    Duckdb(#[from] duckdb::Error),

    /// A column that the trace schema requires on every row is NULL in some rows.
    #[error("corpus breaks the trace schema: {rows} row(s) have NULL `{column}`")]
    NullRequired { column: &'static str, rows: u64 },

    /// `lambda` is non-zero but some matching rows have no usable `run_cost`.
    #[error(
        "lambda = {lambda} needs a positive run_cost, but {rows} matching row(s) have NULL or non-positive run_cost"
    )]
    InvalidRunCost { lambda: f64, rows: u64 },

    /// The configuration is unusable (see [`PosteriorConfig::validate`]).
    #[error("invalid posterior config: {0}")]
    InvalidConfig(String),

    /// A posterior that cannot be sampled: it is empty, or it has a
    /// concentration that is not finite or not positive.
    #[error("cannot sample posterior: {0}")]
    InvalidPosterior(String),

    /// A string that is not a valid [`Outcome`] or [`State`].
    #[error("cannot parse {what} from {input:?}")]
    Parse { what: &'static str, input: String },
}

pub type Result<T> = std::result::Result<T, Error>;
