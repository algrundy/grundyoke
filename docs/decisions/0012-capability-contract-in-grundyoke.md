# 0012 — Grundyoke owns the capability contract; capability repositories hold capabilities only

- Status: **Proposed**. The direction was set by the human lead on 2026-12-22:
  - Move the contracts into Grundyoke.
  - Move `vactl` in as `grundyctl`.
  - Keep no second copy.
  - Capability repositories become capability-only.
  - Capability repositories git-depend on a Grundyoke SDK crate.
  - Rename the ABI now.

  The details below were chosen by the development agent and await review.
- Date: 2026-12-22
- Decided by: pending
- Supersedes [0011](0011-own-vact-release-format.md), which kept a Grundyoke copy alongside Valle core's. Supersedes the `vact-host-bindings` part of [0003](0003-vact-component-hosting.md) decisions 1–2.

## Context

After 0011, Grundyoke owned a copy of the release format and the Sact protocol types, but two other copies remained in use. `vactl` (Vact) produced releases with Valle core's types, and Grundyoke had to track them with golden tests. The WIT and its host bindings lived in Vact, so Grundyoke still had one git dependency.

The human lead wants one copy, owned by Grundyoke. Capability repositories (Vact, later Sact) should be thin: they hold capabilities, not contracts or tooling. The longer-term goal is a registry where users connect independent capability repositories ([0013](0013-capability-registry.md)). That goal needs one stable contract that those repositories build against.

## Decision

1. **Three new crates in this repository.**
   - `capability`: the contract. It holds the WIT (`wit/capability-v1.wit`), the release format (`release`), the Sact native service protocol (`service`), and, behind feature `host`, the Wasmtime host bindings. Its dependencies are only `serde`, `serde_json`, `anyhow`, `blake3`, and optional `wasmtime`. It has no internal dependency.
   - `capability-sdk`: the guest SDK, moved from Vact's `vact-sdk` unchanged except for names. It generates bindings from `capability`'s WIT file.
   - `grundyctl`: package, validate, sign, and publish, ported from `vactl`.
2. **The ABI is renamed to `grundy:capability@1.0.0`.** The WIT's content is unchanged apart from the package line.
3. **The release format is Grundyoke's.** Its payload kind is `capability_descriptor` and its schema version is 1, so a Valle-era release is refused by name.
   - Every document type refuses unknown fields.
   - The catalog is `display_name` and `description`. Valle's builder metadata (ports, configuration schema, pool, role) is dropped.
   - `HostCapability` lists only the five capabilities with WIT functions. Valle's ClickHouse, Postgres, HTTP, and intermediate-object capabilities had none.
   - The signature payload's construction is unchanged.
4. **`grundyctl` writes a local release directory.** It uses the same object-key layout `vactl` wrote to MinIO, which `grundyoke register --objects` reads. There is no MinIO client and no VGate handoff, since VGate is Valle's control plane. `keygen` creates a signing key (secret file mode 0600, never overwritten) and prints the keyring entry. Remote publication belongs to the registry ([0013](0013-capability-registry.md)).
5. **Grundyoke has no git dependencies.** `cruntime` uses `capability` with `host`.
6. **Releases for the retired ABI stay recorded but are not offered.** `tools/list` shows only releases whose `abi` is `capability::ABI`. A call that names a retired-ABI version records a failed attempt that says how to republish. A republished component needs a new version, because a registered version can never change bytes.
7. **Vact becomes a capability repository** (Vact branch `grundyoke-capability`, commit `30ae111`).
   - Removed: `vactl`, `vact-host-bindings`, `vact-sdk`, `wit/component-v1.wit`, the stale `release.json`, the MinIO and VGate scripts, and the Valle deploy guide.
   - Functions depend on `capability-sdk`, and `vact-rf`'s component tests use `capability`'s host bindings. Both are pinned by revision.
   - Catalog files keep only the two fields.
   - Vact no longer depends on Valle in any form.
8. *(Superseded by [0016](0016-retire-external-sact-services.md), accepted 2026-12-23: the service protocol is removed rather than migrated.)* **Sact is unchanged for now.** Its services still build against Valle core, so `capability::service` keeps Valle core's protocol-version-1 shapes, pinned by the golden tests from 0011. Migrating Sact to depend on `capability` is follow-up work.

## Alternatives considered

- **Put the contract in the existing `sact` crate.** That crate holds Grundyoke's internal tool semantics (`ComponentArgs`, `CapabilityContract`), and its rules forbid runtime dependencies. The external ABI needs Wasmtime (`host`) and is what outside repositories compile against. Keeping it separate keeps their dependency surface to one small crate.
- **Contract as files only (WIT plus JSON Schema), with no code dependency.** Each capability repository would then hold a copy of the WIT and generate its own bindings. The human lead chose the SDK crate.
- **Keep the ABI name until a deliberate 2.0.** Existing components would keep loading. The human lead chose to rename now, while every function is being rebuilt anyway.
- **Port `vactl`'s MinIO publisher.** No current Grundyoke path reads from MinIO. The transport question belongs to the registry design.

## Consequences

- One copy of the contract. A change to the WIT or the format is made, tested, and versioned in this repository.
- Capability repositories need read access to this repository to build, either through GitLab or through a local-checkout redirect.
- Every existing release must be rebuilt and republished. In practice that means one: `virgil.csv-to-json`.
- **Verified on 2026-12-22 (Smackstation, Fedora 45):**
  - Both workspaces build and pass their tests: Grundyoke's with no git dependencies, Vact's against Grundyoke `21c1f42`.
  - All five Vact functions build, and `wasm-tools` shows them importing `grundy:capability/host@1.0.0` and exporting `.../guest@1.0.0`.
  - `grundyctl publish` writes `csv-to-json` 0.2.0, and `grundyoke register` and `call` give the same output digest, record count, and fuel (17,870) as the Valle-era 0.1.0. Wallace discovers and calls it.
  - Refused as expected:
    - a Valle-era release, by payload kind;
    - a tampered descriptor;
    - a core module;
    - an unknown capability;
    - an overwrite of an existing object with different bytes.
  - A state directory holding the old 0.1.0 still lists it under `releases` but no longer offers it as a tool. Calling it records the retired-ABI reason, and 0.2.0 registers and runs beside it.
- **Not verified:**
  - Vact's RF component execution test, which needs Sact's `vrf` fixtures.
  - A live Sact service call.
  - A macOS build.
