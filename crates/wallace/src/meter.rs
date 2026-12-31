//! Token counts for every model reply (decision 0034, D4).
//!
//! The meter sits on the transport, under the agent loop, and reads each reply
//! as it arrives. The loop's turn-finished hook is not used because it does not
//! fire for a turn holding a refused tool call, and a failed run returns no
//! totals at all.

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};

use anyhow::Result;
use futures_util::StreamExt;
use rig_core::ProviderError;
use rig_core::driver::{Exchange, Opening, Transport};
use rig_core::http_client::DynHttpClient;
use rig_core::wire::{Wire, WireFrame};
use serde_json::Value;

/// What the model server reported for one reply.
pub struct Turn {
    /// One-based model call within the run.
    pub turn: usize,
    pub input_tokens: Option<u64>,
    pub output_tokens: Option<u64>,
    /// The server's own word: why the reply was incomplete, or its status.
    pub finish_reason: Option<String>,
}

type Record = dyn Fn(Turn) -> Result<()> + Send + Sync;

#[derive(Clone)]
pub(crate) struct Meter {
    http: DynHttpClient,
    calls: Arc<AtomicUsize>,
    record: Arc<Record>,
    window: Option<u64>,
    /// Input plus output tokens of the latest reply.
    used: Arc<AtomicU64>,
}

impl Meter {
    pub(crate) fn new(
        http: DynHttpClient,
        window: Option<u64>,
        record: impl Fn(Turn) -> Result<()> + Send + Sync + 'static,
    ) -> Self {
        Self {
            http,
            calls: Arc::default(),
            record: Arc::new(record),
            window,
            used: Arc::default(),
        }
    }

    pub(crate) fn used(&self) -> Arc<AtomicU64> {
        Arc::clone(&self.used)
    }
}

/// Reads the counts out of a Responses API reply. A frame that is not one, or
/// does not report a value, leaves it empty rather than zero.
fn read(turn: usize, frame: &str) -> Turn {
    let reply: Value = serde_json::from_str(frame).unwrap_or(Value::Null);
    let word = |pointer: &str| {
        reply
            .pointer(pointer)
            .and_then(Value::as_str)
            .map(str::to_owned)
    };
    Turn {
        turn,
        input_tokens: reply.pointer("/usage/input_tokens").and_then(Value::as_u64),
        output_tokens: reply
            .pointer("/usage/output_tokens")
            .and_then(Value::as_u64),
        finish_reason: word("/incomplete_details/reason").or_else(|| word("/status")),
    }
}

impl<W> Transport<W> for Meter
where
    W: Wire<Frame = WireFrame>,
    DynHttpClient: Transport<W>,
{
    // The frame's error type is the transport contract's, not ours to box.
    #[allow(clippy::result_large_err)]
    fn send(&self, payload: W::Payload, exchange: Exchange) -> Opening<WireFrame> {
        let turn = self.calls.fetch_add(1, Ordering::Relaxed) + 1;
        let opening = Transport::<W>::send(&self.http, payload, exchange);
        let record = Arc::clone(&self.record);
        let window = self.window;
        let used = Arc::clone(&self.used);
        Opening::new(async move {
            Ok(opening.await?.map_frames(move |frames| {
                frames.map(move |frame| {
                    let frame = frame?;
                    // Like a refused call, a reply that cannot be recorded
                    // ends the run.
                    let counted = read(turn, &frame.as_str());
                    if let Some(input) = counted.input_tokens {
                        used.store(
                            input + counted.output_tokens.unwrap_or(0),
                            Ordering::Relaxed,
                        );
                    }
                    let full = crate::window::check(&counted, window);
                    record(counted).map_err(|error| {
                        ProviderError::Response(format!("record model turn: {error:#}"))
                    })?;
                    // Checked first, but only after the counts are kept.
                    full.map_err(|error| ProviderError::Response(format!("{error:#}")))?;
                    Ok(frame)
                })
            }))
        })
    }
}
