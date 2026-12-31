//! Keeps a long run inside its window (decision 0034, D4c). Once the next
//! request is estimated at three fifths of the window, the tool results in the
//! history are sent shortened from then on. The latest result is the turn's
//! prompt, not history, so it always goes whole. What is cut, and the record
//! of it, is the caller's.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use anyhow::Result;
use rig_agent::agent::hook::{AgentHook, CompletionCallAction, CompletionCallEvent, HookContext};
use rig_agent::run::RequestPatch;
use rig_core::message::{Message, ToolResultContent, UserContent};
use serde_json::Value;

pub(crate) struct Compact<F> {
    pub(crate) window: Option<u64>,
    /// Input plus output tokens of the latest reply.
    pub(crate) used: Arc<AtomicU64>,
    pub(crate) started: AtomicBool,
    pub(crate) shorten: F,
}

fn result_value(content: &ToolResultContent) -> Option<Value> {
    match content {
        ToolResultContent::Json { value } => Some(value.clone()),
        ToolResultContent::Text(text) => serde_json::from_str(&text.text).ok(),
        _ => None,
    }
}

/// The history with its tool results replaced where `shorten` says so, or
/// `None` when nothing changes.
pub(crate) fn rewrite(
    history: &[Message],
    turn: usize,
    shorten: &impl Fn(usize, &[Value]) -> Result<Vec<Option<Value>>>,
) -> Result<Option<Vec<Message>>> {
    let mut values = Vec::new();
    let mut places = Vec::new();
    for (m, message) in history.iter().enumerate() {
        let Message::User { content } = message else {
            continue;
        };
        for (c, item) in content.iter().enumerate() {
            let UserContent::ToolResult(result) = item else {
                continue;
            };
            for (r, part) in result.content.iter().enumerate() {
                if let Some(value) = result_value(part) {
                    values.push(value);
                    places.push((m, c, r));
                }
            }
        }
    }
    if values.is_empty() {
        return Ok(None);
    }
    let mut changed = None;
    for ((m, c, r), short) in places.into_iter().zip(shorten(turn, &values)?) {
        let Some(short) = short else { continue };
        let history = changed.get_or_insert_with(|| history.to_vec());
        if let Message::User { content } = &mut history[m]
            && let UserContent::ToolResult(result) = &mut content[c]
        {
            result.content[r] = ToolResultContent::Json { value: short };
        }
    }
    Ok(changed)
}

/// About four characters to a token.
fn estimate(prompt: &Message) -> u64 {
    serde_json::to_string(prompt).map_or(0, |text| text.len() as u64 / 4)
}

impl<F: Fn(usize, &[Value]) -> Result<Vec<Option<Value>>> + Send + Sync> AgentHook for Compact<F> {
    async fn on_completion_call(
        &self,
        _: &HookContext,
        event: CompletionCallEvent<'_>,
    ) -> CompletionCallAction {
        let Some(window) = self.window else {
            return CompletionCallAction::Continue;
        };
        let next = self.used.load(Ordering::Relaxed) + estimate(event.prompt);
        // Once started it stays on: sending the whole history again would
        // refill the window.
        if next > window / 5 * 3 {
            self.started.store(true, Ordering::Relaxed);
        }
        if !self.started.load(Ordering::Relaxed) {
            return CompletionCallAction::Continue;
        }
        match rewrite(event.history, event.turn, &self.shorten) {
            Ok(None) => CompletionCallAction::Continue,
            Ok(Some(history)) => CompletionCallAction::patch(RequestPatch {
                history: Some(history),
                ..Default::default()
            }),
            Err(error) => CompletionCallAction::stop(format!("context: {error:#}")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rig_core::message::{CallId, ToolName};
    use serde_json::json;

    fn answered(value: Value) -> Result<Message> {
        Ok(Message::User {
            content: vec![UserContent::tool_result(
                CallId::from_wire("c1"),
                ToolName::new("t")?,
                vec![ToolResultContent::json(value)],
            )],
        })
    }

    #[test]
    fn only_the_results_the_caller_shortens_are_replaced() -> Result<()> {
        let history = vec![
            Message::System {
                content: "s".into(),
            },
            answered(json!({"attempt_id": 1}))?,
            answered(json!({"attempt_id": 2}))?,
        ];
        let shorten = |_: usize, results: &[Value]| {
            Ok(results
                .iter()
                .map(|r| (r["attempt_id"] == 1).then(|| json!("short")))
                .collect())
        };
        let rewritten = rewrite(&history, 3, &shorten)?.expect("a change");
        assert_eq!(rewritten[1], answered(json!("short"))?);
        assert_eq!(rewritten[2], history[2]);
        let keep = |_: usize, results: &[Value]| Ok(vec![None; results.len()]);
        assert!(rewrite(&history, 3, &keep)?.is_none());
        Ok(())
    }
}
