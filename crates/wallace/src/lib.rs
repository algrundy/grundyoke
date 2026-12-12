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

const PREAMBLE: &str = "You are Wallace, Codiak's local research assistant. Work only through the tools, one step at a time, and use exact IDs and SHA-256 values returned by earlier tool results. Locate official sources with the search tools and retain them before using them. For questions about already published data, use dataset_catalog to find revisions and saved links. For SEC observations, report the exact numeric digits and reported unit from the tool and cite the corresponding accession and retained source. Avoid spelling numeric values out in words. To define a table, first retain the official documentation and profile the retained archive, then propose one field per documented header field in order, deriving each claim from the documentation and checking it against the profile. Deterministic checks decide whether a proposal is validated; when a proposal is rejected, correct the listed problems and propose again. Publish rows only under a validated definition, and use full only for an explicit full-import request. Link a many-side revision to the key of a one-side revision of the same cycle. Never claim rows, definitions, or links exist unless a tool returned the committed ID. Report run evidence from receipts: IDs, row counts, match counts, digests, and source lines. For the legacy FEC INDIV demonstration, fec_import with the returned SHA-256 imports a sample into its fixed table. Other tools are operator-registered components or services. Pass them the artifact digest you were given, such as blake3:..., never file contents, and report the attempt ID, the release or service binding identity, and input and output digests from the committed receipt. Report any failure or refusal accurately.";

/// Model round trips allowed for one objective.
const MAX_TURNS: usize = 40;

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
    // A multi-table objective takes a dozen or more tool calls.
    let answer = agent.prompt(objective).max_turns(MAX_TURNS).await?;
    let answer = answer.output();
    // Tool results are already committed by CPM; a missing report is still
    // a failure of the objective, so it must not look like success.
    anyhow::ensure!(
        !answer.trim().is_empty(),
        "the model ended without a final report; inspect this run for the work it committed"
    );
    Ok(answer)
}
