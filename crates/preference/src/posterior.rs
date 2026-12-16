//! Turning summed observation weights into Dirichlet concentrations.
//!
//! ```text
//! weight(obs)            = decay^(age_days) * (1.0 / run_cost)^lambda
//! concentration(to_tool) = alpha + sum of weight(obs) for that to_tool
//! ```
//!
//! `age_days = (now - observed_at)` in fractional days. Observations after
//! `now` are excluded. A replay at a historical `now` then sees only the
//! evidence that existed at that time, and a future row can never get a
//! weight above 1. The SQL that computes the weights is in `corpus.rs`.

use std::collections::{BTreeMap, HashSet};

use time::OffsetDateTime;

use crate::{Error, Posterior, Result};

#[derive(Debug, Clone, PartialEq)]
pub struct PosteriorConfig {
    /// The prior concentration given to every known tool. Must be > 0.
    pub alpha: f64,
    /// The weight multiplier per day of age, in (0, 1]. A value of 1 means no decay.
    pub decay: f64,
    /// The leanness exponent: a run's weight is scaled by `(1/run_cost)^lambda`.
    /// 0 turns it off, which is the default. Must be >= 0 and finite.
    pub lambda: f64,
    /// The model whose behaviour is learned. Required. Rows from other models
    /// are excluded unless you call [`crate::Corpus::posterior_pooled`].
    pub model_id: String,
    /// `None` uses every environment. `Some(env)` uses only that environment.
    pub env_id: Option<String>,
    /// The candidate next tools, in sampling order. Every tool gets `alpha`,
    /// whether it has been seen or not.
    pub known_tools: Vec<String>,
    /// The reference time for decay. It is always explicit; the system clock
    /// is never read.
    pub now: OffsetDateTime,
}

impl PosteriorConfig {
    /// The defaults from the spec: alpha 1.0, decay 0.99 per day, lambda 0,
    /// and all environments.
    pub fn new(model_id: impl Into<String>, known_tools: Vec<String>, now: OffsetDateTime) -> Self {
        PosteriorConfig {
            alpha: 1.0,
            decay: 0.99,
            lambda: 0.0,
            model_id: model_id.into(),
            env_id: None,
            known_tools,
            now,
        }
    }

    pub fn validate(&self) -> Result<()> {
        let bad = |m: String| Err(Error::InvalidConfig(m));
        if !(self.alpha.is_finite() && self.alpha > 0.0) {
            return bad(format!("alpha must be finite and > 0, got {}", self.alpha));
        }
        if !(self.decay > 0.0 && self.decay <= 1.0) {
            return bad(format!("decay must be in (0, 1], got {}", self.decay));
        }
        if !(self.lambda.is_finite() && self.lambda >= 0.0) {
            return bad(format!(
                "lambda must be finite and >= 0, got {}",
                self.lambda
            ));
        }
        if self.model_id.is_empty() {
            return bad("model_id must not be empty".into());
        }
        if self.known_tools.is_empty() {
            return bad("known_tools must not be empty".into());
        }
        let mut seen = HashSet::new();
        for t in &self.known_tools {
            if !seen.insert(t) {
                return bad(format!("known_tools lists {t:?} twice"));
            }
        }
        Ok(())
    }

    /// `now` in Unix microseconds. This is the same unit as DuckDB's `epoch_us`.
    pub(crate) fn now_us(&self) -> i64 {
        (self.now.unix_timestamp_nanos() / 1_000) as i64
    }

    /// Builds a posterior from the summed weight of each observed `to_tool`.
    pub(crate) fn assemble(&self, observed: BTreeMap<String, f64>) -> Posterior {
        let mut observed = observed;
        let entries = self
            .known_tools
            .iter()
            .map(|t| (t.clone(), self.alpha + observed.remove(t).unwrap_or(0.0)))
            .collect();
        Posterior {
            entries,
            unknown: observed.into_iter().collect(),
        }
    }
}
