//! Threads and profiles (decision 0018).
//!
//! A thread is a circuit of prompt runs: an isolated investigation that
//! orders its runs over time. A profile is the configuration a prompt run is
//! admitted under. These types are the arguments of the human thread
//! operations (CLI and `serve`) and of the read-only thread views. They are
//! not Wallace tools: only humans change threads (invariant 13).

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

pub const DEFAULT_THREAD_LIST: u32 = 20;
pub const MAX_THREAD_LIST: u32 = 100;
pub const DEFAULT_THREAD_RUNS: u32 = 50;
pub const MAX_THREAD_RUNS: u32 = 200;
/// Bounds on what a human may set on a thread (invariant 08).
pub const MAX_TITLE_CHARS: usize = 200;
pub const MAX_LABEL_CHARS: usize = 64;
pub const MAX_LABELS_PER_CHANGE: usize = 32;
pub const MAX_MODEL_CHARS: usize = 256;

/// The configuration a prompt run is admitted under. Stored by the SHA-256 of
/// its canonical JSON. Fields join as their decisions are accepted (0015's
/// temperament, 0018's context budgets); an unknown field is refused rather
/// than silently ignored.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Profile {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub budgets: Option<Budgets>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub temperament: Option<String>,
    /// The model tag Wallace runs on, such as `qwen3.5:9b`.
    pub model: String,
}

impl Profile {
    /// Checks the profile's fields. A model tag is printable ASCII without
    /// whitespace and never starts with `-`, so it cannot pose as a flag.
    pub fn validate(&self) -> Result<(), String> {
        if let Some(b) = &self.budgets
            && [b.full, b.reduced, b.notes].iter().any(|n| *n > 65536)
        {
            return Err("each context tier is limited to 65536 characters".into());
        }
        let model = self.model.as_str();
        if model.is_empty() || model.len() > MAX_MODEL_CHARS {
            return Err(format!(
                "model name must be 1 to {MAX_MODEL_CHARS} characters"
            ));
        }
        if model.starts_with('-') {
            return Err("model name must not start with '-'".into());
        }
        if !model.bytes().all(|byte| (0x21..=0x7e).contains(&byte)) {
            return Err("model name must contain printable non-whitespace ASCII characters".into());
        }
        Ok(())
    }
}

/// Create a thread. Its first profile is required; the title and labels are
/// optional and can be set later.
#[derive(Debug, Default, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ThreadNewArgs {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub budgets: Option<Budgets>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub temperament: Option<String>,
    pub title: Option<String>,
    #[serde(default)]
    pub labels: Vec<String>,
    /// The model of the thread's first profile. `serve` fills in its default.
    pub model: Option<String>,
}

/// Change a thread. Each change is appended as a thread event; nothing is
/// overwritten. At least one change is required.
#[derive(Debug, Default, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ThreadChangeArgs {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub budgets: Option<Budgets>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub temperament: Option<String>,
    pub title: Option<String>,
    #[serde(default)]
    pub add_labels: Vec<String>,
    #[serde(default)]
    pub remove_labels: Vec<String>,
    /// A new profile model for prompt runs submitted after this change.
    pub model: Option<String>,
}

#[derive(Debug, Default, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ThreadListArgs {
    /// Only threads that currently carry this label.
    pub label: Option<String>,
    /// Only threads with an ID below this one, to page older threads.
    pub before: Option<i64>,
    /// Threads to return, newest first. Defaults to 20, maximum 100.
    pub limit: Option<u32>,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ThreadInspectArgs {
    pub thread: i64,
    /// Prompt runs to skip, oldest first. Defaults to 0.
    pub run_offset: Option<u32>,
    /// Prompt runs to return. Defaults to 50, maximum 200.
    pub run_limit: Option<u32>,
}

/// Trims and checks a thread title.
pub fn clean_title(raw: &str) -> Result<String, String> {
    let title = raw.trim();
    if title.is_empty() || title.chars().count() > MAX_TITLE_CHARS {
        return Err(format!(
            "thread title must contain 1 to {MAX_TITLE_CHARS} characters"
        ));
    }
    if title.chars().any(char::is_control) {
        return Err("thread title must not contain control characters".into());
    }
    Ok(title.to_owned())
}

/// Trims and checks a label. Labels are free text chosen by the human; there
/// is no fixed vocabulary (invariant 25).
pub fn clean_label(raw: &str) -> Result<String, String> {
    let label = raw.trim();
    if label.is_empty() || label.chars().count() > MAX_LABEL_CHARS {
        return Err(format!(
            "label must contain 1 to {MAX_LABEL_CHARS} characters"
        ));
    }
    if label.chars().any(char::is_control) {
        return Err("label must not contain control characters".into());
    }
    Ok(label.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_profile_refuses_unknown_fields_and_flag_like_models() {
        assert!(serde_json::from_str::<Profile>(r#"{"model":"m","temper":1}"#).is_err());
        let flag = Profile {
            model: "--help".into(),
            ..Default::default()
        };
        assert!(flag.validate().is_err());
        let spaced = Profile {
            model: "a b".into(),
            ..Default::default()
        };
        assert!(spaced.validate().is_err());
        assert!(
            Profile {
                model: "qwen3.5:9b".into(),
                ..Default::default()
            }
            .validate()
            .is_ok()
        );
    }

    #[test]
    fn titles_and_labels_are_trimmed_and_bounded() {
        assert_eq!(clean_label("  fec ").unwrap(), "fec");
        assert!(clean_label(" ").is_err());
        assert!(clean_label(&"x".repeat(MAX_LABEL_CHARS + 1)).is_err());
        assert!(clean_title("a\nb").is_err());
    }
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ThreadViewArgs {
    pub chart: SummaryChart,
    pub title: Option<String>,
}

#[derive(Debug, Clone, Copy, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum SummaryChart {
    Status,
    Model,
    Tool,
}

#[test]
fn snapshot_arguments_are_closed() {
    for bad in [r#"{"chart":"other"}"#, r#"{"chart":"model","thread":1}"#] {
        assert!(serde_json::from_str::<ThreadViewArgs>(bad).is_err());
    }
}

/// Character limits apply to serialized JSON including quoted data, not tokens.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Budgets {
    pub full: usize,
    pub reduced: usize,
    pub notes: usize,
}
impl Default for Budgets {
    fn default() -> Self {
        Self {
            full: 4000,
            reduced: 1500,
            notes: 1500,
        }
    }
}

#[derive(Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Note {
    pub text: String,
    /// An earlier run of this thread that supports the note. When Wallace
    /// omits it, the note cites the current run.
    pub run: Option<i64>,
    pub supersedes: Option<i64>,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct NoteRead {
    #[serde(default)]
    pub history: bool,
    #[serde(default)]
    pub before: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Temperament {
    pub version: u32,
    pub alpha: f64,
    pub decay: f64,
    pub lambda: f64,
    pub selection: Selection,
    pub deference: f64,
    pub style: Option<String>,
}
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Selection {
    ThompsonArgmax,
    ProbabilityMatching,
}
