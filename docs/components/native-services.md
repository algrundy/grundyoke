# External Sact services

An operator can register an independently running Sact service as an MCP tool. A caller passes a pinned Grundyoke artifact digest and optionally a registered version. CPM authorizes the request and records the resulting attempt and receipt.

## Run Vextract on a local PDF

Start MinIO and create the `valle-evidence` bucket. In the Sact repository, use `runners/vextract/examples/pdf-text-config.json` and a real `minio-primary.json` based on the resource template. Set the MinIO resource to the running endpoint, have Vextract listen on `127.0.0.1:8083`, and set the PDF binding's space to `valle:public` with public execution scope. Start Vextract with an operator-provided bearer token:

```sh
SACT_AUTH_TOKEN_FILE=/path/to/token \
  cargo run --locked -p vextract -- serve \
  --config /path/to/vextract.json --resources /path/to/resources
```

Save this as `vextract-binding.json` and match the values to the running service. Secret file paths are relative to the binding file. SQLite holds file references and binding metadata.

```json
{
  "tool": "sact_vextract_pdf",
  "description": "Extract page-addressed text from a PDF with a text layer.",
  "service_id": "vextract",
  "version": "0.2.0",
  "endpoint": "http://127.0.0.1:8083",
  "deployment_id": "00000000-0000-0000-0000-000000000001",
  "binding_id": "pdf-text",
  "token_file": "token",
  "input_contract": "document.pdf",
  "input_media_type": "application/pdf",
  "output_contract": "document-text-v1",
  "max_input_bytes": 1048576,
  "max_output_bytes": 8388608,
  "timeout_seconds": 30,
  "storage": {
    "resource_file": "resources/minio-primary.json",
    "endpoint": "http://127.0.0.1:9000",
    "store_id": "primary",
    "bucket": "valle-evidence",
    "input_prefix": "sources",
    "output_prefix": "document-text"
  }
}
```

Use one Grundyoke state directory for all commands:

```sh
grundyoke register-service --config /path/to/vextract-binding.json
grundyoke artifact add /path/to/text-layer.pdf
grundyoke call sact_vextract_pdf '{"input":"blake3:<input digest>"}'
grundyoke artifact get '<output digest>'
grundyoke inspect RUN_ID
```

Register changed configuration under a new version. Calls default to the most recently approved binding. Pass `"version":"0.2.0"` to select that version. The same tool appears in `tools/list` over `grundyoke mcp`.

## Execution

- CPM pins the binding and input before queuing the attempt. The service and Vact share the execution slot limit. A stable idempotency key covers the binding and input digest. A repeat call records a new attempt and uses the same service key.
- The adapter uses Grundyoke's own copy of Sact's native protocol version 1 types (`crates/cruntime/src/service.rs`, [decision 0011](../decisions/0011-own-vact-release-format.md)), pinned by tests against reference JSON from Valle core, which Sact services still build against. It sends the public `valle:vworker` and `valle:public` caller identity, checks the configured service and deployment identity, and checks readiness before dispatch. Endpoints accept HTTPS or a loopback HTTP IP. For an independently managed service, the operator supplies the binding version.
- Grundyoke stages the verified input under its digest, validates the returned contract and storage route, and checks output bytes against their digests. It retains verified outputs locally before committing their references in the receipt. Input and output are buffered within the configured caps, each at most 64 MiB. An invocation accepts one input and one declared output contract.
- The operator owns the service and object-store lifecycles. Image launching and idle lifecycle management are a subsequent slice.

The local proof used a real Vextract process and MinIO. Grundyoke reopened the expected text and page map, a retry produced the same output and idempotency key, and an out-of-route output produced a failed attempt. See the [work item](../../work/active/0002-reuse-vact-and-sact.md#native-service-verification-2026-12-07) for verification status.
