# 0002 — Reuse Vact components and Sact services

- Status: **completed 2026-12-24** (closed at the lead's direction). Slices 1–3 (single-process WASM) are verified below. Slice 4 is withdrawn: [decision 0016](../../decisions/0016-retire-external-sact-services.md) removed the external Sact service path, so managed startup and idle parking will not be built. The pending Wallace check for the component tool was met later, in [plan 0013](../active/0013-capability-contract.md) and [plan 0021](0021-capability-sources.md#verification). The reuse tables below describe the Valle-era build. Decisions [0011](../../decisions/0011-own-vact-release-format.md) and [0012](../../decisions/0012-capability-contract-in-grundyoke.md) later removed the Valle `core` and `vact-host-bindings` dependencies. Open component-host gaps moved to the [capabilities runbook](../../runbooks/components/capabilities.md#limits-of-this-slice).
- Owner: development agent (Claude Code), on instruction from the human lead.
- Decision record: [0003 — Hosting signed Vact releases](../../decisions/0003-vact-component-hosting.md) (Proposed).
- Runbook: [docs/runbooks/components/capabilities.md](../../runbooks/components/capabilities.md) (was `vact.md`; the contract moved into Grundyoke in decision 0012).

## Objective

An operator registers an existing component release. Wallace and the human CLI discover and invoke the same capability through Grundyoke's MCP interface. `inspect` identifies the exact release and its inputs and outputs. Vact's existing CSV-to-JSON release path is the first proof. The FEC INDIV workflow remains a regression check.

## Existing implementations

| Source | What Grundyoke can reuse |
| --- | --- |
| `~/flatfoot-intelligence/vact` | Canonical `valle:vact@1.0.0` WIT, guest SDK, generated Wasmtime host bindings, catalog metadata, and `vactl` packaging and Ed25519-signed publication of BLAKE3-addressed releases. |
| `~/flatfoot-intelligence/valle/crates/vworker` | The artifact resolver, keyring, disk cache, compiled-component cache, Wasmtime host, and native HTTP client. The active host is `src/adapters/wasmtime.rs`. |
| `~/flatfoot-intelligence/sact` | The native HTTP contract, including identity, authenticated invocation, typed artifact references, limits, and drain behavior. `vfec` and `sact-structured` have parser and lineage fixtures for later FEC work. |
| `~/flatfoot-intelligence/valle/crates/vpm` | The standalone CPU and memory budget and the wake, wait, and park decisions. |

## Slices

1. **Done.** Run the released CSV component in `cruntime` with one shared engine, a bounded compiled cache, fresh guest state per call, verified release and input references, scoped handles, limits, and an input cap applied before reading. The FEC archive path is unchanged and still streams.
2. **Done, except the Wallace check.** Operator registration, CPM approval and policy, MCP discovery, pinned admission, execution outside the database lock, and committed output references and receipts. A second release is registered without rebuilding, and the old receipt keeps its digest.
3. **Done.** 67 concurrent calls through one long-lived `grundyoke mcp` with four slots. Queued work, peak active calls, process, file descriptor, and thread counts, and a receipt per call were checked. The FEC 1980 import was rerun with source-line provenance.
4. **Partly done.** Native Sact invocation works for an already-running service. Managed startup and idle parking using Valle's VPM planner remain pending.

### Native service implementation order

1. **Done. Invoke an independently started service.** `register-service` records an immutable operator-approved binding. CPM exposes it through existing MCP discovery and invocation. The runtime reuses Valle Core wire types and Vworker's HTTP client behavior for identity, authentication, deadlines, and bounded responses.
2. **Done. Prove the artifact handoff.** The adapter stages a pinned local input in one configured MinIO store and validates the returned contracts and storage routes before verifying and retaining the exact output. CPM publishes the attempt and receipt using the shared gate and execution slots. See the [runbook](../../runbooks/components/native-services.md).
3. **Add Grundyoke-managed startup after invocation works.** Reuse the OCI image digest, startup, and health information in `NativeServiceDescriptor`. A local Podman launcher can start one approved service revision for compatible calls. CPM applies the budget using VPM, coalesces concurrent starts, reports queued work, and parks the instance after its idle timeout. Capacity stays reserved until exit is observed. Confirm one cold start for a burst, idle shutdown, and wake on the next request. The Grundyoke process is the caller; the managed container runs the Sact service image.

## What was reused

| Reused | How |
|---|---|
| Vact `crates/vact-host-bindings` (WIT, `bindgen!` output, `ABI`, `WIT`) | Git dependency pinned to vact `f32f4bdf`. Grundyoke links the host interface with it and compares published WIT bytes to it. |
| Valle `crates/core` (`ComponentRelease`, `ComponentDescriptor`, `ContentDigest`, `ObjectRef`, `SignedObjectRef`, `descriptor_signature_payload`, `InvocationLimits`, `ComponentOutput`, `ComponentFailure`) | Git dependency pinned to valle `c2d905e9`. Release JSON is parsed and validated with Valle's own types. |
| Vworker `adapters/cache/keyring.rs`, `adapters/cache/aux.rs` | Ported to `crates/cruntime/src/vact/release.rs`: keyring JSON format, signature verification, size and digest checks. |
| Vworker `adapters/wasmtime.rs` (`HostState`, host functions, failure mapping, fuel and limit setup, outcome validation) | Ported to `crates/cruntime/src/vact/host.rs` and `mod.rs`. Resident instances and database clients were removed. Logs go to stderr. |
| Vworker `component_cache.rs` | Ported to `crates/cruntime/src/vact/cache.rs` (generic value type, same LRU and weight rule). |
| Vworker `tests/wasmtime.rs` CSV smoke test | Reproduced through Grundyoke's user path with the same fixture (`vact/fixtures/companies.csv`) and the same expected rows. |
| `vactl::publish` | Used unchanged to package, validate, content-address, and sign the test releases, with a local filesystem store instead of MinIO. See "Producing the test release". |

Vworker itself is not a dependency. It brings NATS, Postgres, ClickHouse, and S3 clients, and it keeps guests resident.

## What changed in Grundyoke

| Area | Change |
|---|---|
| `Cargo.toml` | Workspace dependencies: `base64`, `blake3`, tokio `sync` and `time`, and the two pinned git dependencies. |
| `crates/cruntime/src/vact/` | New: release verification, host state, compiled cache, `VactHost` (engine, linker, slots, single-flight compile, per-call store, counters). |
| `crates/crules` | `policies/local-components.star`, `decide_component`, and a shared evaluator. The FEC policy is unchanged. |
| `crates/sact` | `ComponentArgs`, `ComponentTool`, `DERIVE_ARTIFACT`, `component_tool_name`. |
| `crates/cpm/src/components.rs` + `schema.sql` | New: artifact store, `register_release`, `component_tools`, `invoke` (admit, slot, run, complete), receipts, read-only `releases` and `read_artifact`. The tables are `artifacts`, `component_releases`, `component_calls`, and `component_outputs`. |
| `crates/cpm/src/local.rs` | `Coordinator::open` takes a `HostConfig`, records the component policy, and marks `queued` as well as `running` attempts interrupted on startup. The FEC path is unchanged. |
| `crates/cmcp` | `tools/list` adds approved component tools from CPM. `tools/call` routes non-FEC tools to `Coordinator::invoke` without `spawn_blocking` around the whole call. |
| `crates/grundyoke` | `register`, `releases`, `artifact add`/`get`, and `--execution-slots`, `--compiled-cache-mib`, `--max-input-kib`. `mcp` prints runtime counters on exit. |
| `crates/wallace` | The preamble explains digest-only component calls and receipt reporting. |
| `tests/vact-csv-to-json/mcp_client.py` | New external MCP client for sequential and burst verification. |
| Docs | `docs/runbooks/components/vact.md`, decision 0003, `ARCHITECTURE.md` §2/§4/§5/§7/§10/§11, the READMEs, and the crate status headers (several still said "scaffold only"). |

## Producing the test release

The CSV guest was built from the vact checkout at `f32f4bdf` into a scratch target directory, so no files inside vact changed. The releases were signed with a development key generated for this test. The key is not committed.

```sh
cd $VACT && CARGO_TARGET_DIR=$WORK/vact-target cargo build --locked --release \
  --target wasm32-unknown-unknown -p vact-csv-to-json
wasm-tools component new $WORK/vact-target/wasm32-unknown-unknown/release/vact_csv_to_json.wasm \
  -o $WORK/vact_csv_to_json.component.wasm
# 0.2.0: identical code, different bytes (component version metadata).
wasm-tools metadata add --version 0.2.0 $WORK/vact_csv_to_json.component.wasm \
  -o $WORK/vact_csv_to_json-0.2.0.component.wasm
openssl genpkey -algorithm ED25519 -outform DER -out dev.der
tail -c 32 dev.der | base64 -w0 > signing.secret
openssl pkey -inform DER -in dev.der -pubout -outform DER | tail -c 32 | base64 -w0 > signing.pub
printf '{"development":"%s"}\n' "$(cat signing.pub)" > keyring.json
export VACT_SIGNING_KEY_ID=development VACT_SIGNING_SECRET_KEY=$(cat signing.secret)
vact-publish-local objects $WORK/vact_csv_to_json.component.wasm virgil.csv-to-json 0.1.0 \
  $VACT/catalog/csv-to-json.json > release-0.1.0.json
vact-publish-local objects $WORK/vact_csv_to_json-0.2.0.component.wasm virgil.csv-to-json 0.2.0 \
  $VACT/catalog/csv-to-json.json > release-0.2.0.json
```

`vact-publish-local` is a throwaway shim outside both repositories. It path-depends on `$VACT/tools/vactl` and `$VALLE/crates/core`, so it cannot be committed portably. Its whole body calls the unmodified `vactl::publish` with `object_store::local::LocalFileSystem::new_with_prefix(OBJECT_DIR)`, `store_id "local"`, bucket `valle-components`, ABI `valle:vact@1.0.0`, input `document.csv`, output `records.csv.json`, no extra capabilities, the given catalog JSON, and `ReleaseSigner::from_base64` from the two environment variables. It then prints the release as JSON.

| Release | Artifact (BLAKE3) | Descriptor (BLAKE3) |
|---|---|---|
| 0.1.0 | `07aec9bf…e9cd2` | `3d75ae97…137cb` |
| 0.2.0 | `c19ab92a…efc16` | `f4815c34…2cd6c` |

The `release.json` committed in vact predates the current format: its ABI is `virgil:vact@1.0.0` and its descriptor schema is 2, while Valle core now expects 3. It was not used.

## Verification (2026-12-07, Rust 1.100, Linux)

Builds used the local-checkout redirect from the runbook, because GitLab was unreachable from the build environment.

| Command | Result |
|---|---|
| `cargo fmt --all -- --check` | Pass |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | Pass |
| `cargo test --workspace --locked` | Pass. 7 unit tests: host handle and output scoping, compiled-cache eviction, digest labels and capped reads, artifact store idempotence, component policy. |

Before any change, the existing FEC human path (`fec_download`, then `fec_import` with `max_rows` 25) passed on a scratch state with parser SHA-256 `2a30fc5a…7bb9f`.

The final acceptance run used the final binary on a fresh state directory `$A`. `C="target/debug/grundyoke --state $A"`, `SMALL` is `companies.csv` (`blake3:c44b5c89…17e3f7`, 102 bytes), and `LARGE` is a generated 9,000-row CSV (`blake3:9792f329…21380f`, 357,794 bytes).

| # | Command | Result |
|---|---|---|
| 1 | `$C register --release release-0.1.0.json --objects objects --keyring keyring.json`; `$C artifact add companies.csv` | Release 1 approved, tool `virgil_csv-to-json`, artifact `blake3:07aec9bf…`. |
| 2 | `$C call virgil_csv-to-json '{"input":"$SMALL"}'`; `$C artifact get <output>`; `$C inspect 1` | Receipt: release 0.1.0 with descriptor and artifact digests, input `$SMALL` (102 bytes, `document.csv`), output `blake3:50e8d523…1649c` (145 bytes, 2 records), compiled cache `miss`. The output is `[{"cik":"0000320193","name":"Apple, Inc.",…},{"cik":"0000789019","name":"Microsoft Corporation",…}]`. Inspect shows actor `human`, effect `derive_artifact`, the policy decision, and status `completed`. |
| 3 | `mcp_client.py --state $A --tool virgil_csv-to-json --input $SMALL --calls 2 --sequential` | One `grundyoke mcp` process. Compiled cache `["miss","hit"]`; runtime hits 1, misses 1, entries 1. All checks pass. |
| 4a | Register 0.2.0 with one byte of the component flipped | Refused: `object blake3:c19ab92a… digest mismatch`. |
| 4b | Register 0.2.0 with embedded `default_limits` raised | Refused: `release descriptor differs from the signed descriptor object`. (Editing `accepts` is refused earlier by Valle core's catalog validation.) |
| 4c | Register 0.2.0 against a keyring with a different key for `development` | Refused: `signature error: Verification equation was not satisfied`. |
| 4d | Register a newly signed 0.1.0 built from the 0.2.0 bytes | Refused: `virgil.csv-to-json@0.1.0 is already registered with descriptor blake3:3d75ae97…; a release version cannot change`. Re-registering the original 0.1.0 returns `already_registered: true`. |
| 4e | Flip one byte of Grundyoke's stored 0.1.0 component, call from a new process, restore | Attempt 4 `failed`: `artifact_verification_failed: object blake3:07aec9bf… digest mismatch`. No outputs. |
| 5 | Same binary (mtime unchanged): `$C register --release release-0.2.0.json …`; call with no version; call with `"version":"0.1.0"`; `$C inspect 1` | 0.2.0 approved as release 2. The default call ran 0.2.0 (`blake3:c19ab92a…`). The pinned call ran 0.1.0 (`blake3:07aec9bf…`). Run 1's receipt still names 0.1.0, descriptor `blake3:3d75ae97…`, artifact `blake3:07aec9bf…`. `tools/list` describes "approved versions: 0.1.0, 0.2.0". |
| 6 | `mcp_client.py --state $A --tool virgil_csv-to-json --input $LARGE --calls 67 --slots 4` | Exit 0 in 1.4 s. 67 responses with receipts, 67 completed attempts with outputs, cache 1 miss and 66 hits. Peak active 4 by every measure: runtime counter, maximum `active_at_start`, and overlap of slot tenures. Up to 66 attempts were seen `queued` in SQLite while at most 4 were `running`. File descriptors 10 → 13. Threads 35 → 36. Child processes 0. Server exit 0. |
| 7 | `$C call fec_search '{"cycle":1980}'`; `$C --max-download-mib 32 call fec_download '{"cycle":1980}'`; `$C call fec_import '{"cycle":1980,"sha256":"a670edc1…66a20","max_rows":25}'` | Import 1: 25 rows, `prefix`, parser `2a30fc5a…7bb9f` (same as before the change). The retained archive's SHA-256 matches the receipt. `source_line` runs 1..25 with no gaps, and all 25 rows' 21 fields equal the archive line at their `source_line`. Retrying the import returned the same receipt. The FEC policy digest `6aafdcc0…` is unchanged. |

Additional check: SIGKILL of `grundyoke mcp` during a 67-call burst left 11 completed, 52 queued, and 4 running attempts. The next writer marked all 56 unfinished attempts `interrupted`, and none of them has outputs.

Measured trade-off: with parallel compilation on, the first compile took about 200 ms and threads peaked at 69. A gate-free version, where each queued admission parked one blocking thread on the mutex, peaked at 133 threads. The final configuration compiles serially in about 760 ms, and a cached call holds its slot for about 36 ms.

## Native service verification (2026-12-07)

- Ran a real Vextract binary on loopback with its PDF binding and a temporary MinIO server. Registered `sact_vextract_pdf`, added a generated one-page PDF, ran `grundyoke call`, and reopened the output using `grundyoke artifact get`. The result contained the exact test text and page 1. `grundyoke inspect` recorded the approved binding, input, output, policy decision, and idempotency key.
- The repeated call returned the same output and idempotency key. Registering changed configuration under the same version was refused. A new version whose approved output route disagreed with Vextract produced a failed attempt. An explicit pin to the earlier version still returned its original receipt.
- Stdio `tools/list` advertised the registered service. Replayed the signed Vact CSV guest and the live 1980 FEC 25-row import. The CSV output matched the original fixture, and all 25 FEC rows matched their `source_line` in the retained ZIP.
- `cargo fmt --check`, `cargo test --locked --offline --workspace`, and `cargo clippy --locked --offline --workspace --all-targets -- -D warnings` passed.

## Not verified / pending

- **Wallace with the Vact CSV tool.** The original CSV proof exercised the MCP interface directly. The model-driven Vact call remains pending.
- **Wallace with the native service.** A separate check used the cached Qwen 3.5 9B model on local CPU. The inference request timed out before a tool call, so service discovery and invocation are verified through MCP and the human CLI.
- Grundyoke-managed startup, health supervision, and idle parking of service images.
- Fetching the pinned dependencies from GitLab. The build environment could not reach GitLab, so only the local-checkout redirect was exercised.
- Retrieving releases from MinIO, revocation, multiple-input components, configuration entries, and capabilities beyond read, write, progress, log, and clock.
- Fuel, memory, and timeout failures of a real guest were not triggered. Their mapping is ported unchanged from Vworker.
