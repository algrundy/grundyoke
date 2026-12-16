use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};

use crate::Error;

/// How the previous tool call ended. Stored in the trace as `ok` or `error`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Outcome {
    Ok,
    Error,
}

impl Outcome {
    pub fn as_str(self) -> &'static str {
        match self {
            Outcome::Ok => "ok",
            Outcome::Error => "error",
        }
    }
}

impl FromStr for Outcome {
    type Err = Error;
    fn from_str(s: &str) -> crate::Result<Self> {
        match s {
            "ok" => Ok(Outcome::Ok),
            "error" => Ok(Outcome::Error),
            _ => Err(Error::Parse {
                what: "outcome",
                input: s.to_owned(),
            }),
        }
    }
}

/// The verdict of the run that contains a transition. Only `Success` runs
/// contribute evidence. `NULL` in the trace means there is no verdict.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Verdict {
    Success,
    Failure,
    Abandoned,
}

impl Verdict {
    pub fn as_str(self) -> &'static str {
        match self {
            Verdict::Success => "success",
            Verdict::Failure => "failure",
            Verdict::Abandoned => "abandoned",
        }
    }
}

/// The conditioning state of a first-order transition: the previous tool and
/// its outcome. Both are `None` at the start of a run.
///
/// Matching uses `IS NOT DISTINCT FROM`, so `None` matches only `NULL`.
/// A state of (`tool`, `None`) is a valid state and is not a wildcard.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct State {
    pub from_tool: Option<String>,
    pub from_outcome: Option<Outcome>,
}

impl State {
    /// The start of a run: no previous tool.
    pub fn start() -> Self {
        State {
            from_tool: None,
            from_outcome: None,
        }
    }

    pub fn after(tool: impl Into<String>, outcome: Outcome) -> Self {
        State {
            from_tool: Some(tool.into()),
            from_outcome: Some(outcome),
        }
    }
}

/// Text form, used by `preference-inspect`: `^` is the run start,
/// `tool:ok`/`tool:error` is a tool and its outcome, and `tool:-` is a tool
/// with a NULL outcome.
impl fmt::Display for State {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match (&self.from_tool, self.from_outcome) {
            (None, None) => write!(f, "^"),
            (None, Some(o)) => write!(f, "^:{}", o.as_str()),
            (Some(t), None) => write!(f, "{t}:-"),
            (Some(t), Some(o)) => write!(f, "{t}:{}", o.as_str()),
        }
    }
}

impl FromStr for State {
    type Err = Error;
    fn from_str(s: &str) -> crate::Result<Self> {
        if s == "^" {
            return Ok(State::start());
        }
        let err = || Error::Parse {
            what: "state (`^`, `tool:ok`, `tool:error` or `tool:-`)",
            input: s.to_owned(),
        };
        let (tool, outcome) = s.rsplit_once(':').ok_or_else(err)?;
        if tool.is_empty() {
            return Err(err());
        }
        let from_outcome = match outcome {
            "-" => None,
            o => Some(o.parse().map_err(|_| err())?),
        };
        Ok(State {
            from_tool: Some(tool.to_owned()),
            from_outcome,
        })
    }
}

/// Dirichlet concentration parameters, one for each candidate next tool.
///
/// `entries` follows the order of `PosteriorConfig::known_tools` exactly.
/// Sampling depends on that order: it is part of what makes a replay
/// identical.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Posterior {
    pub entries: Vec<(String, f64)>,
    /// Tools that appear as `to_tool` in matching successful observations
    /// but are not in `known_tools`, with their summed weight and sorted by
    /// name. They are not candidates and are never sampled. They are reported
    /// so that a stale tool list is visible instead of silently losing
    /// evidence.
    pub unknown: Vec<(String, f64)>,
}
