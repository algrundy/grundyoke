# 0021 — Local capability sources

Implement accepted [0022](../../decisions/0022-capability-sources-component-only.md) under 0012, 0013, 0016 and 0003. Scope includes publisher, signed index, named keyrings, registration and CPM operator commands. Keep Git builds, central services and namespaces out. No remote transport, revocation or rotation. Work on capability-sources from isolation.

## Checks

Use the [invariant map](../../invariant-checks.md). Exercise 09, 12, 13, 15 and 16 with migration, owner, provenance, policy, staging, partial failure and tamper checks. For 17 and 21 run the CLI, MCP CSV client and Wallace. For 20, 22 and 24 reuse the existing verifier and policy, check crate edges and links, and follow the accepted scope.

## Progress

Owner Codex. Started from `isolation` at 6c24c47 after the 0016 service removal. Finished 2026-12-23 local time on `capability-sources`. No merge, push or live deployment.

- `capability::release` defines strict index entries and the second signed payload kind. `grundyctl publish` and `index` publish immutable objects and replace the signed pointer atomically. The descriptor payload and WIT remain unchanged.
- `cruntime::vact` checks signatures, identities, size limits and digests. CPM rejects duplicate tool names before per-release work. `Coordinator::record_release` handles both sync and manual registration. It checks the component against the host, binds the ID to the earliest key, stores verified bytes and records approval or staging. Legacy callers retain key IDs as owner labels.
- `cpm::sources` takes the writer lock through the normal coordinator. The migration rebuilds the approval columns under a transaction and checks foreign keys before committing. Source commands record human runs. Sync and approval record independent attempts. See the [runbook](../../runbooks/components/capabilities.md#operator-workflow) for inputs, errors, and replaying the workflow.

## Verification

**Environment.** Mac and Smackstation used separate temporary states. The Wasm guest came from the local Vact csv-to-json source, built in a temporary copy on the Mac against this checkout’s SDK for wasm32-unknown-unknown and wrapped with wit-component 0.244. The publisher consumed the resulting component. No Vact repository changes. Smackstation used the scratch checkout and state in `/home/smackman/grundycraft/scratch/gy22.OpXHlS` with a disposable signing key. Artifacts, demo.sh, JSON receipts and test logs are in that workspace.

**Checks.** On the Mac, `cargo check --workspace --all-targets`, `cargo clippy --workspace --all-targets`, locked binary build and `cargo test --workspace` passed (98 tests including doctests). Smackstation passed the locked build and `cargo test --workspace --locked`. Both hosts passed `python3 scripts/check-thread-memory.py` and `python3 tests/vact-csv-to-json/sources.py CSV_COMPONENT_WASM`. The latter exercised both trust modes, trust changes, repeated sync, pinned and default denials, key ownership across sources and manual registration, keyring snapshots, wrong keys, tampering, immutable documents, approval lineage, discovery and real calls. In its separate test state, run 22 failed attempt 14 and continued to approve the next release. Unit tests pin both signature payloads, reject malformed and colliding listings and preserve historical component calls and outputs through migration. The unchanged component policy tests passed. On the Mac, `python3 scripts/check-crate-edges.py` covered 12 crates with zero violations and `python3 scripts/check-doc-links.py` checked 570 links with zero broken. See the [invariant checks](../../invariant-checks.md).

**Smackstation demonstration.** Registered source `vact` pointing at the scratch release directory. The operator used the named key “Scratch Vact publisher”. The index digest was `blake3:8b9cf89208e5389c259e8523823cf5d7548b2befeb96a9c5c4426d6d1cc8b6dc`.

| Run | Evidence |
|---|---|
| 1 | Added source without auto-approval. |
| 2 | Attempt 1 staged `virgil.csv-to-json@0.2.0` with no approval timestamp. |
| 3 | Attempt 2 denied the staged call, naming the source, time and approval command. |
| 4 | Attempt 3 approved the release. The summary says `operator:run 4`. |
| 5 | Linux `tests/vact-csv-to-json/mcp_client.py --calls 2 --sequential` discovered `virgil_csv-to-json`. Both calls returned receipts and all four checks passed. |
| 6 | Thread 1, real Ollama `qwen3:32b-8k`. Wallace called the component in attempt 6. Inspection confirmed version 0.2.0, two records and the same output as MCP. |

Input `blake3:03a290bffbce16c06e34628c48b6bba2f73356d5fd265d3dd9a3cfa51c4e8c2d` produced `blake3:41837be2d5c109a68eb03c25110ad165335f82d33779a749daf02ce953fbc058`. Wallace’s extra duration estimate was 644 ms, while the receipt timestamps differ by 645 ms. No views or saved query results were involved.

**Not verified.** The migration used a synthetic historical state. No live operator state, desktop or serve process was changed or tested. No concurrent publishers, remote transport, revocation, key rotation, daemon access, or index rollback protection were tested. The latter features are outside this slice.
