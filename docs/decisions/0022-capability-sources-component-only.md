# 0022 — Capability sources: component-only, trusted auto-approval, and key-bound component IDs

- Status: **Accepted** by the human lead on 2026-12-23, after two reviews. At acceptance the lead corrected Context item 1: a service phase does not contradict 0016 once components are understood to cover service use, so 0013's service descriptors are withdrawn as unnecessary rather than as contradictory.
  - Written by a development agent (Claude) under [plan 0020](../plans/active/0020-claude-handoff.md), task 7.
  - **First review (2026-12-23).** The lead answered 0013's first two open questions: sync stages releases for approval, and a component ID is bound to its first source.
  - **Second review (2026-12-23), which revises the first:**
    - **The contract change is approved:** the signed index and its new payload kind (section 2).
    - **Auto-approval for trusted sources.** Staging alone would lead to late, ambiguous errors. A release synced and never approved is noticed only when Wallace reaches for it, which can interrupt an experiment, a run or a thread and break its continuity. A source the operator marks trusted therefore approves what verifies. Others stage. The lead's view: auto-approval suits development, and staging suits production (section 6).
    - **No namespaced tools.**
    - **Record the act:** every add, sync, trust change and approval is a recorded run.
    - **Component IDs bind to signing keys,** not to the first source, because the operator needs to know who can publish each ID (section 5).
    - **Human-readable names are required** for components and signing keys (section 7).
    - **A component may be a capability or a routine** that drives a local service, following the lead's note on [0016](0016-retire-external-sact-services.md#acceptance). Sources still carry only signed components (section 1).
  - No code has been written for it yet. The first slice is next ([plan 0020](../plans/active/0020-claude-handoff.md)).
- Date: 2026-12-23
- Decided by: human lead. The design was drafted by the agent and revised to the lead's answers.
- Subsystems: `capability` (release format, keyring), `grundyctl` (publish), `cruntime::vact` (verification), `cpm::components` (registration), CLI
- Invariants: 09, 12, 13, 15, 16, 17, 20, 21, 22, 24
- Builds on / supersedes:
  - Amends [0013](0013-capability-registry.md): it replaces 0013's section 4 and phase 4, answers its open questions 1 and 2, and narrows phase 1.
  - Follows [0016](0016-retire-external-sact-services.md) (component-only) and [0012](0012-capability-contract-in-grundyoke.md) (one contract).

## Context

[0013](0013-capability-registry.md) proposed capability sources: named locations of signed releases with a trust root, synced through the existing registration. It was written before [0016](0016-retire-external-sact-services.md) retired the external service path, and it left four questions open. Reviewing it against the code and the later records shows:

1. **A separate service phase is unnecessary.** Section 4 and phase 4 have sources publish signed service descriptors, with local deployment bindings, as a second kind of thing a source carries. That does not conflict with 0016 in substance: 0016 keeps services possible, and its acceptance note makes a component the routine that uses a service. Under that reading a component already covers service use. A component can be the capability *to use* a service, so it is published, verified, approved and recorded like any other component, and the service itself is local operator configuration. A second signed object kind would duplicate that path. 0013's question 4 (Sact's path) is answered by 0016: the external Sact protocol is gone, and service use comes through components.
2. **"Signed index" is not yet a format.** 0013's summary calls the index signed, but section 2 describes only an `index.json` listing. The release format signs only component descriptors: `Keyring::verify` refuses any other `payload_kind`. A signed index needs one addition to `capability`'s format, which is a contract change (CONTRIBUTING). The lead approved it.
3. **Registration is not recorded as work.** `Coordinator::register_release` writes `component_releases` with `approved_by = 'operator'` but no run or attempt. A sync that registers many releases at once has to be inspectable (invariant 09) and must show partial failure (16).
4. **Trusting a source's keys enables takeover.** `component_releases` is unique on `(component_id, version)`, and only a tool-name clash between *different* component IDs is refused. A source trusted with key B could publish `virgil.csv-to-json` 0.3.0. The tool would then run it by default, although every earlier version was signed by key A.
5. **Approval has two failure modes.** Approving automatically hands the choice of what Wallace runs to whoever holds a source's key (13). Approving only by hand leaves releases waiting unnoticed, until a run fails for a reason the operator has forgotten. The policy can already express both: `policies/local-components.star` refuses any release status other than `approved`, and `tools/list` offers only approved releases.
6. **Names are not yet guaranteed readable.** The descriptor requires `catalog.display_name`, but `grundyctl` fills it with the component ID when no catalog file is given. A keyring maps a bare key ID (such as `dev`) to a public key, with nothing saying whose key it is. Once IDs bind to keys, the operator has to be able to read who holds each one.
7. **A shared line with 0016's removal.** `register_release` called `services::check_service_tool_available`, which 0016's removal deleted. That removal has landed under [plan 0019](../plans/active/0019-gemini-handoff.md#task-5-evidence), so the call is gone.

## Decision

### 1. Sources carry signed components only

A capability source publishes signed component releases and nothing else. That includes components that use services, so 0013's section 4 (service descriptors and deployment bindings) and its phase 4 are withdrawn as unnecessary: a component that uses a service covers what a descriptor would have. Endpoints, tokens and secrets never come from a source.

**A component is a capability or a routine.** A component may do its work itself, as `csv-to-json` does. Or it may be the capability to use a service: a routine that drives a local service, for example an extraction or OCR daemon on the same machine (0016's acceptance note). A routine travels through sources, verification and approval exactly like any other component. The service it drives does not. Reaching a daemon needs a new host capability in the component WIT, and the daemon's deployment is operator configuration. Both belong to the daemon's own record, not to this one.

### 2. A source is a local directory with a signed index

The lead approved this contract change on 2026-12-23.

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
- signs it, writing `DIR/index.json`. This is a `SignedObjectRef` exactly like a release's `descriptor_ref`, built by the same signature-payload construction, with a new `payload_kind`, `capability_source_index`. Nothing else in the signature format changes. `signature_payload_bytes_are_stable` stays as it is, and a second golden test pins the index payload.

`grundyctl index --out DIR --signing-key-id K --signing-key-file F` rebuilds and re-signs the index from the release documents in the directory. A publisher can use it after removing a release from the listing.

The index authorizes the **set** a publisher offers. Each release is still verified on its own signature. Sync reads only listed releases, and a stray or partial file in the directory is ignored.

A source's location is read only by `sync`. After a sync, the releases live in the state like any registered release, and Wallace sees tool names, never locations.

### 3. Operator commands and state

```sh
grundyoke source add vact --dir /abs/path/releases --keyring vact-keyring.json [--auto-approve]
grundyoke source sync vact           # verify; approve (trusted) or stage (otherwise)
grundyoke source trust vact --auto-approve on|off
grundyoke source approve vact --release virgil.csv-to-json@0.3.0   # or --all-staged
grundyoke source list                # read-only: sources, trust, last sync, staged and approved per source
```

- **`capability_sources`** is a new CPM table. A row holds:
  - the name (unique);
  - `kind` (`directory`) and the absolute location;
  - the keyring JSON and its SHA-256;
  - `auto_approve`, and the run that last set it;
  - when and by whom the source was added.

  A source's keyring is a snapshot taken at `source add`. Changing keys means adding a new source, or later a rotation record (deferred).
- **`component_releases` gains `source`** (nullable; `NULL` is a manual `register`) **and `registered_by_attempt`** (nullable for older rows). The existing `status` column gains the value `staged`. `approved_by` and `approved_at` are set when a release is approved.
- **Every command except `list` is a recorded human run.** Each `add`, `sync`, `trust` and `approve` is a run. Sync and approve have one attempt per release considered, so `inspect` shows what was approved, staged, skipped or refused, and why. Only operators have these commands. No MCP tool exists, so Wallace cannot add, sync, trust or approve a source (invariant 13).

### 4. Sync: verify, then approve or stage

1. Read `index.json`, verify its signature against the source's keyring, and read and check the index object's digest. If any of this fails, the sync run fails visibly and nothing is recorded as approved or staged.
2. Refuse the index if two entries share a `(component_id, version)`, or if two component IDs map to one tool name.
3. For each entry, in its own attempt:
   - read the release document and check its digest against the entry;
   - run the existing `cruntime::vact::verify_release` with the source's keyring, and `VactHost::check_component`;
   - apply the key binding (section 5) and the naming rules (section 7).
   - Result:
     - a release that passes is recorded with its `source`, as `approved` if the source auto-approves and `staged` otherwise;
     - an identical, already-recorded release is **skipped**, whatever its status;
     - the same version with a different descriptor is refused, as today.
4. A failed entry is reported, and the remaining entries continue. The run is `completed` only if every entry was approved, staged or skipped. Otherwise it is `failed`, and its result names the failed attempts. Releases recorded before a failure stay recorded.
5. The sync result lists **every release left staged**, so an untrusted sync never ends with releases silently waiting.

Running sync again is idempotent: an unchanged source records nothing new.

### 5. A component ID belongs to its first signing key

- A component ID's **owner** is the signing public key of its earliest recorded release, from a source or from `grundyoke register`. The binding is to the public key bytes. Key IDs are labels: two keyrings may both call different keys `dev`.
- Any later release of that ID, by sync or by `register`, must be signed by the owning key, whichever source or file it arrives from. Otherwise it is refused, and the refusal names the bound key by its human-readable name and its fingerprint.
- `source list` and `grundyoke releases` show each component ID's bound key, so the operator can see who is able to publish it.
- **Moving between sources needs no extra step.** A manually registered component can take updates from a source whose keyring holds the same key, and a publisher can move its directory without losing its IDs. 0022's earlier `--adopt` flag is withdrawn.
- The `source` column stays as provenance: it records where each release came from, not who may publish the ID.
- **Rotation is deferred.** Until a rotation record exists, a component cannot move to a new key. Its publisher keeps the old key or publishes under a new component ID.
- Tool names are unchanged (`component_tool_name`), with no namespaces, so existing receipts, Wallace's tool list and tool-transition tables keyed by tool name ([0010](0010-preference-crate.md)) stay valid across versions and sources.

### 6. Approval and trust

- **A trusted source** (`--auto-approve`) approves each release that passes verification, the key binding and the naming rules. `approved_by` records `source:<name> auto-approve (set by run <id>)`, so every automatic approval names the human run that granted it.
- **An untrusted source** (the default) stages releases. `source approve` changes `staged` to `approved` and records the approving run in `approved_by` (`operator:run <id>`). Approving a release that is not staged is refused with its current status.
- **Guidance, not enforcement:** use auto-approval for development sources the operator builds and signs. Leave production sources untrusted and approve each release. A state-wide switch that forbids auto-approval is deferred until a production deployment needs it (20).
- **A staged release fails early and clearly.** It is not in `tools/list`, so Wallace cannot choose it. Calling it by name or version records a denied attempt whose reason names the source, the time it was staged, and the `source approve` command. The refusal never looks like an unknown tool.
- An approved release appears in `tools/list` and can be called through MCP, exactly like a manually registered one.

### 7. Human-readable names

- **Components.** `catalog.display_name` stays required. It must differ from the component ID, and `grundyctl publish` refuses to build a release without a catalog file or `--display-name`. It no longer fills the name with the ID. Sync and `register` refuse a descriptor whose display name equals its ID. Releases already registered stay readable as they are (12).
- **Signing keys.** A keyring entry gains a required `name`, such as `Vact release key (Alex)`:
  ```json
  {"vact-2026": {"name": "Vact release key (Alex)", "public_key": "<base64>"}}
  ```
  `source add` requires this form. `grundyoke register` accepts it, and keeps accepting the old `{"id": "<base64>"}` form for existing keyrings: those releases' bound key is shown by its key ID and fingerprint. The name is part of the keyring snapshot, so a refusal or listing can say whose key owns a component.
- **Sources** already have names, which are unique.

## Alternatives

- **Auto-approve every sync** (0013 as written). It hands the choice of what Wallace runs to every source's key holder, including production sources (13). Rejected in favor of an explicit per-source trust that the operator grants and that is recorded.
- **Stage everything** (the first review's answer). It is safest, but a forgotten approval surfaces late, mid-run, as an ambiguous failure. Replaced by per-source trust, with staged releases refused clearly.
- **Namespaced tools (`vact.csv_to_json`).** Rejected by the lead: it changes MCP tool names and their contract, needs a namespace for manual registrations, and would split tool-transition data across sources.
- **Binding IDs to their first source** (the first review's answer). It stops takeover, but it says where a release came from, not who signed it, and moving a component between sources needed an adoption step. Replaced by key binding, with the source kept as provenance.
- **An unsigned index.** Per-release signatures already stop substitution. Signing the listing also stops someone with write access to the directory from adding a release the publisher withdrew from the listing. The cost is one payload kind.
- **Recording sync without runs.** Simpler, but a partial sync would be invisible (09, 16).
- **Kept rejected** (see the index's **Rejected and removed**): building from Git at registration, a central registry service, and the external service path.

## Consequences

**First slice** (implemented after the lead accepts this text):

- the index format in `capability`, and the named keyring form;
- `grundyctl` writing release documents and the signed index, and requiring a display name;
- the `capability_sources` table and the two new `component_releases` columns;
- `source add`, `sync`, `trust`, `approve` and `list`;
- the key binding and naming rules in `register` and `sync`.

It reuses `verify_release`, `check_component`, `put_bytes`, `component_tool_name` and the policy unchanged. Tests:

- idempotent re-sync, trusted and untrusted;
- a wrong key for the index and for a release;
- a tampered index object, release document, descriptor and component;
- duplicate entries and duplicate tool names;
- a partial failure with later entries continuing;
- provenance (`source`, sync attempt, index digest and the approving run in the release summary);
- the key binding: a second source with another key refused for an existing ID; a manual registration updated from a source holding the same key; refusals naming the key;
- a display name equal to the ID refused, and a keyring entry without a name refused by `source add`;
- `trust` on and off, each recorded, changing what the next sync does;
- a staged release refused when called, with the source and approve command in the reason;
- one approved component called through MCP by `tests/vact-csv-to-json/mcp_client.py`, and by Wallace.

**Order with 0016.** Registration changes had to wait for the service removal, because both touch `register_release`. That removal has landed ([plan 0019](../plans/active/0019-gemini-handoff.md#task-5-evidence)).

**Deferred** (each needs review before it is built):

- revocation and `source remove` (0013 phase 2);
- key rotation for a component and for a source;
- a state-wide switch forbidding auto-approval;
- the daemon record: the host capability a routine uses to reach a local service, and the service's deployment;
- remote sources over HTTPS, S3 or a package registry (0013 phase 3 and question 3);
- index freshness and rollback protection (a sequence number or expiry in the index) for remote sources.

**Withdrawn:** 0013 section 4 and phase 4 (service descriptors, covered by components that use services), and this record's earlier first-source binding and `--adopt`. **Unchanged:** `grundyoke register` for one-off releases, now subject to the key binding.

**Checks.**

- 13: the staged-release refusal, the trust tests, and the policy test `component_policy_requires_an_approved_release_and_known_actor`.
- 15: the provenance test.
- 16: the partial-failure test.
- 22: `check-crate-edges.py`. No new dependency edge is added: `cpm` already uses `cruntime`, and `grundyctl` already uses `capability`.
- 17 and 21: the MCP demonstration above.
