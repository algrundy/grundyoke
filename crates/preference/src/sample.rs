//! Thompson selection from a Dirichlet posterior.
//!
//! Drawing `y_i ~ Gamma(c_i, 1)` and normalising gives a Dirichlet sample.
//! The normalisation does not change which entry is largest, so it is
//! skipped. The result is exactly a Thompson step: the chosen tool is the one
//! that would win under one plausible set of transition probabilities. That
//! set is drawn fresh on every call.
//!
//! Determinism: the caller supplies the RNG, and the Gamma draws are made in
//! `entries` order. The same posterior and the same seeded RNG therefore give
//! the same choices. This holds within one locked version of `rand` and
//! `rand_distr`; `tests/determinism.rs` pins a reference sequence so that a
//! dependency bump that changes the stream is noticed.

use rand::Rng;
use rand_distr::{Distribution, Gamma};

use crate::{Error, Posterior, Result};

impl Posterior {
    /// Thompson-samples one tool.
    ///
    /// # Panics
    /// If the posterior is empty or a concentration is not finite or not
    /// positive. A posterior built by [`crate::Corpus`] never has either
    /// problem. Use [`Posterior::try_sample`] for a hand-built one.
    pub fn sample<R: Rng + ?Sized>(&self, rng: &mut R) -> &str {
        match self.try_sample(rng) {
            Ok(tool) => tool,
            Err(e) => panic!("{e}"),
        }
    }

    /// Like [`Posterior::sample`], but returns an error instead of panicking.
    /// If two draws tie, the earlier entry wins.
    pub fn try_sample<R: Rng + ?Sized>(&self, rng: &mut R) -> Result<&str> {
        let mut best: Option<(&str, f64)> = None;
        for (tool, c) in &self.entries {
            let gamma = Gamma::new(*c, 1.0).map_err(|e| {
                Error::InvalidPosterior(format!("concentration {c} for {tool:?}: {e}"))
            })?;
            let y = gamma.sample(rng);
            if best.is_none_or(|(_, b)| y > b) {
                best = Some((tool, y));
            }
        }
        best.map(|(t, _)| t)
            .ok_or_else(|| Error::InvalidPosterior("no entries".into()))
    }

    /// The posterior mean of each tool's transition probability,
    /// `c_i / sum(c)`, in `entries` order.
    ///
    /// The mean is for display. Selection must use [`Posterior::sample`]:
    /// picking the tool with the largest mean never explores.
    pub fn probabilities(&self) -> Vec<(String, f64)> {
        let total: f64 = self.entries.iter().map(|(_, c)| c).sum();
        self.entries
            .iter()
            .map(|(t, c)| (t.clone(), c / total))
            .collect()
    }
}

impl Posterior {
    /// Marginal of one categorical draw from a Dirichlet sample (0015).
    pub fn probability_match<R: Rng + ?Sized>(&self, rng: &mut R) -> Result<&str> {
        if self.entries.iter().any(|(_, c)| !c.is_finite() || *c <= 0.) {
            return Err(Error::InvalidPosterior(
                "expected positive finite concentrations".into(),
            ));
        }
        let weights =
            rand::distr::weighted::WeightedIndex::new(self.entries.iter().map(|(_, c)| *c))
                .map_err(|e| Error::InvalidPosterior(e.to_string()))?;
        Ok(&self.entries[weights.sample(rng)].0)
    }
}
