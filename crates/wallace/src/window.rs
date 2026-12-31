//! Stops a run before it can go on with a silently cut prompt (decision 0034,
//! D4b).
//!
//! A token count taken after truncation describes the cut prompt, so counting
//! cannot find it. Three things cover it instead:
//!
//! - Each request asks the server to refuse an oversized prompt rather than
//!   shorten it (`truncation: disabled`).
//! - Ollama before 0.40.16 ignores that and drops the oldest messages, so a run
//!   against it is refused.
//! - Ollama may still shift old tokens out while it writes a reply. A reply
//!   that reaches the window ends the run.

use std::time::Duration;

use anyhow::{Result, ensure};
use serde_json::{Value, json};

use crate::Turn;

/// The first Ollama that passes `truncation` on from `/v1/responses`.
const OLLAMA_REFUSES: (u64, u64, u64) = (0, 40, 16);

/// True for a released Ollama that cannot refuse a prompt. A build from
/// source reports 0.0.0 and is let through, as is a version that does not read.
fn too_old(version: &str) -> bool {
    let mut parts = version.split(['.', '-']).map(str::parse::<u64>);
    let (Some(Ok(major)), Some(Ok(minor)), Some(Ok(patch))) =
        (parts.next(), parts.next(), parts.next())
    else {
        return false;
    };
    (major, minor, patch) != (0, 0, 0) && (major, minor, patch) < OLLAMA_REFUSES
}

/// The `num_ctx` in the parameter text of Ollama's `/api/show`.
fn num_ctx(parameters: &str) -> Option<u64> {
    parameters.lines().find_map(|line| {
        let mut words = line.split_whitespace();
        (words.next() == Some("num_ctx")).then(|| words.next()?.parse().ok())?
    })
}

/// The model's context window, when the server is an Ollama that states it.
/// Another server, or one that does not answer, gives nothing to check against.
pub(crate) async fn probe(base_url: &str, model: &str) -> Result<Option<u64>> {
    let root = base_url.trim_end_matches('/').trim_end_matches("/v1");
    let Ok(client) = reqwest::Client::builder()
        .timeout(Duration::from_secs(5))
        .build()
    else {
        return Ok(None);
    };
    let read = async |request: reqwest::RequestBuilder| {
        let reply = request.send().await.ok()?.error_for_status().ok()?;
        serde_json::from_slice::<Value>(&reply.bytes().await.ok()?).ok()
    };
    let Some(version) = read(client.get(format!("{root}/api/version")))
        .await
        .and_then(|reply| reply["version"].as_str().map(str::to_owned))
    else {
        return Ok(None);
    };
    ensure!(
        !too_old(&version),
        "Ollama {version} cuts long prompts without saying so. Upgrade it to 0.40.16 or newer."
    );
    let show = client
        .post(format!("{root}/api/show"))
        .body(json!({ "model": model }).to_string());
    Ok(read(show)
        .await
        .and_then(|reply| reply["parameters"].as_str().and_then(num_ctx)))
}

/// Fails a reply that reached the window.
pub(crate) fn check(turn: &Turn, window: Option<u64>) -> Result<()> {
    let (Some(window), Some(input)) = (window, turn.input_tokens) else {
        return Ok(());
    };
    let output = turn.output_tokens.unwrap_or(0);
    ensure!(
        input.saturating_add(output) < window,
        "the context window is full: turn {} used {input} + {output} of {window} tokens, \
         so the model may be dropping earlier text. Narrow the objective or start a new thread.",
        turn.turn
    );
    Ok(())
}

/// Says what to do when the server refused an oversized prompt.
pub(crate) fn explain(error: impl Into<anyhow::Error>) -> anyhow::Error {
    let error = error.into();
    let text = format!("{error:#}").to_lowercase();
    if ["context length", "context size", "context_length_exceeded"]
        .iter()
        .any(|words| text.contains(words))
    {
        error.context(
            "the run outgrew the model's context window, and the server refused it rather than \
             cut it. Narrow the objective or start a new thread",
        )
    } else {
        error
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_an_ollama_that_cannot_refuse_is_too_old() {
        for old in ["0.40.15", "0.40.15-rc1", "0.12.3"] {
            assert!(too_old(old), "{old}");
        }
        // Release candidates of 0.40.16 already pass truncation on.
        for new in ["0.40.16-rc0", "0.40.16", "0.41.0", "1.0.0", "0.0.0", "dev"] {
            assert!(!too_old(new), "{new}");
        }
    }

    #[test]
    fn the_window_comes_from_num_ctx() {
        let parameters = "stop    \"<|im_end|>\"\nnum_ctx                        16384";
        assert_eq!(num_ctx(parameters), Some(16384));
        assert_eq!(num_ctx("temperature 0.6"), None);
    }

    #[test]
    fn a_reply_that_reaches_the_window_fails() {
        let turn = |input, output| Turn {
            turn: 6,
            input_tokens: input,
            output_tokens: output,
            finish_reason: None,
        };
        assert!(check(&turn(Some(12_351), Some(785)), Some(16_384)).is_ok());
        assert!(check(&turn(Some(15_000), Some(1_384)), Some(16_384)).is_err());
        // Nothing to compare against is not a failure.
        assert!(check(&turn(Some(20_000), None), None).is_ok());
        assert!(check(&turn(None, Some(1)), Some(16_384)).is_ok());
    }

    #[test]
    fn a_refusal_from_the_server_says_what_to_do() {
        let refused = anyhow::anyhow!("the prompt is longer than the context length");
        assert!(explain(refused).to_string().contains("outgrew"));
        assert_eq!(explain(anyhow::anyhow!("offline")).to_string(), "offline");
    }
}
