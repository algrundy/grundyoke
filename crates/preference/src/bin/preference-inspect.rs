//! `preference-inspect`: print a transition posterior so a person can read it.
//!
//! ```text
//! preference-inspect dump     --corpus <glob> --model <id> --state <state> [options]
//! preference-inspect simulate --corpus <glob> --model <id> --state <state> [--n 1000] [--seed 42] [options]
//!
//! <state>             ^ (run start) | tool:ok | tool:error | tool:- (NULL outcome)
//! --env <id>          only this environment (default: all)
//! --tools a,b,c       candidate tools in sampling order (default: every to_tool the model has used)
//! --now <rfc3339>     decay reference time (default: the model's latest observed_at in the corpus)
//! --alpha <f>         prior concentration (default 1.0)
//! --decay <f>         weight multiplier per day of age (default 0.99)
//! --lambda <f>        leanness exponent on 1/run_cost (default 0)
//! --pool-with <id>    also count this model's rows; repeatable; never implied
//! ```
//!
//! The default `--now` is read from the corpus, not from the clock. Re-running
//! on an old batch therefore gives the same table as it did when the batch
//! was new.

use std::process::ExitCode;

use preference::{Corpus, Posterior, PosteriorConfig, State};
use rand::SeedableRng;
use rand::rngs::StdRng;
use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;

const USAGE: &str = "usage: preference-inspect <dump|simulate> --corpus <glob> --model <id> --state <^|tool:ok|tool:error|tool:->
  [--env <id>] [--tools a,b,c] [--now <rfc3339>] [--alpha <f>] [--decay <f>] [--lambda <f>]
  [--pool-with <id>]...   simulate only: [--n <count>] [--seed <u64>]";

struct Args {
    command: String,
    corpus: String,
    model: String,
    state: State,
    env: Option<String>,
    tools: Option<Vec<String>>,
    now: Option<OffsetDateTime>,
    alpha: Option<f64>,
    decay: Option<f64>,
    lambda: Option<f64>,
    pool_with: Vec<String>,
    n: u64,
    seed: u64,
}

fn parse_args() -> Result<Args, String> {
    let mut it = std::env::args().skip(1);
    let command = it.next().ok_or("missing command")?;
    if command != "dump" && command != "simulate" {
        return Err(format!("unknown command {command:?}"));
    }
    let (mut corpus, mut model, mut state) = (None, None, None);
    let mut a = Args {
        command,
        corpus: String::new(),
        model: String::new(),
        state: State::start(),
        env: None,
        tools: None,
        now: None,
        alpha: None,
        decay: None,
        lambda: None,
        pool_with: Vec::new(),
        n: 1000,
        seed: 42,
    };
    while let Some(flag) = it.next() {
        let mut value = || it.next().ok_or_else(|| format!("{flag} needs a value"));
        let num = |v: String| v.parse::<f64>().map_err(|e| format!("{flag}: {e}"));
        match flag.as_str() {
            "--corpus" => corpus = Some(value()?),
            "--model" => model = Some(value()?),
            "--state" => state = Some(value()?.parse::<State>().map_err(|e| e.to_string())?),
            "--env" => a.env = Some(value()?),
            "--tools" => a.tools = Some(value()?.split(',').map(str::to_owned).collect()),
            "--now" => {
                a.now = Some(
                    OffsetDateTime::parse(&value()?, &Rfc3339)
                        .map_err(|e| format!("--now: {e}"))?,
                )
            }
            "--alpha" => a.alpha = Some(num(value()?)?),
            "--decay" => a.decay = Some(num(value()?)?),
            "--lambda" => a.lambda = Some(num(value()?)?),
            "--pool-with" => a.pool_with.push(value()?),
            "--n" => a.n = value()?.parse().map_err(|e| format!("--n: {e}"))?,
            "--seed" => a.seed = value()?.parse().map_err(|e| format!("--seed: {e}"))?,
            _ => return Err(format!("unknown flag {flag:?}")),
        }
    }
    a.corpus = corpus.ok_or("--corpus is required")?;
    a.model = model.ok_or("--model is required")?;
    a.state = state.ok_or("--state is required")?;
    Ok(a)
}

fn run(a: Args) -> Result<(), String> {
    let corpus = Corpus::open(&a.corpus).map_err(|e| e.to_string())?;
    let err = |e: preference::Error| e.to_string();

    let known_models = corpus.models().map_err(err)?;
    for m in std::iter::once(&a.model).chain(&a.pool_with) {
        if !known_models.contains(m) {
            return Err(format!(
                "model {m:?} has no rows in the corpus; models present: {}",
                known_models.join(", ")
            ));
        }
    }

    let (now, now_source) = match a.now {
        Some(t) => (t, "--now"),
        None => (
            corpus
                .latest_observation(&a.model)
                .map_err(err)?
                .expect("model has rows"),
            "latest observation",
        ),
    };
    let tools = match a.tools {
        Some(t) => t,
        None => corpus.tools(&a.model).map_err(err)?,
    };

    let mut cfg = PosteriorConfig::new(a.model.clone(), tools, now);
    cfg.env_id = a.env.clone();
    if let Some(v) = a.alpha {
        cfg.alpha = v;
    }
    if let Some(v) = a.decay {
        cfg.decay = v;
    }
    if let Some(v) = a.lambda {
        cfg.lambda = v;
    }

    let posterior = if a.pool_with.is_empty() {
        corpus.posterior(&a.state, &cfg)
    } else {
        corpus.posterior_pooled(&a.state, &cfg, &a.pool_with)
    }
    .map_err(err)?;

    println!("corpus  {}", corpus.glob());
    if a.pool_with.is_empty() {
        println!("model   {}", cfg.model_id);
    } else {
        println!(
            "model   {} POOLED WITH {}",
            cfg.model_id,
            a.pool_with.join(", ")
        );
    }
    println!("env     {}", cfg.env_id.as_deref().unwrap_or("(all)"));
    println!("state   {}", a.state);
    println!(
        "now     {} ({now_source})",
        now.format(&Rfc3339).map_err(|e| e.to_string())?
    );
    println!(
        "prior   alpha {}  decay {}/day  lambda {}",
        cfg.alpha, cfg.decay, cfg.lambda
    );
    println!();

    match a.command.as_str() {
        "dump" => print_dump(&posterior),
        _ => print_simulation(&posterior, a.n, a.seed),
    }
    if !posterior.unknown.is_empty() {
        println!();
        println!("observed but not in the tool list (not sampled):");
        for (tool, w) in &posterior.unknown {
            println!("  {tool}  weight {w:.4}");
        }
    }
    Ok(())
}

fn width(p: &Posterior) -> usize {
    p.entries
        .iter()
        .map(|(t, _)| t.len())
        .max()
        .unwrap_or(0)
        .max(4)
}

fn print_dump(p: &Posterior) {
    let w = width(p);
    println!(
        "{:<w$}  {:>13}  {:>11}",
        "tool", "concentration", "probability"
    );
    for ((tool, c), (_, prob)) in p.entries.iter().zip(p.probabilities()) {
        println!("{tool:<w$}  {c:>13.4}  {prob:>11.4}");
    }
}

fn print_simulation(p: &Posterior, n: u64, seed: u64) {
    let mut rng = StdRng::seed_from_u64(seed);
    let mut wins = vec![0u64; p.entries.len()];
    for _ in 0..n {
        let chosen = p.sample(&mut rng);
        let i = p
            .entries
            .iter()
            .position(|(t, _)| t == chosen)
            .expect("sample returns an entry");
        wins[i] += 1;
    }
    let w = width(p);
    println!("{n} selections, seed {seed}");
    println!(
        "{:<w$}  {:>13}  {:>9}  {:>9}  {:>9}",
        "tool", "concentration", "mean", "wins", "frequency"
    );
    for (((tool, c), (_, mean)), k) in p.entries.iter().zip(p.probabilities()).zip(wins) {
        println!(
            "{tool:<w$}  {c:>13.4}  {mean:>9.4}  {k:>9}  {:>9.4}",
            k as f64 / n as f64
        );
    }
}

fn main() -> ExitCode {
    match parse_args().and_then(run) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("preference-inspect: {e}\n{USAGE}");
            ExitCode::FAILURE
        }
    }
}
