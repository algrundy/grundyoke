//! Shared test helpers. Fixtures are described in `fixtures/fixtures.sql`.
#![allow(dead_code)]

use preference::{Corpus, Posterior, PosteriorConfig};
use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;

/// T0, the reference time every fixture is written around.
pub fn t0() -> OffsetDateTime {
    OffsetDateTime::parse("2026-12-01T00:00:00Z", &Rfc3339).unwrap()
}

pub fn fixture(name: &str) -> String {
    format!("{}/tests/fixtures/{name}", env!("CARGO_MANIFEST_DIR"))
}

pub fn open(name: &str) -> Corpus {
    Corpus::open(&fixture(name)).unwrap_or_else(|e| panic!("open {name}: {e}"))
}

pub fn tools(names: &[&str]) -> Vec<String> {
    names.iter().map(|s| s.to_string()).collect()
}

pub fn config(model: &str, known: &[&str]) -> PosteriorConfig {
    PosteriorConfig::new(model, tools(known), t0())
}

pub fn concentration(p: &Posterior, tool: &str) -> f64 {
    p.entries
        .iter()
        .find(|(t, _)| t == tool)
        .unwrap_or_else(|| panic!("no entry {tool}"))
        .1
}

pub fn hand_built(entries: &[(&str, f64)]) -> Posterior {
    Posterior {
        entries: entries.iter().map(|(t, c)| (t.to_string(), *c)).collect(),
        unknown: vec![],
    }
}

/// The fraction of `n` seeded draws that pick each entry, in entry order.
pub fn win_rates(p: &Posterior, n: usize, seed: u64) -> Vec<f64> {
    use rand::SeedableRng;
    let mut rng = rand::rngs::StdRng::seed_from_u64(seed);
    let mut wins = vec![0usize; p.entries.len()];
    for _ in 0..n {
        let chosen = p.sample(&mut rng);
        wins[p.entries.iter().position(|(t, _)| t == chosen).unwrap()] += 1;
    }
    wins.into_iter().map(|w| w as f64 / n as f64).collect()
}
