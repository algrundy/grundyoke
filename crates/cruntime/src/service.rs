//! External Sact invocation, adapted from Valle's Vworker native HTTP client.
//! CPM supplies the approved binding and pinned input. The service exchanges
//! typed object references over HTTP, and Grundyoke verifies every output it retains.
//!
//! The protocol types below are Grundyoke's copy of Sact's native service
//! protocol version 1 (decision 0011). Sact services still build against
//! Valle core, so these shapes must match Valle core at
//! `c2d905e94f10cb2eab58ca4b04bf90e20ad7ac00` (`services.rs`, `context.rs`,
//! `jobs.rs`, `transport.rs`). Only what Grundyoke sends or reads is modelled.

use std::{path::PathBuf, time::Duration};

use anyhow::{Context, Result, bail, ensure};
use bytes::{Bytes, BytesMut};
use futures_util::StreamExt;
use object_store::{
    ClientOptions, ObjectStore, ObjectStoreExt, PutMode, PutOptions,
    aws::{AmazonS3, AmazonS3Builder},
    path::Path,
};
use reqwest::{Client, Response, Url};
use serde::{Deserialize, Serialize};

use crate::vact::{
    ComponentId, ComponentVersion, ContractId, InputArtifact, ObjectRef, label, read_capped,
    verify_bytes,
};

const MAX_REPLY_BYTES: usize = 1024 * 1024;
const MAX_ARTIFACT_BYTES: u64 = 64 * 1024 * 1024;

const NATIVE_SERVICE_INVOCATION_PATH: &str = "/v1/invoke";
const NATIVE_SERVICE_PROTOCOL_VERSION: u32 = 1;
// Caller-identity headers Sact services require. The names keep their Valle
// prefix because that is what the services read.
const DEPLOYMENT_HEADER: &str = "x-valle-deployment-id";
const PRINCIPAL_HEADER: &str = "x-valle-principal-id";
const SPACE_HEADER: &str = "x-valle-space-id";

/// The request body for `POST /v1/invoke`. Grundyoke always sends public
/// scope and no catalog transform, so neither is modelled.
#[derive(Debug, Serialize)]
struct NativeServiceInvocation {
    schema_version: u32,
    job_id: String,
    idempotency_key: String,
    execution: ExecutionContext,
    binding_id: String,
    inputs: Vec<TypedObjectRef>,
}

#[derive(Debug, Serialize)]
struct ExecutionContext {
    execution_id: String,
    trace_id: String,
    scope: DataScope,
    deadline_unix_ms: Option<u64>,
}

/// Serializes as `{"visibility":"public"}`.
#[derive(Debug, Serialize)]
#[serde(tag = "visibility", rename_all = "snake_case")]
enum DataScope {
    Public,
}

#[derive(Debug, Serialize)]
struct TypedObjectRef {
    contract: ContractId,
    object: ObjectRef,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct NativeServiceResult {
    schema_version: u32,
    outputs: Vec<PublishedOutput>,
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
struct NativeServiceFailure {
    #[serde(default)]
    request_id: Option<String>,
    code: String,
    message: String,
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
    fn validate(&self) -> Result<()> {
        use crate::vact::validate_token;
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
    fn validate(&self) -> Result<()> {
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

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ServiceBinding {
    pub tool: String,
    pub description: String,
    pub service_id: ComponentId,
    pub version: ComponentVersion,
    pub endpoint: String,
    pub deployment_id: String,
    pub binding_id: String,
    pub token_file: PathBuf,
    pub input_contract: ContractId,
    pub input_media_type: String,
    pub output_contract: ContractId,
    pub max_input_bytes: u64,
    pub max_output_bytes: u64,
    pub timeout_seconds: u64,
    pub storage: StorageBinding,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct StorageBinding {
    pub resource_file: PathBuf,
    pub endpoint: String,
    pub store_id: String,
    pub bucket: String,
    pub input_prefix: String,
    pub output_prefix: String,
}

impl ServiceBinding {
    pub fn validate(&self) -> Result<()> {
        ensure!(
            !self.tool.is_empty()
                && self.tool.len() <= 64
                && self.tool == sact::component_tool_name(&self.tool),
            "tool name must use 1–64 letters, digits, underscores, or hyphens"
        );
        ensure!(
            !self.description.trim().is_empty() && self.description.len() <= 1024,
            "service description must contain 1–1024 bytes"
        );
        base_url(&self.endpoint)?;
        base_url(&self.storage.endpoint)?;
        ComponentId::declared(&self.deployment_id).context("invalid service deployment id")?;
        ComponentId::declared(&self.binding_id).context("invalid service binding id")?;
        ensure!(
            (1..=MAX_ARTIFACT_BYTES).contains(&self.max_input_bytes)
                && (1..=MAX_ARTIFACT_BYTES).contains(&self.max_output_bytes),
            "input and output limits must be between 1 byte and 64 MiB"
        );
        ensure!(
            (1..=300).contains(&self.timeout_seconds),
            "timeout must be 1–300 seconds"
        );
        for prefix in [&self.storage.input_prefix, &self.storage.output_prefix] {
            ensure!(
                !prefix.is_empty() && Path::parse(prefix)?.as_ref() == prefix,
                "storage prefixes must be nonempty canonical object paths"
            );
        }
        // Reuse the wire type's validation for the configured store route and MIME type.
        let _ = ObjectRef::immutable(
            &self.storage.store_id,
            &self.storage.bucket,
            format!("{}/probe", self.storage.input_prefix),
            crate::vact::blake3(b"probe"),
            5,
            &self.input_media_type,
        )?;
        Ok(())
    }
}

#[derive(Deserialize)]
struct MinioResource {
    schema_version: u32,
    kind: String,
    endpoint: String,
    region: String,
    access_key_id: String,
    secret_access_key: String,
    #[serde(default)]
    allow_http: bool,
}

pub struct ServiceOutput {
    pub published: PublishedOutput,
    pub bytes: Bytes,
}

pub async fn invoke(
    binding: &ServiceBinding,
    input: InputArtifact,
    job_key: &str,
    trace_id: String,
) -> Result<Vec<ServiceOutput>> {
    let timeout = Duration::from_secs(binding.timeout_seconds);
    tokio::time::timeout(timeout, exchange(binding, input, job_key, trace_id))
        .await
        .context("external service invocation timed out")?
}

async fn exchange(
    binding: &ServiceBinding,
    input: InputArtifact,
    job_key: &str,
    trace_id: String,
) -> Result<Vec<ServiceOutput>> {
    ensure!(
        (1..=binding.max_input_bytes).contains(&input.size_bytes),
        "service input is empty or exceeds its byte limit"
    );
    let base = base_url(&binding.endpoint)?;
    let token = tokio::fs::read_to_string(&binding.token_file)
        .await
        .context("read external service bearer token")?;
    let token = token.strip_suffix('\n').unwrap_or(&token);
    ensure!(
        (16..=1024).contains(&token.len())
            && token.bytes().all(|byte| (0x21..=0x7e).contains(&byte)),
        "external service bearer token must contain 16–1024 printable ASCII characters"
    );
    let client = Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .no_proxy()
        .build()?;

    // The deployment and local public caller identity are set by the
    // approved binding. Tool arguments carry only an artifact and version.
    let request = |method, path| -> Result<_> {
        Ok(client
            .request(method, base.join(path)?)
            .bearer_auth(token)
            .header(DEPLOYMENT_HEADER, &binding.deployment_id)
            .header(PRINCIPAL_HEADER, "valle:vworker")
            .header(SPACE_HEADER, "valle:public"))
    };

    #[derive(Deserialize)]
    struct Identity {
        service_id: String,
        deployment_id: String,
    }
    let info = request(reqwest::Method::GET, "/v1/info")?
        .send()
        .await
        .context("read external service identity")?
        .error_for_status()?;
    let info: Identity =
        serde_json::from_slice(&reply(info).await?).context("decode external service identity")?;
    ensure!(
        info.service_id == binding.service_id.as_str()
            && info.deployment_id == binding.deployment_id,
        "external service identity does not match the registered service and deployment"
    );
    request(reqwest::Method::GET, "/health/ready")?
        .send()
        .await?
        .error_for_status()
        .context("external service is not ready")?;

    let store = object_store(&binding.storage).await?;
    let bytes = tokio::task::spawn_blocking(move || {
        let bytes = read_capped(&input.path, input.size_bytes)?;
        verify_bytes(&bytes, &input.digest, input.size_bytes)?;
        Ok::<_, anyhow::Error>((bytes, input))
    })
    .await
    .context("external service input reader stopped")??;
    let (bytes, input) = bytes;
    let route = &binding.storage;
    let key = format!(
        "{}/{}",
        route.input_prefix,
        label(&input.digest).replace(':', "/")
    );
    let source = ObjectRef::immutable(
        &route.store_id,
        &route.bucket,
        &key,
        input.digest,
        input.size_bytes,
        &binding.input_media_type,
    )?;
    let options = PutOptions::from(PutMode::Create);
    match store
        .put_opts(&Path::parse(&key)?, Bytes::from(bytes).into(), options)
        .await
    {
        Ok(_) => {}
        Err(
            object_store::Error::AlreadyExists { .. } | object_store::Error::Precondition { .. },
        ) => {
            read_object(&store, &source)
                .await
                .context("verify existing service input")?;
        }
        Err(error) => return Err(error).context("publish service input"),
    }

    let invocation = NativeServiceInvocation {
        schema_version: NATIVE_SERVICE_PROTOCOL_VERSION,
        job_id: job_key.to_owned(),
        idempotency_key: job_key.to_owned(),
        execution: ExecutionContext {
            execution_id: job_key.to_owned(),
            trace_id,
            scope: DataScope::Public,
            deadline_unix_ms: None,
        },
        binding_id: binding.binding_id.clone(),
        inputs: vec![TypedObjectRef {
            contract: input.contract,
            object: source,
        }],
    };
    invocation.validate()?;
    let response = request(reqwest::Method::POST, NATIVE_SERVICE_INVOCATION_PATH)?
        .json(&invocation)
        .send()
        .await
        .context("invoke external service")?;
    let status = response.status();
    let reply = reply(response).await?;
    if !status.is_success() {
        let failure = serde_json::from_slice::<NativeServiceFailure>(&reply).ok();
        match failure {
            Some(failure) => bail!("service HTTP {status}: {failure}"),
            None => bail!("service invocation failed with HTTP {status}"),
        }
    }
    let result: NativeServiceResult =
        serde_json::from_slice(&reply).context("decode external service result")?;
    result.validate()?;
    ensure!(
        !result.outputs.is_empty(),
        "external service returned no outputs"
    );

    // Validate the entire result before opening any returned object reference.
    let mut total = 0_u64;
    for output in &result.outputs {
        let object = &output.object;
        ensure!(
            output.contract == binding.output_contract,
            "service emitted an undeclared output contract"
        );
        ensure!(
            object.store_id() == route.store_id
                && object.bucket() == route.bucket
                && object
                    .object_key()
                    .strip_prefix(&route.output_prefix)
                    .is_some_and(|tail| tail.starts_with('/') && tail.len() > 1)
                && Path::parse(object.object_key())?.as_ref() == object.object_key(),
            "service output is outside the registered storage route"
        );
        total = total
            .checked_add(object.size_bytes())
            .context("service output size overflow")?;
        ensure!(
            total <= binding.max_output_bytes,
            "service output exceeds its byte limit"
        );
    }
    let mut outputs = Vec::with_capacity(result.outputs.len());
    for published in result.outputs {
        let bytes = read_object(&store, &published.object)
            .await
            .context("verify service output")?;
        outputs.push(ServiceOutput { published, bytes });
    }
    Ok(outputs)
}

async fn object_store(binding: &StorageBinding) -> Result<AmazonS3> {
    let resource: MinioResource = serde_json::from_slice(
        &tokio::fs::read(&binding.resource_file)
            .await
            .context("read Sact MinIO resource file")?,
    )
    .context("parse Sact MinIO resource file")?;
    let endpoint = base_url(&binding.endpoint)?;
    ensure!(
        resource.schema_version == 1
            && resource.kind == "minio"
            && base_url(&resource.endpoint)? == endpoint,
        "MinIO resource does not match the registered storage endpoint"
    );
    ensure!(
        !resource.access_key_id.is_empty() && !resource.secret_access_key.is_empty(),
        "MinIO resource is missing credentials"
    );
    AmazonS3Builder::new()
        .with_endpoint(endpoint.as_str().trim_end_matches('/'))
        .with_region(resource.region)
        .with_bucket_name(&binding.bucket)
        .with_access_key_id(resource.access_key_id)
        .with_secret_access_key(resource.secret_access_key)
        .with_client_options(ClientOptions::new().with_allow_http(resource.allow_http))
        .build()
        .context("configure Sact object store")
}

async fn read_object(store: &AmazonS3, object: &ObjectRef) -> Result<Bytes> {
    let result = store.get(&Path::parse(object.object_key())?).await?;
    ensure!(
        result.meta.size == object.size_bytes(),
        "object size differs from its reference"
    );
    let mut stream = result.into_stream();
    let mut body = BytesMut::new();
    while let Some(chunk) = stream.next().await {
        let chunk = chunk?;
        ensure!(
            body.len().saturating_add(chunk.len()) as u64 <= object.size_bytes(),
            "object exceeded its referenced size"
        );
        body.extend_from_slice(&chunk);
    }
    let bytes = body.freeze();
    verify_bytes(&bytes, object.digest(), object.size_bytes())?;
    Ok(bytes)
}

async fn reply(mut response: Response) -> Result<Vec<u8>> {
    let mut body = Vec::new();
    while let Some(chunk) = response.chunk().await? {
        ensure!(
            body.len().saturating_add(chunk.len()) <= MAX_REPLY_BYTES,
            "external service reply exceeds 1 MiB"
        );
        body.extend_from_slice(&chunk);
    }
    Ok(body)
}

fn base_url(value: &str) -> Result<Url> {
    let url = Url::parse(value).context("parse configured endpoint")?;
    let loopback = url.host_str().is_some_and(|host| {
        host.trim_matches(['[', ']'])
            .parse::<std::net::IpAddr>()
            .is_ok_and(|address| address.is_loopback())
    });
    ensure!(
        (url.scheme() == "https" || (url.scheme() == "http" && loopback))
            && url.host().is_some()
            && url.path() == "/"
            && url.username().is_empty()
            && url.password().is_none()
            && url.query().is_none()
            && url.fragment().is_none(),
        "configured endpoint must be an HTTPS origin or a loopback HTTP origin"
    );
    Ok(url)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vact::ContentDigest;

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
