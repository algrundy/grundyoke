# 0022 — Capability sources: component-only, staged approval, and source-bound component IDs

- Status: **Proposed.**
  - Written by a development agent (Claude) under [plan 0020](../plans/active/0020-claude-handoff.md), task 7.
  - The human lead answered 0013's first two open questions on 2026-12-23:
    - **Approval.** Sync stages new releases, and the operator approves them.
    - **Collisions.** A component ID is bound to the first source, or manual registration, that registered it.
  - The rest of this record is the agent's design and awaits review. No code has been written for it.
- Date: 2026-12-23
- Decided by: pending (the two answers above are the lead's)
- Subsystems: `capability` (release format), `grundyctl` (publish), `cruntime::vact` (verification), `cpm::components` (registration), CLI
- Invariants: 09, 12, 13, 15, 16, 17, 20, 21, 22, 24
- Builds on / supersedes:
  - Amends [0013](0013-capability-registry.md): it replaces 0013's section 4 and phase 4, answers its open questions 1 and 2, and narrows phase 1.
  - Follows [0016](0016-retire-external-sact-services.md) (component-only) and [0012](0012-capability-contract-in-grundyoke.md) (one contract).

## Context

[0013](0013-capability-registry.md) proposed capability sources: named locations of signed releases with a trust root, synced through the existing registration. It was written before [0016](0016-retire-external-sact-services.md) retired the external service path, and it left four questions open. Reviewing it against the code and the later records shows:

1. **The service phase contradicts 0016.** Section 4 and phase 4 have sources publish signed service descriptors, with local deployment bindings. 0016 makes signed components the only capability mechanism, and any future service needs its own record. 0013's question 4 (Sact's path) is answered by 0016.
2. **"Signed index" is not yet a format.** 0013's summary calls the index signed, but section 2 describes only an `index.json` listing. The release format signs only component descriptors: `Keyring::verify` refuses any other `payload_kind`. A signed index needs one addition to `capability`'s format, which is a contract change (CONTRIBUTING).
3. **Registration is not recorded as work.** `Coordinator::register_release` writes `component_releases` with `approved_by = 'operator'` but no run or attempt. A sync that registers many releases at once has to be inspectable (invariant 09) and must show partial failure (16).
4. **Trusting a source's keys enables takeover.** `component_releases` is unique on `(component_id, version)`, and only a tool-name clash between *different* component IDs is refused. A source trusted with key B could publish `virgil.csv-to-json` 0.3.0. The tool would then run it by default, although every earlier version came from elsewhere. The lead chose to bind each component ID to its first source.
5. **Staging fits the existing policy.** `policies/local-components.star` already refuses any release status other than `approved`, and `tools/list` offers only approved releases. A `staged` status keeps a release recorded but not callable, with no policy change.
6. **A shared line with 0016's removal.** `register_release` calls `services::check_service_tool_available`, which 0016's removal deletes. That removal has landed under [plan 0019](../plans/active/0019-gemini-handoff.md#task-5-evidence), so the call is gone.

## Decision

### 1. Sources carry signed components only

A capability source publishes signed component releases and nothing else. 0013's section 4 (service descriptors and deployment bindings) and its phase 4 are withdrawn, following 0016. Endpoints, tokens and secrets never come from a source.

### 2. A source is a local directory with a signed index

`grundyctl publish --out DIR` keeps writing content-addressed objects as today. In addition, it:

- writes the release document to `DIR/releases/<component_id>/<version>.json`. The file is immutable: identical bytes are a no-op, and different bytes are refused, like objects.
- rewrites the **index object**, `DIR/indexes/<blake3 hex>.json`:
  ```json
  {"schema_version": 1,
   "releases": [{"component_id": "virgil.csv-to-json", "version": "0.2.0",
                 "release": "releases/virgil.csv-to-json/0.2.0.json",
                 "digest": "blake3:<hex of the release document's bytes>"}]}
  ```
  Entries are sorted by component ID and version, and unknown fields are refused.
- signs it, writing `DIR/index.json`. This is a `SignedObjectRef` exactly like a release's `descriptor_ref`, built by the same signature-payload construction, with a new `payload_kind`, `capability_source_index`. Nothing else in the format changes. `signature_payload_bytes_are_stable` stays as it is, and a second golden test pins the index payload.

`grundyctl index --out DIR --signing-key-id K --signing-key-file F` rebuilds and re-signs the index from the release documents in the directory. A publisher can use it after removing a release from the listing.

The index authorizes the **set** a publisher offers. Each release is still verified on its own signature. Sync reads only listed releases, and a stray or partial file in the directory is ignored.

### 3. Operator commands and state

```sh
grundyoke source add vact --dir /abs/path/releases --keyring vact-keyring.json [--adopt COMPONENT_ID]...
grundyoke source sync vact          # verify; stage new releases
grundyoke source approve vact --release virgil.csv-to-json@0.3.0   # or --all-staged
grundyoke source list               # read-only: sources, last sync, staged and approved per source
```

- **`capability_sources`** is a new CPM table. A row holds the name (unique), `kind` (`directory`), the absolute location, the keyring JSON and its SHA-256, and when and by whom the source was added. A source's keyring is a snapshot taken at `source add`. Changing keys means adding a new source, or later a rotation record (deferred).
- **`component_releases` gains `source`** (nullable; `NULL` is a manual `register`) **and `registered_by_attempt`** (nullable for older rows). The existing `status` column gains the value `staged`. `approved_by` and `approved_at` are set when a release is approved.
- **Every command except `list` is a recorded human run.** Each `sync` and `approve` is a run with one attempt per release considered, so `inspect` shows what was staged, skipped, refused or approved, and why. Only operators have these commands. No MCP tool exists, so Wallace cannot add, sync or approve a source (invariant 13).

### 4. Sync: verify, then stage

1. Read `index.json`, verify its signature against the source's keyring, and read and check the index object's digest. If any of this fails, the sync run fails visibly and nothing is staged.
2. Refuse the index if two entries share a `(component_id, version)`, or if two component IDs map to one tool name.
3. For each entry, in its own attempt:
   - read the release document and check its digest against the entry;
   - run the existing `cruntime::vact::verify_release` with the source's keyring, and `VactHost::check_component`;
   - apply the ownership rule (section 5).
   - Result:
     - a release that passes is recorded `staged` with its `source`;
     - an identical, already-recorded release is **skipped**, whatever its status;
     - the same version with a different descriptor is refused, as today.
4. A failed entry is reported, and the remaining entries continue. The run is `completed` only if every entry was staged or skipped. Otherwise it is `failed`, and its result names the failed attempts. The releases staged before a failure stay staged.

Running sync again is idempotent: an unchanged source stages nothing new.

### 5. A component ID belongs to its first registration

- A component ID's **owner** is the `source` of its earliest recorded release, or `manual` when that release came from `grundyoke register`.
- Sync refuses a release whose component ID is owned by another source or by `manual`. `register` refuses one owned by a source.
- Tool names are unchanged (`component_tool_name`), so existing receipts and Wallace's tool list stay as they are.
- **Adoption.** `source add --adopt ID` transfers an existing manual component ID to the new source, as an explicit and recorded operator act. It is allowed only when every recorded release of that ID was signed by a key in the source's keyring. Without it, a state that registered `virgil.csv-to-json` by hand could never take updates from the Vact source.

### 6. Approval

- `source approve` changes `staged` to `approved` and records the approving run in `approved_by` (`operator:run <id>`).
- An approved release appears in `tools/list` and can be called through MCP, exactly like a manually registered one.
- Approving a release that is not staged is refused with its current status.
- A staged release can be inspected (`grundyoke releases` shows its status and source) but not called. Calling it by version records a denied attempt through the existing policy.

## Alternatives

- **Auto-approve on sync** (0013 as written). The lead chose staging. Automatic approval would hand the decision about what Wallace can run to whoever holds the source's key (invariant 13).
- **A per-source auto-approve flag.** Two paths to build and test for no demonstrated need (20).
- **Namespaced tools (`vact.csv_to_json`).** It avoids collisions, but it changes MCP tool names and their contract, and manual registrations would need a namespace too. The lead chose binding.
- **Binding IDs to signing keys.** It would let a component move between sources under one key, but key rotation would then need its own rule. Source binding with explicit adoption covers the move.
- **An unsigned index.** Per-release signatures already stop substitution. Signing the listing also stops someone with write access to the directory from adding a release the publisher withdrew from the listing. The cost is one payload kind.
- **Recording sync without runs.** Simpler, but a partial sync would be invisible (09, 16).
- **Kept rejected** (see the index's **Rejected and removed**): building from Git at registration, a central registry service, and the external service path.

## Consequences

**First slice** (implemented only after this record is reviewed):

- the index format in `capability`;
- `grundyctl` writing release documents and the signed index;
- the `capability_sources` table and the two new `component_releases` columns;
- `source add`, `sync`, `approve` and `list`;
- the ownership rule in `register` and `sync`.

It reuses `verify_release`, `check_component`, `put_bytes`, `component_tool_name` and the policy unchanged. Tests:

- idempotent re-sync;
- a wrong key for the index and for a release;
- a tampered index object, release document, descriptor and component;
- duplicate entries and duplicate tool names;
- a partial failure with later entries continuing;
- provenance (`source`, sync attempt and index digest in the release summary);
- an existing manual registration with and without `--adopt`;
- a staged release refused when called;
- one approved component called through MCP by `tests/vact-csv-to-json/mcp_client.py`, and by Wallace.

**Order with 0016.** Registration changes had to wait for the service removal, because both touch `register_release`. That removal has landed ([plan 0019](../plans/active/0019-gemini-handoff.md#task-5-evidence)), so only this record's review remains.

**Deferred** (each needs review before it is built):

- revocation and `source remove` (0013 phase 2);
- key rotation for a source;
- remote sources over HTTPS, S3 or a package registry (0013 phase 3 and question 3);
- index freshness and rollback protection (a sequence number or expiry in the index) for remote sources.

**Withdrawn:** 0013 section 4 and phase 4 (service descriptors). **Unchanged:** `grundyoke register` for one-off releases. Its releases are owned by `manual`.

**Checks.** Invariant 13 is covered by the staged-release refusal and the policy test `component_policy_requires_an_approved_release_and_known_actor`. Invariant 15 is covered by the provenance test, and 16 by the partial-failure test. 22 is covered by `check-crate-edges.py`, since no new dependency edge is added: `cpm` already uses `cruntime`, and `grundyctl` already uses `capability`. 17 and 21 require the MCP demonstration above.
