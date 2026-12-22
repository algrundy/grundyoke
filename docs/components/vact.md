# Vact component releases

Grundyoke can run signed releases of [Vact](https://gitlab.com/algrundy/vact) components (`valle:vact@1.0.0` WIT) inside the `grundyoke` process. An operator registers a release; CPM approves it and exposes it as an MCP tool. Wallace and humans call that tool with an artifact digest, and each call commits a receipt naming the exact release, the input digest, and the output digest. The first registered release is Vact's `virgil.csv-to-json`.

The decision record is [0003](../decisions/0003-vact-component-hosting.md). Verification is recorded in [work item 0002](../../work/active/0002-reuse-vact-and-sact.md).

## Building

Grundyoke depends on Vact's `vact-host-bindings`, pinned by revision to its GitLab repository over SSH. With GitLab access, `cargo build --locked -p grundyoke` fetches it. Grundyoke does not depend on Valle. The signed release format is Grundyoke's own copy, in `crates/cruntime/src/vact/wire.rs` ([decision 0011](../decisions/0011-own-vact-release-format.md)).

To build from a local checkout instead, for example offline, point Git at it for the duration of the command. Nothing is written to Git or Cargo configuration:

```sh
export CARGO_NET_GIT_FETCH_WITH_CLI=true GIT_CONFIG_COUNT=1 \
  GIT_CONFIG_KEY_0=url.$HOME/flatfoot-intelligence/vact.insteadOf \
  GIT_CONFIG_VALUE_0=ssh://git@gitlab.com/algrundy/vact.git
cargo build --locked -p grundyoke
```

The checkout must contain the pinned revision (`Cargo.toml` names it). Adjust the path to wherever the repository is checked out.

### Release format compatibility

`vactl` writes releases with Vact's own copy of the format, so Grundyoke's copy must match it. Two places are byte-sensitive. Both are pinned by tests with reference bytes produced by `vactl`'s format code:

- The signed payload: compact JSON of `payload_kind`, `schema_version`, the descriptor `ObjectRef` (fields in declaration order), and `signing_key_id`. Test: `wire::tests::signature_payload_bytes_match_vactl`.
- The descriptor schema version Grundyoke accepts: `COMPONENT_DESCRIPTOR_SCHEMA_VERSION` (3).

Grundyoke parses only the descriptor fields it uses. Registration still refuses a release whose embedded descriptor differs in any way from the signed descriptor object, because the two are compared as whole JSON documents.

## Operator workflow

A release is the JSON that `vactl publish` prints, plus the three objects it uploads (descriptor, WIT, component) laid out by object key. Grundyoke reads them from a local directory with the same layout as the bucket. The keyring lists the Ed25519 public keys the operator trusts, in Vworker's format: `{"development": "<base64 32-byte public key>"}`.

```sh
grundyoke register --release release.json --objects OBJECT_DIR --keyring keyring.json
grundyoke releases
grundyoke artifact add companies.csv      # prints blake3:<digest>
grundyoke call virgil_csv-to-json '{"input":"blake3:<digest>"}'
grundyoke artifact get blake3:<output digest>
grundyoke inspect RUN_ID
```

`register`, `artifact add`, `call`, `wallace`, and `mcp` take the state directory's writer lock. `releases`, `artifact get`, and `inspect` are read-only and work while a writer runs. Registering a new version needs no rebuild. The tool runs the most recently approved version unless the caller passes `"version"`.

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
  "release": {"component_id": "virgil.csv-to-json", "version": "0.1.0", "abi": "valle:vact@1.0.0",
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
| Store the verified bytes by digest, then record the approved release | CPM | `components.rs` `register_release` |
| List one tool per approved component | CPM, `cmcp` | `component_tools`, `list_tools` |
| Admit: pin release and input, evaluate policy, insert a `queued` attempt | CPM, `crules` | `admit` (one short transaction) |
| Wait for one of `--execution-slots` (default 4) | `cruntime` | `VactHost::acquire` |
| Mark `running`; refuse inputs over `--max-input-kib` before opening them; verify the input digest | CPM, `cruntime` | `invoke`, `VactHost::run` |
| Load the compiled component from the byte-bounded LRU (`--compiled-cache-mib`), or verify the stored component and WIT and compile once | `cruntime` | `VactHost::compiled` |
| New `Store` and guest instance: `start`, `process`, `shutdown` | `cruntime` | `VactHost::run` |
| Publish outputs by digest, then commit outputs, receipt, and status | CPM | `complete` (one short transaction) |

There is one Wasmtime engine per process. Compiled code is cached; guest state never is. The SQLite mutex is held only for admission, the `running` update, and completion. Async callers queue for it on a semaphore, so a burst waits as futures rather than as blocked threads.

Default limits are 64 MiB of memory, 20 billion units of fuel, a 30-second timeout, and 8 MiB of output. A release's `default_limits` can only tighten them. The input cap defaults to 1 MiB. Vact guests read whole inputs, and the CSV guest itself stops at 1 MiB.

State on disk: `artifacts/<algorithm>/<hex>` (read-only files) and the `artifacts`, `component_releases`, `component_calls`, and `component_outputs` tables in `grundyoke.sqlite3`. The engine, compiled cache, and slot counters are process-lifetime only. `grundyoke mcp` prints the counters to stderr on exit.

## Failure modes

| Failure | Result |
|---|---|
| Untrusted key, bad signature, embedded descriptor differing from the signed object, wrong ABI or WIT, digest or size mismatch, unsupported host capability, component that does not compile or link | `register` fails. Nothing is recorded. |
| Same component and version registered with a different descriptor | `register` fails. Identical re-registration returns the existing release. |
| Unknown tool or version | Tool error. No attempt is recorded. |
| Malformed arguments, unknown input digest, unaccepted contract | Attempt `failed` with the reason. |
| Policy refusal | Attempt `denied` with the policy reason. |
| Input over the cap, stored input or component altered after it was recorded, guest failure, trap, fuel, memory, output limit, timeout | Attempt `failed` with a code such as `input_too_large`, `input_changed`, `artifact_verification_failed`, `fuel_exhausted`, or `invocation_timeout`. No outputs are recorded. |
| Process stops mid-call | The next writer marks `queued` and `running` attempts `interrupted`. Output bytes already published but not committed are unreferenced files. |

## Limits of this slice

- One input per call. Configuration entries are not passed; the CSV guest takes none.
- Releases are read from a local directory. MinIO retrieval should reuse Vact's publication path when it is added.
- An approved release cannot yet be revoked from the CLI, although the policy already refuses any status other than `approved`.
- Concurrent component calls do not overlap a running FEC call's database work. The FEC path still holds the SQLite mutex for its whole import.
- Artifact garbage collection is not implemented.

## Removal

Delete `crates/cruntime/src/vact/`, `crates/cpm/src/components.rs`, the component tables in `crates/cpm/src/schema.sql`, `policies/local-components.star` and its `crules` entry points, the component branch in `cmcp`, the `register`, `releases`, and `artifact` commands, and the `vact-host-bindings` git dependency. The FEC slice does not use any of them.
