//! Compose CPM's policy-approved candidates with the preference library.
//! A sampled turn still allows a final answer and never executes a tool itself.
use anyhow::{Context, Result, ensure};
use cpm::{Admission, Coordinator, Run};
use preference::{Corpus, Outcome, PosteriorConfig, State};
use rand10::{RngExt, SeedableRng, rngs::StdRng};
use sact::thread::{Selection, Temperament};
use serde_json::json;
use std::sync::Arc;

pub struct Selector {
    pub model: String,
    config: Temperament,
    coordinator: Arc<Coordinator>,
    run: Arc<Run>,
}

pub fn selector(coordinator: Arc<Coordinator>, run: Arc<Run>, admission: Admission) -> Selector {
    Selector {
        model: admission.model,
        config: admission.temperament,
        coordinator,
        run,
    }
}

impl Selector {
    pub fn select(&self, turn: usize) -> Result<Option<String>> {
        let c = &self.coordinator;
        let run = &self.run;
        if c.handoff_due(run)? {
            c.record_choice(
                run,
                turn,
                json!({"turn":turn,"reason":"handoff required","tool":"note_write"}),
            )?;
            return Ok(Some("note_write".into()));
        }
        let t = &self.config;
        if t.deference == 0. {
            return Ok(None);
        }
        let tools = c.permitted_choices(run)?;
        if tools.is_empty() {
            return Ok(None);
        }
        let seed = rand10::random::<u64>();
        let mut rng = StdRng::seed_from_u64(seed);
        let draw = rng.random::<f64>();
        if draw >= t.deference {
            c.record_choice(
                run,
                turn,
                json!({"turn":turn,"seed":seed,"draw":draw,"reason":"model chooses"}),
            )?;
            return Ok(None);
        }
        // Only the host operator can select a trace source, never a prompt or HTTP body.
        let glob = std::env::var("GRUNDYOKE_TRACES")
            .context("deference needs GRUNDYOKE_TRACES on the runtime host")?;
        let corpus = Corpus::open(&glob)?;
        let available = corpus.tools(&self.model)?;
        let tools: Vec<_> = tools
            .into_iter()
            .filter(|name| available.contains(name))
            .collect();
        ensure!(
            !tools.is_empty(),
            "no eligible recorded tools for {}",
            self.model
        );
        let now = time::OffsetDateTime::now_utc();
        let mut cfg = PosteriorConfig::new(&self.model, tools, now);
        cfg.alpha = t.alpha;
        cfg.decay = t.decay;
        cfg.lambda = t.lambda;
        let state = match c.last_action(run)? {
            None => State::start(),
            Some((name, ok)) => State {
                from_tool: Some(name),
                from_outcome: Some(if ok { Outcome::Ok } else { Outcome::Error }),
            },
        };
        let posterior = corpus.posterior(&state, &cfg)?;
        let tool = match t.selection {
            Selection::ThompsonArgmax => posterior.try_sample(&mut rng)?,
            Selection::ProbabilityMatching => posterior.probability_match(&mut rng)?,
        };
        c.record_choice(
            run,
            turn,
            json!({"turn":turn,"seed":seed,"draw":draw,"state":state,"as_of":now.to_string(),
            "entries":posterior.entries,"tool":tool,"reason":"preference"}),
        )?;
        Ok(Some(tool.into()))
    }
}
