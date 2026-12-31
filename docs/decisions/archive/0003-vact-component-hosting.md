# 0003 — Hosting signed Vact releases in Grundyoke

- Status: Proposed
- Date: 2026-12-07
- Decided by: pending
- Partly superseded by [0011](0011-own-vact-release-format.md) and then [0012](0012-capability-contract-in-grundyoke.md) (2026-12-22). Grundyoke depends on neither Valle `core` nor `vact-host-bindings`. It owns the WIT, host bindings, guest SDK, release format, and publishing tool (`crates/capability`, `capability-sdk`, `grundyctl`), and the ABI is `grundy:capability@1.0.0`. The hosting design (decisions 3–8) stands.

## Context

Work item 0002 asks Grundyoke to run existing Vact component releases, not a new component format. Vact owns the canonical `valle:vact@1.0.0` WIT, the generated Wasmtime host bindings, and `vactl`, which signs BLAKE3-addressed releases. Valle core owns the release wire format. Vworker owns the reference host: signature and digest checks, a compiled-component cache, and a Wasmtime adapter. Vworker also brings NATS, Postgres, ClickHouse, and S3 clients, and it keeps initialized guests resident between jobs.

Grundyoke needs one process, durable CPM state in SQLite, fresh guest state for every call, bounded concurrency, and portable build inputs.

## Decision

1. **Depend on the contract crates, port the narrow host.** `cruntime` depends on `vact-host-bindings` (WIT and bindings) and Valle `core` (release, descriptor, digest, limit, and output types, and `descriptor_signature_payload`). The keyring check, digest check, `HostState` host functions, and compiled-cache LRU are ported from Vworker, with provenance noted in each file. Grundyoke does not depend on `vworker`, and it does not implement `VactRuntime`. That trait's path-based inputs and resident shutdown do not fit capped, verified, in-memory inputs and per-call instances.
2. **Pinned git dependencies.** Both crates are git dependencies at fixed revisions of their canonical SSH URLs. `Cargo.lock` records those URLs. Local or offline builds redirect them with per-command `GIT_CONFIG_*` `insteadOf` variables ([runbook](../../runbooks/components/capabilities.md#the-contract)), so no committed path names a particular machine.
3. **Fresh state, shared compiled code.** There is one `wasmtime::Engine` and one linker per process. Compiled components (`ComponentPre`) live in an LRU bounded by the summed artifact bytes. Each call gets a new `Store` and guest: `start`, `process`, and `shutdown`. Parallel compilation is off. Compiles are single-flight and happen once per artifact. In exchange, the process has no CPU-sized compile thread pool.
4. **Bounded execution before loading.** `cruntime` owns a semaphore of `--execution-slots`, and `VactHost::run` requires the slot as an argument. The input cap is checked against the pinned size before the file is opened. Digests are re-verified on every read: input bytes on each call, component and WIT bytes on each compile.
5. **CPM transaction boundaries.** Admission (pin release and input, policy, `queued` attempt), the `running` update, and completion (outputs, receipt, status) are separate short transactions. Execution and output publication happen outside the SQLite mutex. Async callers wait for the mutex on a one-permit semaphore before entering the blocking pool. Output bytes are published before the transaction that references them.
6. **Registration is operator approval.** `grundyoke register` verifies the release against an operator-supplied keyring and stores the verified objects by digest. It records the release as `approved` with the public key that verified it and the exact release JSON. A component and version can never change bytes. Discovery reads approved releases from SQLite on each `tools/list`.
7. **Policy and contract.** `policies/local-components.star` is a separate policy from the FEC policy, so the FEC policy's digest and earlier records are unchanged. Sact describes component tools generically (`ComponentArgs`, `derive_artifact`). Calls carry artifact digests, never data.
8. **Workflow test home.** `tests/vact-csv-to-json/mcp_client.py` drives a real `grundyoke mcp` process over stdio, like any other MCP client. It is a standard-library Python script, not a Cargo target, because the operational interface it exercises is the binary.

## Alternatives considered

- **Depend on `vworker`.** Rejected. It would pull in queueing, database, and object-store clients that this slice must not run, and its resident instances contradict per-call state.
- **Copy the WIT and generate bindings in Grundyoke.** Rejected. It would create a second copy of a contract that Vact owns. Vworker's own check compares the published WIT against the bindings crate.
- **Relative path dependencies to sibling checkouts.** Rejected. They would encode one directory layout. Git submodules would pin revisions but add a second repository mechanism. That needs a decision of its own.
- **Run `vactl publish` against MinIO for the proof.** Not used. The work item asks for local artifacts. The test release was produced by calling `vactl::publish` with a local `object_store` filesystem. The packaging, validation, and signing code are unchanged. Only the store differs.
- **Keep parallel compilation.** It measured about 200 ms instead of 760 ms for the CSV component's first compile, but it added roughly 32 threads for the life of the process. Reversible in one line in `VactHost::new`.

## Consequences

- Grundyoke links PolyForm-Noncommercial-licensed crates (`vact-host-bindings`, Valle `core`), plus their transitive dependencies, which include `jsonschema` and `ed25519-dalek`.
- Building requires access to the pinned revisions, either from GitLab or from local checkouts through the redirect.
- The FEC path is unchanged and still holds the SQLite mutex for a whole import. Component admissions wait behind a running FEC import.
- Follow-up: revocation, MinIO retrieval through Vact's publication path, and multiple-input calls. The next slice is one native Sact service using its existing HTTP contract and Valle's VPM wake, wait, and park logic.
