//! Time decay and the leanness exponent. Every expected value is
//! `alpha + sum(decay^age_days * (1/run_cost)^lambda)` over the rows in
//! `decay.parquet` that are not in the future.

mod common;
use common::*;

use preference::{Outcome, State};

fn a_ok() -> State {
    State::after("A", Outcome::Ok)
}

/// Spec test 4: an observation 69 days old counts about half.
#[test]
fn sixty_nine_days_is_about_half() {
    let cfg = config("model-a", &["B"]);
    let c = concentration(
        &open("decay.parquet").posterior(&a_ok(), &cfg).unwrap(),
        "B",
    );

    // alpha + the observation at now (1) + the 69-day-old observation.
    let old = c - cfg.alpha - 1.0;
    assert!((old - 0.99f64.powi(69)).abs() < 1e-9, "old weight {old}");
    assert!(
        (old / 0.5 - 1.0).abs() < 0.01,
        "old weight {old} is not within 1% of half"
    );
}

/// A row observed after `now` is not evidence yet. Moving `now` forward one
/// day ages the other rows by one day and brings that row in.
#[test]
fn future_rows_are_excluded_until_now_reaches_them() {
    let corpus = open("decay.parquet");
    let mut cfg = config("model-a", &["B"]);
    cfg.now = t0() + time::Duration::days(1);
    let c = concentration(&corpus.posterior(&a_ok(), &cfg).unwrap(), "B");
    let expected = 1.0 + 0.99f64.powi(70) + 0.99 + 1.0;
    assert!((c - expected).abs() < 1e-9, "{c} != {expected}");
}

#[test]
fn decay_of_one_turns_decay_off() {
    let mut cfg = config("model-a", &["B"]);
    cfg.decay = 1.0;
    let c = concentration(
        &open("decay.parquet").posterior(&a_ok(), &cfg).unwrap(),
        "B",
    );
    assert_eq!(c, 3.0);
}

/// With lambda = 1, each run's weight is divided by its cost (4).
#[test]
fn lambda_scales_by_inverse_run_cost() {
    let mut cfg = config("model-a", &["B"]);
    cfg.lambda = 1.0;
    let c = concentration(
        &open("decay.parquet").posterior(&a_ok(), &cfg).unwrap(),
        "B",
    );
    let expected = 1.0 + (1.0 + 0.99f64.powi(69)) / 4.0;
    assert!((c - expected).abs() < 1e-9, "{c} != {expected}");
}
