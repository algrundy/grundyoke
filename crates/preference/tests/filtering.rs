//! Which rows count as evidence: the verdict, the model, the environment,
//! and the state. Also checks that a corpus breaking the trace contract is
//! refused.

mod common;
use common::*;

use preference::{Corpus, Error, Outcome, State};

fn a_ok() -> State {
    State::after("A", Outcome::Ok)
}

/// Spec test 5: failure, abandoned and NULL verdicts contribute nothing.
#[test]
fn only_successful_runs_count() {
    let p = open("verdicts.parquet")
        .posterior(&a_ok(), &config("model-a", &["B", "C"]))
        .unwrap();
    assert_eq!(
        p.entries,
        vec![("B".to_string(), 2.0), ("C".to_string(), 1.0)]
    );
}

/// Spec test 6: model-b's rows do not affect model-a's posterior.
#[test]
fn models_are_isolated() {
    let corpus = open("models.parquet");
    let a = corpus
        .posterior(&a_ok(), &config("model-a", &["B", "C"]))
        .unwrap();
    let b = corpus
        .posterior(&a_ok(), &config("model-b", &["B", "C"]))
        .unwrap();
    assert_eq!(
        a.entries,
        vec![("B".to_string(), 3.0), ("C".to_string(), 2.0)]
    );
    assert_eq!(
        b.entries,
        vec![("B".to_string(), 3.0), ("C".to_string(), 4.0)]
    );
}

/// Spec test 6, second half: the only way to pool is to name the other
/// models in `posterior_pooled`.
#[test]
fn pooling_is_explicit() {
    let corpus = open("models.parquet");
    let cfg = config("model-a", &["B", "C"]);
    let pooled = corpus
        .posterior_pooled(&a_ok(), &cfg, &tools(&["model-b"]))
        .unwrap();
    assert_eq!(
        pooled.entries,
        vec![("B".to_string(), 5.0), ("C".to_string(), 5.0)]
    );

    // Naming no other model, or only the primary one, is the same as not pooling.
    let single = corpus.posterior(&a_ok(), &cfg).unwrap();
    assert_eq!(corpus.posterior_pooled(&a_ok(), &cfg, &[]).unwrap(), single);
    assert_eq!(
        corpus
            .posterior_pooled(&a_ok(), &cfg, &tools(&["model-a"]))
            .unwrap(),
        single
    );
}

#[test]
fn env_filter_narrows_and_none_means_all() {
    let corpus = open("models.parquet");
    let mut cfg = config("model-a", &["B", "C"]);
    cfg.env_id = Some("env-1".into());
    let p = corpus.posterior(&a_ok(), &cfg).unwrap();
    assert_eq!(
        p.entries,
        vec![("B".to_string(), 3.0), ("C".to_string(), 1.0)]
    );
}

#[test]
fn run_start_matches_null_from_tool() {
    let p = open("thin.parquet")
        .posterior(&State::start(), &config("model-a", &["A", "B"]))
        .unwrap();
    assert_eq!(
        p.entries,
        vec![("A".to_string(), 2.0), ("B".to_string(), 1.0)]
    );
}

/// A tool observed but not listed as known is reported, not sampled.
#[test]
fn unknown_observed_tools_are_reported() {
    let p = open("models.parquet")
        .posterior(&a_ok(), &config("model-a", &["B"]))
        .unwrap();
    assert_eq!(p.entries, vec![("B".to_string(), 3.0)]);
    assert_eq!(p.unknown, vec![("C".to_string(), 1.0)]);
}

#[test]
fn null_model_id_breaks_the_contract() {
    match Corpus::open(&fixture("null_model.parquet")) {
        Err(Error::NullRequired {
            column: "model_id",
            rows: 1,
        }) => {}
        Err(e) => panic!("wrong error: {e}"),
        Ok(_) => panic!("a corpus with a NULL model_id must be refused"),
    }
}

#[test]
fn a_glob_matching_nothing_is_an_error() {
    assert!(matches!(
        Corpus::open(&fixture("no-such-*.parquet")),
        Err(Error::Duckdb(_))
    ));
}

#[test]
fn a_glob_spans_batches() {
    // The thin and decay batches both have A:ok -> B for model-a: 2 + (1 + 0.99^69).
    // DuckDB globs support *, ?, [..] and **, but not {a,b} alternation.
    let corpus = Corpus::open(&fixture("[dt]*.parquet")).unwrap();
    let c = concentration(
        &corpus
            .posterior(&a_ok(), &config("model-a", &["B"]))
            .unwrap(),
        "B",
    );
    assert!(
        (c - (1.0 + 2.0 + 1.0 + 0.99f64.powi(69))).abs() < 1e-9,
        "{c}"
    );
}

#[test]
fn invalid_config_is_rejected() {
    let corpus = open("thin.parquet");
    let bad = [
        {
            let mut c = config("model-a", &["B"]);
            c.alpha = 0.0;
            c
        },
        {
            let mut c = config("model-a", &["B"]);
            c.decay = 0.0;
            c
        },
        {
            let mut c = config("model-a", &["B"]);
            c.decay = 1.5;
            c
        },
        {
            let mut c = config("model-a", &["B"]);
            c.lambda = -1.0;
            c
        },
        config("", &["B"]),
        config("model-a", &[]),
        config("model-a", &["B", "B"]),
    ];
    for cfg in bad {
        assert!(
            matches!(
                corpus.posterior(&a_ok(), &cfg),
                Err(Error::InvalidConfig(_))
            ),
            "{cfg:?}"
        );
    }
}
