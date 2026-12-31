# 0037 — Capabilities and sources

- Status: **Accepted** by the lead on 2026-12-30. A consolidation: it restates rules already in force and adds none. The records it replaces are in the [archive](archive/README.md).
- Date: 2026-12-30
- Decided by: the human lead, 2026-12-30. A development agent wrote the text.
- Subsystems: `capability`, `capability-sdk`, `grundyctl`, `cruntime::vact`, `cpm::components`, CLI
- Invariants: 05, 09, 12, 13, 15, 16, 17, 20, 22
- Builds on / supersedes: replaces 0003, 0004, 0011, 0012, 0013, 0016 and 0022. What moves source-specific code out is [0030](0030-source-capabilities-leave-grundyoke.md), which stays its own record.

## Context
Seven records described one mechanism, several of them as later corrections of earlier ones.

## Decision

### One mechanism
- A capability is a signed WASM component built against `capability`, hosted in-process by `cruntime`. There is no external native-service path; old `service_bindings` and `service_calls` rows stay readable.
- The contract (WIT `grundy:capability@1.0.0`), the SDK and `grundyctl` live in this repository, and Grundyoke has no git dependencies.
- Release documents have payload kind `capability_descriptor`, schema version 1, and refuse unknown fields. A component version never changes bytes. Releases for a retired ABI stay recorded and are not offered.
- A future long-running service needs its own record. Its expected shape is a local daemon with a component as the routine that drives it.

### Hosting
- One Wasmtime engine and linker per process. Compiled components are cached in an LRU bounded by artifact bytes; each call gets a new store and guest.
- A call needs an execution slot. The input cap is checked before the file is opened, and digests are re-verified on every read.
- Admission, the `running` update and completion are separate short transactions. Execution and output publication happen outside the SQLite mutex.
- Calls carry artifact digests, never data. `policies/local-components.star` governs them.

### Approval and sources
- Registration is operator approval, by `grundyoke register` or from a source.
- A source is a local directory with a signed index. It publishes components only, never endpoints or secrets.
- A trusted source (`--auto-approve`) approves releases that verify; any other source stages them. Calling a staged release records a denied attempt that names the approve command.
- A component ID belongs to the public key of its first recorded release. Components and keys have human-readable names.
- `source add`, `sync`, `trust` and `approve` are recorded human runs. No MCP tool performs them.

## Alternatives
Rejected options are in the [index](README.md#rejected-and-removed). The original arguments are in the archived records.

## Consequences
Not built, each needing review first:
- revocation and `source remove`;
- key rotation for components and sources;
- a state-wide switch that forbids auto-approval;
- the daemon record and its host capability;
- remote sources, with index freshness and rollback protection;
- multiple-input calls.

Checks are unchanged: see [invariant checks](../invariant-checks.md).
