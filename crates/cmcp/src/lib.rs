//! # cmcp — Model Context Protocol interface
//!
//! **Status: partial.** Serves FEC INDIV, approved component releases, and
//! external service tools over an in-process connection or stdio.
//!
//! ## Purpose
//!
//! CMCP is intended to expose Codiak to agents over MCP:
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
//! - CMCP is an interface to Codiak, not a separate implementation of its
//!   application logic. Every operation is carried out by CPM.
//! - Must not bypass CPM or maintain competing operational state.
//!
//! See `ARCHITECTURE.md` at the repository root.

use std::sync::Arc;

use cpm::{Coordinator, Run};
use rmcp::model::{
    CallToolRequestParams, CallToolResult, ContentBlock, Implementation, ListToolsResult,
    PaginatedRequestParams, ServerCapabilities, ServerInfo, Tool,
};
use rmcp::service::{RequestContext, RoleServer};
use rmcp::{ErrorData, ServerHandler};
use sact::{Capability, ComponentTool};
use serde_json::Value;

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
            .with_server_info(Implementation::new("codiak", "0.1.0"))
    }

    async fn list_tools(
        &self,
        _: Option<PaginatedRequestParams>,
        _: RequestContext<RoleServer>,
    ) -> Result<ListToolsResult, ErrorData> {
        let mut tools = Vec::new();
        for capability in Capability::ALL {
            let schema = capability.schema();
            let object = schema
                .as_object()
                .ok_or_else(|| ErrorData::internal_error("invalid tool schema", None))?;
            tools.push(Tool::new(
                capability.name(),
                capability.description(),
                object.clone(),
            ));
        }
        // CPM supplies the currently approved component and service tools.
        let coordinator = Arc::clone(&self.coordinator);
        let registered = tokio::task::spawn_blocking(move || coordinator.registered_tools())
            .await
            .map_err(|_| ErrorData::internal_error("CPM worker ended unexpectedly", None))?
            .map_err(|error| ErrorData::internal_error(format!("{error:#}"), None))?;
        let schema = ComponentTool::schema();
        let object = schema
            .as_object()
            .ok_or_else(|| ErrorData::internal_error("invalid tool schema", None))?;
        for capability in registered {
            tools.push(Tool::new(
                capability.name,
                capability.description,
                object.clone(),
            ));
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
        let result = match Capability::ALL
            .into_iter()
            .find(|capability| capability.name() == request.name)
        {
            // The FEC path holds CPM's database lock for the whole call.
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
        Ok(match result {
            Ok(output) => CallToolResult::structured(output),
            Err(error) => CallToolResult::error(vec![ContentBlock::text(format!("{error:#}"))]),
        })
    }
}
