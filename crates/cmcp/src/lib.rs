//! # cmcp — Model Context Protocol interface
//!
//! **Status: partial.** Serves the built-in tools (FEC, SEC, dataset
//! queries, saved results, and run views), approved component releases, and
//! external service tools over an in-process connection or stdio.
//! [`Observer`] serves only the read-only views (runs, the catalog, and
//! saved-result pages), without a writer.
//!
//! Every tool in `tools/list` carries its `sact` capability contract in
//! `_meta["grundyoke/contract"]` and a read-only hint, so a client can see what
//! the tool accepts and returns without calling it.
//!
//! ## Purpose
//!
//! CMCP is intended to expose Grundyoke to agents over MCP:
//!
//! - Agent-facing capability discovery.
//! - Tool and resource exposure.
//! - Job submission.
//! - Project state inspection.
//! - Recipe and policy discovery.
//! - Execution result retrieval.
//!
//! ## Ownership
//!
//! Owns protocol translation only. It owns no operational state.
//!
//! ## Boundaries
//!
//! - Permitted internal dependencies: `cpm`, `sact`.
//! - CMCP is an interface to Grundyoke, not a separate implementation of its
//!   application logic. Every operation is carried out by CPM.
//! - Must not bypass CPM or maintain competing operational state.
//!
//! See `ARCHITECTURE.md` at the repository root.

use std::path::PathBuf;
use std::sync::Arc;

use cpm::{Coordinator, Run};
use rmcp::model::{
    CallToolRequestParams, CallToolResult, ContentBlock, Implementation, ListToolsResult, Meta,
    PaginatedRequestParams, ServerCapabilities, ServerInfo, Tool, ToolAnnotations,
};
use rmcp::service::{RequestContext, RoleServer};
use rmcp::{ErrorData, ServerHandler};
use sact::contract::CapabilityContract;
use sact::{Capability, ComponentTool};
use serde_json::Value;

/// The MCP tool for a capability, with its contract attached.
fn tool(
    name: String,
    description: String,
    schema: &Value,
    contract: &CapabilityContract,
) -> Result<Tool, ErrorData> {
    let object = schema
        .as_object()
        .ok_or_else(|| ErrorData::internal_error("invalid tool schema", None))?;
    let mut meta = serde_json::Map::new();
    let contract_json = serde_json::to_value(contract)
        .map_err(|error| ErrorData::internal_error(error.to_string(), None))?;
    meta.insert("grundyoke/contract".to_owned(), contract_json.clone());
    meta.insert("codiak/contract".to_owned(), contract_json);
    Ok(Tool::new(name, description, object.clone())
        .with_annotations(ToolAnnotations::new().read_only(contract.read_only))
        .with_meta(Meta(meta)))
}

fn builtin(capability: Capability) -> Result<Tool, ErrorData> {
    tool(
        capability.name().to_owned(),
        capability.description().to_owned(),
        &capability.schema(),
        &cpm::contract(capability),
    )
}

fn result(output: anyhow::Result<Value>) -> CallToolResult {
    match output {
        Ok(output) => CallToolResult::structured(output),
        Err(error) => CallToolResult::error(vec![ContentBlock::text(format!("{error:#}"))]),
    }
}

pub struct Server {
    coordinator: Arc<Coordinator>,
    run: Arc<Run>,
}

impl Server {
    pub fn new(coordinator: Arc<Coordinator>, run: Arc<Run>) -> Self {
        Self { coordinator, run }
    }
}

impl ServerHandler for Server {
    fn get_info(&self) -> ServerInfo {
        ServerInfo::new(ServerCapabilities::builder().enable_tools().build())
            .with_server_info(Implementation::new("grundyoke", "0.1.0"))
    }

    async fn list_tools(
        &self,
        _: Option<PaginatedRequestParams>,
        _: RequestContext<RoleServer>,
    ) -> Result<ListToolsResult, ErrorData> {
        let mut tools = Capability::ALL
            .into_iter()
            .filter(|cap| {
                self.run.is_wallace()
                    || !matches!(cap, Capability::NoteRead | Capability::NoteWrite)
            })
            .map(builtin)
            .collect::<Result<Vec<_>, _>>()?;
        // CPM supplies the currently approved component and service tools.
        let coordinator = Arc::clone(&self.coordinator);
        let registered = tokio::task::spawn_blocking(move || coordinator.registered_tools())
            .await
            .map_err(|_| ErrorData::internal_error("CPM worker ended unexpectedly", None))?
            .map_err(|error| ErrorData::internal_error(format!("{error:#}"), None))?;
        let schema = ComponentTool::schema();
        for capability in registered {
            tools.push(tool(
                capability.name,
                capability.description,
                &schema,
                &capability.contract,
            )?);
        }
        Ok(ListToolsResult::with_all_items(tools))
    }

    async fn call_tool(
        &self,
        request: CallToolRequestParams,
        _: RequestContext<RoleServer>,
    ) -> Result<CallToolResult, ErrorData> {
        let arguments = Value::Object(request.arguments.unwrap_or_default());
        let coordinator = Arc::clone(&self.coordinator);
        let run = Arc::clone(&self.run);
        let output = match Capability::from_name(&request.name) {
            // Queries lock the database for state transitions only, so
            // inspection and cancellation stay responsive while they run.
            Some(Capability::DatasetQuery) => coordinator.query_dataset(&run, arguments).await,
            // Other built-in tools hold CPM's database lock for the whole call.
            Some(capability) => {
                tokio::task::spawn_blocking(move || coordinator.call(&run, capability, arguments))
                    .await
                    .map_err(|_| ErrorData::internal_error("CPM worker ended unexpectedly", None))?
            }
            // Registered calls lock the database for state transitions only.
            None => {
                coordinator
                    .invoke_registered(&run, request.name.to_string(), arguments)
                    .await
            }
        };
        Ok(result(output))
    }
}

/// A read-only MCP server over a state directory's records. It takes no
/// writer lock and records no run, so it can serve while another Grundyoke
/// process holds the writer lock, for example to a desktop paging a saved
/// result while Wallace works. It serves only the tools in
/// [`Capability::OBSERVE`], through the same CPM functions a recorded call
/// uses.
pub struct Observer {
    state: PathBuf,
}

impl Observer {
    pub fn new(state: PathBuf) -> Self {
        Self { state }
    }
}

impl ServerHandler for Observer {
    fn get_info(&self) -> ServerInfo {
        ServerInfo::new(ServerCapabilities::builder().enable_tools().build())
            .with_server_info(Implementation::new("grundyoke-observer", "0.1.0"))
    }

    async fn list_tools(
        &self,
        _: Option<PaginatedRequestParams>,
        _: RequestContext<RoleServer>,
    ) -> Result<ListToolsResult, ErrorData> {
        Ok(ListToolsResult::with_all_items(
            Capability::OBSERVE
                .into_iter()
                .map(builtin)
                .collect::<Result<Vec<_>, _>>()?,
        ))
    }

    async fn call_tool(
        &self,
        request: CallToolRequestParams,
        _: RequestContext<RoleServer>,
    ) -> Result<CallToolResult, ErrorData> {
        let arguments = Value::Object(request.arguments.unwrap_or_default());
        let state = self.state.clone();
        let name = request.name;
        let output = tokio::task::spawn_blocking(move || cpm::observe(&state, &name, arguments))
            .await
            .map_err(|_| ErrorData::internal_error("observer worker ended unexpectedly", None))?;
        // An observer records nothing, so its output has no attempt ID.
        Ok(result(
            output.map(|result| serde_json::json!({"result": result})),
        ))
    }
}
