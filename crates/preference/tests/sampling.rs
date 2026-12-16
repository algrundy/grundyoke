//! Thompson selection. For two entries, the win rate of argmax over Gamma
//! draws has a closed form. For concentrations [a, 1], the first tool's share
//! is p ~ Beta(a, 1), and the second tool wins when p < 1/2, which has
//! probability (1/2)^a. These tests assert those rates. They do not assert
//! the posterior mean: Thompson's win rate is P(a tool's sampled share is the
//! largest), and that is not the tool's mean share.

mod common;
use common::*;

use preference::{Error, State};

const DRAWS: usize = 10_000;

/// Spec test 1, corrected. With [9, 1] the mean is 0.9. Thompson picks the
/// first tool with probability 1 - 0.5^9 = 0.998. (The spec's "90% ± 2%" is
/// the mean, which `probabilities` reports.)
#[test]
fn convergence() {
    let p = hand_built(&[("A", 9.0), ("B", 1.0)]);
    assert_eq!(p.probabilities()[0].1, 0.9);

    let rates = win_rates(&p, DRAWS, 1);
    let expected = 1.0 - 0.5f64.powi(9);
    assert!(
        (rates[0] - expected).abs() < 0.003,
        "A won {}, expected ~{expected:.4}",
        rates[0]
    );
    assert!(rates[1] > 0.0, "B must still be sampled occasionally");
}

/// Spec test 2. With no observations, every known tool gets exactly alpha
/// and they win equally often.
#[test]
fn cold_start() {
    let corpus = open("thin.parquet");
    let cfg = config("model-a", &["t1", "t2", "t3", "t4", "t5"]);
    let p = corpus
        .posterior(&State::after("Z", preference::Outcome::Ok), &cfg)
        .unwrap();

    assert_eq!(p.entries.len(), 5);
    assert!(
        p.entries.iter().all(|(_, c)| *c == cfg.alpha),
        "{:?}",
        p.entries
    );
    for (i, r) in win_rates(&p, DRAWS, 2).into_iter().enumerate() {
        assert!((r - 0.2).abs() < 0.02, "tool {i} won {r}");
    }
}

/// Spec test 3, corrected. Two observations of A -> B give [3, 1]. C should
/// win (1/2)^3 = 12.5% of the time. That excludes greedy selection on the
/// mean (C never wins). It also excludes probability matching on the mean (C
/// wins 25%), so the band is two-sided.
#[test]
fn exploration_under_thin_evidence() {
    let corpus = open("thin.parquet");
    let p = corpus
        .posterior(
            &State::after("A", preference::Outcome::Ok),
            &config("model-a", &["B", "C"]),
        )
        .unwrap();
    assert_eq!(
        p.entries,
        vec![("B".to_string(), 3.0), ("C".to_string(), 1.0)]
    );

    let c = win_rates(&p, DRAWS, 3)[1];
    assert!((0.11..=0.14).contains(&c), "C won {c}, expected ~0.125");
}

#[test]
fn probabilities_are_normalised_means() {
    let p = hand_built(&[("B", 3.0), ("C", 1.0)]);
    assert_eq!(
        p.probabilities(),
        vec![("B".to_string(), 0.75), ("C".to_string(), 0.25)]
    );
}

#[test]
fn unsampleable_posteriors_are_errors() {
    use rand::SeedableRng;
    let mut rng = rand::rngs::StdRng::seed_from_u64(0);
    assert!(matches!(
        hand_built(&[]).try_sample(&mut rng),
        Err(Error::InvalidPosterior(_))
    ));
    assert!(matches!(
        hand_built(&[("A", 0.0)]).try_sample(&mut rng),
        Err(Error::InvalidPosterior(_))
    ));
    assert!(matches!(
        hand_built(&[("A", f64::NAN)]).try_sample(&mut rng),
        Err(Error::InvalidPosterior(_))
    ));
}
