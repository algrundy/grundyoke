# 0011 — Grundyoke owns its copy of the Vact release and Sact service wire formats

- Status: **Superseded by [0012](0012-capability-contract-in-grundyoke.md)** (2026-12-22). The human lead approved dropping Valle, then directed that Grundyoke own the only copy: the contract moved into `crates/capability` and `vactl` moved in as `grundyctl`. This record documents the intermediate step (commit `3c38448`).
- Date: 2026-12-22
- Decided by: pending
- Partly supersedes [0003](0003-vact-component-hosting.md): the Valle `core` half of decision 1 and the Valle half of decision 2.

## Context

Decision 0003 made `cruntime` depend on Valle's `core` crate for the signed release format (`ComponentRelease`, descriptor, object and digest types, `descriptor_signature_payload`), invocation limits, and component output and failure types. The native Sact adapter (`cruntime/src/service.rs`) later took Sact's protocol types from the same crate.

Valle is the predecessor system. The human lead's direction is that Grundyoke should not need or use it. The dependency also had operational costs: every build needed a pinned Valle revision over GitLab SSH, or a local checkout of it. Smackstation has neither GitLab credentials nor a reason to hold Valle. The crate also brought in `jsonschema`, `uuid`, and their dependencies, which Grundyoke never used.

The formats themselves are not Grundyoke's to change. `vactl publish` (Vact) produces releases, and every Sact service speaks protocol version 1. Both still build against Valle `core`, so Grundyoke must read and write exactly what they do.

## Decision

1. **Grundyoke owns copies of the types it uses.** `cruntime/src/vact/wire.rs` holds the release format. The Sact protocol types live privately in `cruntime/src/service.rs`, which is their only user. `cpm` keeps using them through `cruntime::vact`, as before.
2. **Only what Grundyoke reads or writes is modelled.** The descriptor's builder catalog is reduced to `display_name` and `description`, and the rest is ignored when parsing. The invocation has no tenant scope or catalog transform, because Grundyoke always sends public scope and no transform. Release and descriptor types implement only `Deserialize`, so nothing can write out a lossy copy. CPM already stores the release JSON exactly as received.
3. **Descriptor equality compares whole JSON documents.** Before this change, `verify_release` compared the embedded descriptor with the signed descriptor object as parsed Valle types. With a reduced type, that would ignore unparsed fields. Grundyoke now compares the two documents as `serde_json::Value`s, so any difference is refused, including in fields it does not parse. This is stricter than before in one case: two copies that differ only in a way Valle normalized, such as hex case, are refused. `vactl` writes both copies from one value, so its releases are unaffected.
4. **Compatibility is pinned by tests with reference bytes from Valle `core`.** `wire.rs` pins the exact signature payload bytes. `service.rs` pins the exact invocation JSON and parses a Valle-serialized result and failure. All three reference strings were produced by Valle `core` at `c2d905e` for the same values.

## Alternatives considered

- **Move the contracts into Vact and Sact, and depend on those crates.** This would give the cleanest ownership, because the producers would own their formats. It would mean changing three repositories and bumping pinned revisions, and Grundyoke would still need two Git dependencies, Vact and Sact. Not chosen now. If Vact or Sact later publish their own contract crates, Grundyoke can switch to them and delete its copies.
- **Remove Vact release hosting and Sact services from Grundyoke.** The FEC and Wallace path does not use them. Rejected because it loses working, tested capabilities only to shed a dependency.
- **Copy Valle `core`'s modules verbatim.** Rejected. Most of it (catalog ports, configuration schemas, tenancy, transforms) is Valle's builder and control plane, which Grundyoke does not have.

## Consequences

- Building Grundyoke needs one pinned Git dependency, Vact's `vact-host-bindings`, plus its local-checkout redirect when offline. Valle is not fetched, built, or linked.
- Grundyoke now maintains a second copy of two formats it does not own. If `vactl` changes the descriptor schema version or `ObjectRef`'s fields, or Sact moves past protocol version 1, Grundyoke must follow. The golden tests catch drift in Grundyoke's own copy, not in the producers. A changed producer shows up as a refused registration (`unsupported schema version`, signature failure) or a failed service call, not as silent acceptance.
- The ported types come from Valle `core` (PolyForm-Noncommercial-1.0.0, same owner), as did the Vworker-derived host code under 0003. Provenance is noted in each file.
- Verified on 2026-12-22 (Smackstation, Fedora 45). A real release was produced by `vactl::publish` at Vact `f32f4bd` (against Valle `c2d905e`) into a local `object_store` directory, as in 0003.
  - The Valle-free binary registers and calls it, with results identical to the Valle-based binary at `4a5ab71`: the same descriptor digest, output digest, record count, and fuel.
  - The Valle-free binary opens a state directory written by the old binary, and reads its stored release JSON.
  - Wallace discovers and calls the component.
  - Five tampered releases are refused: an unparsed catalog field, a parsed field, the signature, schema version 2, and an added database capability.
- **Not verified end to end:** a live Sact service call. That needs MinIO and a running service (see [native-services](../../runbooks/components/native-services.md)). The protocol's wire shapes are covered only by the golden tests.
