//! Spec test 7: replay. The same seed, posterior and config must give the
//! same selections.

mod common;
use common::*;

use preference::{Outcome, Posterior, State};
use rand::SeedableRng;
use rand::rngs::StdRng;

fn selections(p: &Posterior, seed: u64, n: usize) -> Vec<String> {
    let mut rng = StdRng::seed_from_u64(seed);
    (0..n).map(|_| p.sample(&mut rng).to_owned()).collect()
}

fn thin_posterior() -> Posterior {
    // A fresh corpus and config each call, so that nothing is shared between runs.
    open("thin.parquet")
        .posterior(
            &State::after("A", Outcome::Ok),
            &config("model-a", &["B", "C", "D"]),
        )
        .unwrap()
}

#[test]
fn same_seed_same_posterior_same_selections() {
    let (p1, p2) = (thin_posterior(), thin_posterior());
    assert_eq!(p1, p2);
    assert_eq!(selections(&p1, 42, 1_000), selections(&p2, 42, 1_000));
}

#[test]
fn different_seed_different_selections() {
    let p = thin_posterior();
    assert_ne!(selections(&p, 42, 1_000), selections(&p, 43, 1_000));
}

/// Pins the first selections for seed 42 against the locked `rand` and
/// `rand_distr`. If this fails after a dependency update, the RNG stream has
/// changed, and replays recorded before the update will not reproduce.
/// Update the constant only after deciding that this is acceptable.
#[test]
fn reference_sequence_is_stable() {
    const REFERENCE: &str = "BDCBDBBBBBBBBBBBBBBBDBDBBDCCBCCB";
    let got: Vec<String> = selections(&thin_posterior(), 42, 32);
    assert_eq!(got.join(""), REFERENCE);
}
