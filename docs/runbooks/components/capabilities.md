# Capability components

Grundyoke runs signed WebAssembly capability components inside the `grundyoke` process. A component implements the `grundy:capability@1.0.0` ABI. It lives in a capability repository, such as [Vact](https://gitlab.com/algrundy/vact), and is published with `grundyctl`. Operators can register a single release or sync a signed directory. CPM exposes approved releases as MCP tools. Wallace and humans call that tool with an artifact digest, and each call commits a receipt naming the exact release, the input digest, and the output digest.

Decision records: [0003](../../decisions/0003-vact-component-hosting.md) covers hosting; [0012](../../decisions/0012-capability-contract-in-grundyoke.md) covers the contract and its ownership; [0013](../../decisions/0013-capability-registry.md) proposes a registry of capability sources, and [0022](../../decisions/0022-capability-sources-component-only.md) defines the implemented local directory workflow.

## The contract

Grundyoke owns everything a capability repository and the host must agree on:

| Piece | Where | Used by |
|---|---|---|
| Component ABI (WIT) | `crates/capability/wit/capability-v1.wit`, `capability::WIT` | Host bindings, guest SDK, every release |
| Guest SDK | `crates/capability-sdk` | Capability repositories (git dependency) |
| Host bindings | `capability::host` (feature `host`) | `cruntime`; capability repositories' native tests |
| Release format | `capability::release` | `grundyctl` (writes), `cruntime::vact::verify_release` (reads) |
| Packaging and signing | `crates/grundyctl` | Capability authors and operators |

Grundyoke has no git dependencies. `cargo build --locked -p grundyoke -p grundyctl` builds both binaries.

### Format stability

Two things are byte-sensitive. Changing either is a format version change:

- **The signed payload:** compact JSON of `payload_kind` (`capability_descriptor`), `schema_version` (1), the descriptor `ObjectRef` (fields in declaration order), and `signing_key_id`. Test: `release::tests::signature_payload_bytes_are_stable`.
- **The WIT,** which is published byte for byte with every release and compared with `capability::WIT` at registration.

Every release document refuses unknown fields. Registration also compares the embedded descriptor with the signed descriptor object as whole JSON documents.

## Authoring a component

In the capability repository, depend on `capability-sdk`, pinned by revision:

```toml
capability-sdk = { git = "ssh://git@gitlab.com/algrundy/grundyoke.git", rev = "<commit>" }
```

Implement `capability_sdk::Guest` and `GuestComponent`, then export with `capability_sdk::export!(MyComponent with_types_in capability_sdk);`. Build for `wasm32-unknown-unknown` and wrap the result with `wasm-tools component new`. `grundyctl` refuses WASI imports.

To build a capability repository against a local Grundyoke checkout, redirect the URL for one command. Nothing is written to Git or Cargo configuration:

```sh
export CARGO_NET_GIT_FETCH_WITH_CLI=true GIT_CONFIG_COUNT=1 \
  GIT_CONFIG_KEY_0=url.$HOME/grundycraft/grundyoke.insteadOf \
  GIT_CONFIG_VALUE_0=ssh://git@gitlab.com/algrundy/grundyoke.git
```

## Publishing with grundyctl

```sh
grundyctl keygen --key-id dev --name "Local Vact developer" --secret-key-out dev.key > keyring.json   # once; secret file is mode 0600
grundyctl package --wasm csv.component.wasm --component-id virgil.csv-to-json --version 0.2.0 \
  --input document.csv --output records.csv.json --catalog catalog/csv-to-json.json   # validate only
grundyctl publish  ...same arguments... --out releases \
  --signing-key-id dev --signing-key-file dev.key > release.json
```

`grundyctl` checks the following before it writes anything:

- the artifact is a WebAssembly component, not a core module;
- it imports `grundy:capability/host@1.0.0` and exports `.../guest@1.0.0`;
- it has no WASI imports.

It writes the WIT, the component, and the descriptor into `releases/` by content address (`contracts/`, `objects/`, `descriptors/`), then signs the descriptor reference. Objects are immutable: republishing identical bytes is a no-op, and different bytes at an existing key are an error.

A descriptor names:

- the input contracts the component accepts;
- the output contracts it may emit;
- its host capabilities: `read_input_object` and `write_output_object` always, plus optionally `emit_progress`, `structured_log`, and `monotonic_clock`;
- a catalog with `display_name` and `description`, shown in tool discovery.

## Operator workflow

### Sync a signed directory

Publish requires a catalog or `--display-name` distinct from the component ID. Keep the signing key outside the published directory. The source keyring must contain named public keys, for example `{"dev":{"name":"Local Vact developer","public_key":"<base64>"}}`. Verify the public key with the publisher before adding it. CPM snapshots that file and its SHA-256 on add. Editing the file later has no effect.

```sh
grundyoke source add vact --dir "$PWD/releases" --keyring keyring.json
grundyoke source sync vact
grundyoke source list
grundyoke source approve vact --release virgil.csv-to-json@0.2.0
grundyoke releases
```

Use `--all-staged` instead of `--release` to approve the entire pending set for that source. Production operators should review staged releases. For a development directory you build and sign, add `--auto-approve` at creation or run `grundyoke source trust vact --auto-approve on`. Use `off` to return to staging. Changes apply to new imports. Repeat sync skips identical versions even if still staged. Approving an already approved version fails. Neither trust changes nor removing files revoke existing approvals.

Every mutation is a human run. Save the JSON report even on nonzero exit. Use `grundyoke inspect RUN_ID` for attempt errors. Sync checks the signed set first. A bad index stops the batch before any release. Each listed document then has its own attempt. A broken entry fails the run while the remaining entries continue. Repair the source, resync and review the remaining staged list. A staged call records a denial with the approval command. Only sync reads the original directory. Approved tools keep working offline.

`grundyctl publish` writes immutable `releases/ID/VERSION.json` and rebuilds the listing from those files. Only publish from a directory you control. To rebuild the listing after removing a document, run:

```sh
grundyctl index --out releases --signing-key-id dev --signing-key-file dev.key
```

The mutable `index.json` is a signed object reference with payload kind `capability_source_index` and version 1. It points at immutable `indexes/<blake3 hex>.json`. The listing orders entries by ID then version string. Each entry pins the path, identity and BLAKE3 digest of the release document. The publisher and sync share the strict format in `capability::release`. The runtime checks the index and each descriptor independently. Files outside the signed set do not participate in sync.

### Register one release

Manual registration accepts a named keyring or the legacy `{"dev":"<base64>"}`. Both paths bind each component ID to the public key of the earliest recorded version, including staged versions. A matching ID label on a different key grants nothing. Check the owner name and SHA-256 fingerprint under `releases` or `source list`. A different source may supply an update signed with the same key. Rotating an owner key is deferred.

```sh
grundyoke register --release release.json --objects OBJECT_DIR --keyring keyring.json
grundyoke releases
grundyoke artifact add companies.csv      # prints blake3:<digest>
grundyoke call virgil_csv-to-json '{"input":"blake3:<digest>"}'
grundyoke artifact get blake3:<output digest>
grundyoke inspect RUN_ID
```

Source mutations, `register`, `artifact add`, `call`, `wallace`, and `mcp` take the state directory's writer lock. `source list`, `releases`, `artifact get`, and `inspect` are read-only and work while a writer runs. Registering a new version needs no rebuild. The tool runs the most recently approved version unless the caller passes `"version"`.

Wallace gets the same tool from MCP discovery:

```sh
OPENAI_BASE_URL=http://127.0.0.1:11434/v1 OPENAI_API_KEY=ollama \
  grundyoke wallace --model MODEL 'Convert the CSV artifact blake3:<digest> to JSON and report the receipt.'
```

An MCP client can launch `grundyoke --state PATH mcp`. `tests/vact-csv-to-json/mcp_client.py` is such a client. It runs sequential or concurrent calls through one server and samples durable state and process resources.

## Contract

The tool name is the component ID with characters outside `[A-Za-z0-9_-]` replaced by `_`: `virgil.csv-to-json` becomes `virgil_csv-to-json`. Every component tool takes the arguments in `sact::ComponentArgs`:

| Argument | Meaning |
|---|---|
| `input` | Digest of an artifact Grundyoke holds, `blake3:<64 lowercase hex>`. Data never travels in the call. |
| `contract` | Input contract. Needed only when the release accepts more than one. |
| `version` | Approved release version to run. Defaults to the most recently approved version. |

The effect is `derive_artifact`: the call reads one pinned artifact and writes new content-addressed artifacts. It has no network or dataset effects. `policies/local-components.star` allows the known local actors to run approved releases with that effect.

A completed call returns, and `inspect` shows:

```json
{"attempt_id": 1, "receipt": {
  "release": {"component_id": "virgil.csv-to-json", "version": "0.2.0", "abi": "grundy:capability@1.0.0",
              "descriptor": "blake3:3d75…", "artifact": "blake3:07ae…", "wit_contract": "blake3:85af…",
              "signing_key_id": "development", "release_id": 1},
  "input":   {"digest": "blake3:c44b…", "bytes": 102, "contract": "document.csv"},
  "outputs": [{"contract": "records.csv.json", "digest": "blake3:50e8…", "bytes": 145,
               "emitted_records": 2, "path": "artifacts/blake3/50e8…"}],
  "compiled_cache": "miss", "fuel_consumed": 29807, "limits": {"…": "…"}, "active_at_start": 1,
  "admitted_at": "…", "started_at": "…", "released_at": "…", "finished_at": "…"}}
```

Every digest keeps its algorithm. `started_at` and `released_at` bound the call's execution slot; `finished_at` is the commit.

## How it works

| Step | Owner | Code |
|---|---|---|
| Verify signature, descriptor, WIT, ABI, digests, capabilities; compile and link check | `cruntime::vact` | `release.rs`, `VactHost::check_component` |
| Record trust and attempts, verify the signed listing, store verified bytes and stage or approve | CPM and cruntime | `sources.rs`, `vact::verify_index`, `components.rs` `record_release` |
| List one tool per approved component | CPM, `cmcp` | `component_tools`, `list_tools` |
| Admit: pin release and input, evaluate policy, insert a `queued` attempt | CPM, `crules` | `admit` (one short transaction) |
| Wait for one of `--execution-slots` (default 4) | `cruntime` | `VactHost::acquire` |
| Mark `running`; refuse inputs over `--max-input-kib` before opening them; verify the input digest | CPM, `cruntime` | `invoke`, `VactHost::run` |
| Load the compiled component from the byte-bounded LRU (`--compiled-cache-mib`), or verify the stored component and WIT and compile once | `cruntime` | `VactHost::compiled` |
| New `Store` and guest instance: `start`, `process`, `shutdown` | `cruntime` | `VactHost::run` |
| Publish outputs by digest, then commit outputs, receipt, and status | CPM | `complete` (one short transaction) |

There is one Wasmtime engine per process. Compiled code is cached; guest state never is. The SQLite mutex is held only for admission, the `running` update, and completion. Async callers queue for it on a semaphore, so a burst waits as futures rather than as blocked threads.

Default limits are 64 MiB of memory, 20 billion units of fuel, a 30-second timeout, and 8 MiB of output. A release's `default_limits` can only tighten them. The input cap defaults to 1 MiB. Guests read whole inputs, and the CSV guest itself stops at 1 MiB.

State on disk: `artifacts/<algorithm>/<hex>` (read-only files) and the `artifacts`, `component_releases`, `component_calls`, and `component_outputs` tables in `grundyoke.sqlite3`. The engine, compiled cache, and slot counters are process-lifetime only. `grundyoke mcp` prints the counters to stderr on exit.

## Failure modes

| Failure | Result |
|---|---|
| Untrusted key, bad signature, embedded descriptor differing from the signed object, unknown field, wrong ABI or WIT, digest or size mismatch, unknown host capability, component that does not compile or link | `register` fails. Nothing is recorded. |
| Same component and version registered with a different descriptor | `register` fails. Identical re-registration returns the existing release. |
| Unknown tool or version | Tool error. No attempt is recorded. |
| Release built for a retired ABI (`valle:vact@1.0.0`), or a Valle-era `vactl` release | Not offered in `tools/list`. Calling it by version records a `failed` attempt that says to rebuild against `capability-sdk` and republish under a new version. Registering a Valle-era release fails by payload kind. |
| Malformed arguments, unknown input digest, unaccepted contract | Attempt `failed` with the reason. |
| Policy refusal | Attempt `denied` with the policy reason. |
| Input over the cap, stored input or component altered after it was recorded, guest failure, trap, fuel, memory, output limit, timeout | Attempt `failed` with a code such as `input_too_large`, `input_changed`, `artifact_verification_failed`, `fuel_exhausted`, or `invocation_timeout`. No outputs are recorded. |
| Process stops mid-call | The next writer marks `queued` and `running` attempts `interrupted`. Output bytes already published but not committed are unreferenced files. |

## Limits of this slice

- One input per call. Configuration entries are not passed; the CSV guest takes none.
- Local directories only. Remote transport, freshness, rollback protection, removal, revocation and key rotation remain deferred.
- An approved release cannot yet be revoked from the CLI, although the policy already refuses any status other than `approved`.
- Concurrent component calls do not overlap a running FEC call's database work. The FEC path still holds the SQLite mutex for its whole import.
- Artifact garbage collection is not implemented.
- Host capabilities beyond read, write, progress, log and clock are not supported.
- Fuel, memory and timeout failures have not been triggered with a real guest. Their mapping was ported unchanged from Vworker ([plan 0002](../../plans/completed/0002-reuse-vact-and-sact.md#not-verified--pending)).

## Removal

For source-only removal, retire the CLI source commands and index publishing, retaining recorded provenance, key ownership and approval checks. For removal of hosting itself, delete `crates/cpm/src/sources.rs`, `crates/cruntime/src/vact/`, `crates/cpm/src/components.rs`, `crates/grundyctl`, `crates/capability-sdk`, the `release` module and `host` feature of `crates/capability`, the component tables in `crates/cpm/src/schema.sql`, `policies/local-components.star` and its `crules` entry points, the component branch in `cmcp`, and the `register`, `releases`, and `artifact` commands. The FEC slice does not use any of them.
