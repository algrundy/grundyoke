//! # wallace — cognitive architecture and agent lifecycle
//!
//! **Status: minimal.** A Rig tool loop over Codiak's MCP tools with a fixed
//! preamble. The cognitive architecture has deliberately not been designed
//! or formalized.
//!
//! ## Purpose
//!
//! Possible future responsibilities include:
//!
//! - Model-independent inference interfaces.
//! - Persistent memory.
//! - Context construction.
//! - Planning and action selection.
//! - Knowledge representation.
//! - Beliefs and uncertainty.
//! - Objective evaluation.
//! - Procedural knowledge.
//! - Learning and behavioral adaptation.
//!
//! Wallace is not the same thing as an LLM. Inference models are replaceable
//! capabilities within Wallace's broader architecture.
//!
//! ## Ownership
//!
//! Owns Wallace's decision-making: how to pursue an objective within the
//! permissions it has been given. It does not own whether work is
//! permitted, or the durable record of executed work; both belong to CPM.
//!
//! ## Boundaries
//!
//! - Permitted internal dependencies: `sact` and an MCP client interface.
//!   Which crate provides that client interface has not been decided (see
//!   `ARCHITECTURE.md`, open questions).
//! - Works within rules and permissions that are enforced from outside
//!   Wallace, while keeping the ability to choose how objectives are pursued.
//! - Uses the same operational interfaces as other agents and human
//!   operators. Must not manipulate CPM's internal state directly.
//!
//! See `ARCHITECTURE.md` at the repository root.

use anyhow::{Context, Result};
use rig_agent::AgentBuilder;
use rig_core::providers::openai::OpenAI;
use rig_core::tool::DynamicTool;
use rig_rmcp::McpTool;
use rmcp::service::ServerSink;

const PREAMBLE: &str = "You are Wallace, Codiak's local research assistant. For an FEC INDIV import, locate the requested official cycle with fec_search, retain it with fec_download, then use fec_import with the returned exact SHA-256. Use a small historical sample for a demonstration when no cycle or coverage is specified. Use full only for an explicit full-import request. Never claim rows were inserted unless fec_import returned a committed receipt. Report the import ID, cycle, coverage, and rows from the receipt. Other tools are operator-registered components or services. Pass them the artifact digest you were given, such as blake3:..., never file contents. Report the attempt ID, the release or service binding identity, and input and output digests from the committed receipt. Report any failure accurately.";

pub async fn pursue(server: ServerSink, model: &str, objective: &str) -> Result<String> {
    let tools = server
        .list_all_tools()
        .await?
        .into_iter()
        .map(|tool| {
            DynamicTool::try_from(McpTool::from_mcp_server(tool, server.clone()).with_timeout(None))
        })
        .collect::<std::result::Result<Vec<_>, _>>()?;
    let client =
        OpenAI::from_env().context("configure OPENAI_API_KEY and optionally OPENAI_BASE_URL")?;
    let agent = AgentBuilder::new(client.completion(model))
        .preamble(PREAMBLE)
        .dynamic_tools(tools)
        .build();
    let answer = agent.prompt(objective).max_turns(8).await?;
    Ok(answer.output())
}
