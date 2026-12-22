//! The native service protocol, version 1: how Grundyoke invokes an
//! independently running Sact service over HTTP.
//!
//! Grundyoke sends a [`NativeServiceInvocation`] to `POST /v1/invoke` with the
//! caller-identity headers below, and reads a [`NativeServiceResult`] or a
//! [`NativeServiceFailure`]. Objects travel by [`ObjectRef`] through a shared
//! object store, never in the request.
//!
//! Sact services currently build against Valle core's copy of these types,
//! so the shapes match Valle core at `c2d905e9`; the tests pin that. Only
//! what Grundyoke sends or reads is modelled: public scope, no catalog
//! transform.

use anyhow::{Result, ensure};
use serde::{Deserialize, Serialize};

use crate::release::{ContractId, ObjectRef, validate_token};

pub const NATIVE_SERVICE_INVOCATION_PATH: &str = "/v1/invoke";
pub const NATIVE_SERVICE_PROTOCOL_VERSION: u32 = 1;
// Caller-identity headers Sact services require. The names keep their Valle
// prefix because that is what the services read.
pub const DEPLOYMENT_HEADER: &str = "x-valle-deployment-id";
pub const PRINCIPAL_HEADER: &str = "x-valle-principal-id";
pub const SPACE_HEADER: &str = "x-valle-space-id";

/// The request body for `POST /v1/invoke`. Grundyoke always sends public
/// scope and no catalog transform, so neither is modelled.
#[derive(Debug, Serialize)]
pub struct NativeServiceInvocation {
    pub schema_version: u32,
    pub job_id: String,
    pub idempotency_key: String,
    pub execution: ExecutionContext,
    pub binding_id: String,
    pub inputs: Vec<TypedObjectRef>,
}

#[derive(Debug, Serialize)]
pub struct ExecutionContext {
    pub execution_id: String,
    pub trace_id: String,
    pub scope: DataScope,
    pub deadline_unix_ms: Option<u64>,
}

/// Serializes as `{"visibility":"public"}`.
#[derive(Debug, Serialize)]
#[serde(tag = "visibility", rename_all = "snake_case")]
pub enum DataScope {
    Public,
}

#[derive(Debug, Serialize)]
pub struct TypedObjectRef {
    pub contract: ContractId,
    pub object: ObjectRef,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NativeServiceResult {
    pub schema_version: u32,
    pub outputs: Vec<PublishedOutput>,
}

/// One object a service published to the registered output route. CPM
/// records it as JSON, in the same shape Valle core wrote.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PublishedOutput {
    pub contract: ContractId,
    pub object: ObjectRef,
    pub emitted_records: u64,
}

/// The JSON body of a non-success service reply.
#[derive(Debug, Deserialize)]
pub struct NativeServiceFailure {
    #[serde(default)]
    pub request_id: Option<String>,
    pub code: String,
    pub message: String,
}

impl std::fmt::Display for NativeServiceFailure {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match &self.request_id {
            Some(request_id) => write!(formatter, "{} ({request_id}): {}", self.code, self.message),
            None => write!(formatter, "{}: {}", self.code, self.message),
        }
    }
}

impl NativeServiceInvocation {
    pub fn validate(&self) -> Result<()> {
        validate_token("job id", &self.job_id)?;
        validate_token("idempotency key", &self.idempotency_key)?;
        validate_token("component binding id", &self.binding_id)?;
        validate_token("execution id", &self.execution.execution_id)?;
        validate_token("trace id", &self.execution.trace_id)?;
        ensure!(
            !self.inputs.is_empty(),
            "native service invocation has no inputs"
        );
        Ok(())
    }
}

impl NativeServiceResult {
    pub fn validate(&self) -> Result<()> {
        ensure!(
            self.schema_version == NATIVE_SERVICE_PROTOCOL_VERSION,
            "unsupported native service result schema version `{}`",
            self.schema_version
        );
        for output in &self.outputs {
            ensure!(
                output.object.size_bytes() > 0,
                "native service returned an empty object for contract `{}`",
                output.contract.as_str()
            );
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::release::ContentDigest;

    // Reference JSON produced by Valle core at the pinned revision (the
    // version Sact services build against) for the same values. If these
    // tests fail, Grundyoke no longer speaks protocol version 1.
    const VALLE_INVOCATION: &str = r#"{"schema_version":1,"job_id":"grundyoke-7","idempotency_key":"grundyoke-7","execution":{"execution_id":"grundyoke-7","trace_id":"trace-1","scope":{"visibility":"public"},"deadline_unix_ms":null},"binding_id":"pdf-text","inputs":[{"contract":"document.pdf","object":{"store_id":"primary","bucket":"sact-inputs","object_key":"inputs/blake3/aa","digest":{"algorithm":"blake3","hex":"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"},"size_bytes":5,"media_type":"application/pdf"}}]}"#;
    const VALLE_RESULT: &str = r#"{"schema_version":1,"outputs":[{"contract":"document.text","object":{"store_id":"primary","bucket":"sact-outputs","object_key":"outputs/x/y.txt","digest":{"algorithm":"blake3","hex":"bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb"},"size_bytes":9,"media_type":"text/plain"},"emitted_records":1}]}"#;

    #[test]
    fn invocation_serializes_exactly_as_valle_core_did() -> Result<()> {
        let invocation = NativeServiceInvocation {
            schema_version: NATIVE_SERVICE_PROTOCOL_VERSION,
            job_id: "grundyoke-7".into(),
            idempotency_key: "grundyoke-7".into(),
            execution: ExecutionContext {
                execution_id: "grundyoke-7".into(),
                trace_id: "trace-1".into(),
                scope: DataScope::Public,
                deadline_unix_ms: None,
            },
            binding_id: "pdf-text".into(),
            inputs: vec![TypedObjectRef {
                contract: ContractId::declared("document.pdf")?,
                object: ObjectRef::immutable(
                    "primary",
                    "sact-inputs",
                    "inputs/blake3/aa",
                    ContentDigest::blake3("a".repeat(64))?,
                    5,
                    "application/pdf",
                )?,
            }],
        };
        invocation.validate()?;
        assert_eq!(serde_json::to_string(&invocation)?, VALLE_INVOCATION);
        Ok(())
    }

    #[test]
    fn valle_core_results_and_failures_parse() -> Result<()> {
        let result: NativeServiceResult = serde_json::from_str(VALLE_RESULT)?;
        result.validate()?;
        assert_eq!(result.outputs[0].contract.as_str(), "document.text");
        assert_eq!(result.outputs[0].object.size_bytes(), 9);
        assert_eq!(result.outputs[0].emitted_records, 1);
        // CPM persists outputs re-serialized; keep Valle's shape.
        let reserialized = serde_json::to_string(&serde_json::json!({
            "schema_version": 1, "outputs": [&result.outputs[0]]
        }))?;
        assert_eq!(
            serde_json::from_str::<serde_json::Value>(&reserialized)?,
            serde_json::from_str::<serde_json::Value>(VALLE_RESULT)?
        );

        let extra = VALLE_RESULT.replacen('{', r#"{"surprise":1,"#, 1);
        assert!(serde_json::from_str::<NativeServiceResult>(&extra).is_err());

        let failure: NativeServiceFailure = serde_json::from_str(
            r#"{"request_id":"r1","code":"bad_input","message":"no","retryable":false}"#,
        )?;
        assert_eq!(failure.to_string(), "bad_input (r1): no");
        Ok(())
    }
}
