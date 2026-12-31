# 0016 — Retire the external Sact service path

- Status: **Accepted** by the human lead on 2026-12-23, after the removal was verified. The direction (drop the external Sact services dependency, keep the internal `sact` crate) was set by the lead on 2026-12-22. The details were written by a development agent. See the lead's note on future services under [Acceptance](#acceptance).
- Date: 2026-12-22
- Decided by: human lead. The removal slice below was directed through [plan 0019](../../plans/completed/0019-gemini-handoff.md), task 5, on 2026-12-23.
- Supersedes the Sact bullet of [0004](0004-external-components-and-services.md) and decision 8 of [0012](0012-capability-contract-in-grundyoke.md).

## Context

### Why the external Sact path existed

- **To let capabilities come from more than one repository.** [0004](0004-external-components-and-services.md) separated capabilities from the core so that several repositories could provide them, and so that people outside the project could build tools without changing Grundyoke. Sact was the route for capabilities that ran as their own processes.
- **To salvage work from Valle.** Sact came from the earlier Valle project. Using it at first kept the services, protocol and proofs already built there, notably the Vextract PDF proof, instead of rebuilding them. It carried Valle's model with it: its protocol types were Valle core's protocol-version-1 shapes, pinned by golden tests, and [0012](0012-capability-contract-in-grundyoke.md) left them unchanged.

### Why it goes

- **The goal it served is met another way.** Since 0012, any repository can build signed components against Grundyoke's own `capability` contract, and Grundyoke verifies, approves and records them. Several repositories and outside authors are served by that path, and [0013](0013-capability-registry.md) and [0022](0022-capability-sources-component-only.md) (accepted) connect whole repositories of them. A second mechanism adds nothing to that goal.
- **It is the last remnant of the old model.** After 0012, the external Sact path is the only thing in Grundyoke still shaped by Valle.
- **The name collides with the internal mechanism.** "Sact" names two different things, and that has caused confusion in records, code review and conversation:
  1. **The internal `sact` crate.** It holds Grundyoke's tool semantics: `CapabilityContract`, the FEC and dataset tool descriptions, component argument types. It is the dependency leaf that `cpm`, `cruntime`, `cmcp` and `grundyoke` build on. This decision does not touch it.
  2. **The external Sact repository.** Independently running native services, reached over HTTP through the protocol types in `capability::service`.
- **Maintaining it is tedious, and the tedium makes the system more complicated than it needs to be.** Keeping Sact, or anything adjacent to it, working means:
  - a second capability mechanism beside signed WASM components, with its own registration (`register-service`), binding files, adapter, policy and receipts, so every change to registration, policy or inspection has to be made and verified twice;
  - a running process per service, with endpoints, bearer tokens and secret files to configure;
  - an S3-compatible object store for every call. Even the test setup decays: by 2026-12-23 the MinIO images the proof used were no longer publicly downloadable;
  - keeping Valle's protocol shapes in step with a project Grundyoke no longer follows.
- **Nothing uses it.** One service (the Vextract proof) ever did, and a live Sact call was not re-verified after 0012. The invariants make services the exception ("Component Primacy and Service Justification"), and no current capability needs one.

Keeping it means maintaining a Valle-shaped protocol and a second registration path for no current user (invariant 20). It also blocks a clean answer to 0013's open question 4.

## Decision

1. **Grundyoke stops depending on the external Sact repository and its service protocol.** Grundyoke's architecture has one capability mechanism: signed components built against `capability` and hosted by `cruntime`.
2. **The internal `sact` crate stays**, with its current role and dependency rules. Documentation refers to it as "the `sact` crate" (code formatting) so it is never confused with the retired repository. Renaming it is out of scope.
3. **The native-service path is retired, not deleted in this record.** Removing the code is a separate, reviewable slice (see Consequences), so the removal itself can be verified through the user-facing path (invariant 17).
4. **Recorded history is kept.** Existing `service_bindings` rows and service-call receipts stay readable (invariant 12). Only new registration and new calls are removed.
5. **Services remain possible in principle.** The service-justification invariant still applies. A future service must arrive through a new decision record with its own justification and contract. It does not inherit the Sact protocol.

## Alternatives considered

- **Migrate Sact onto `capability` (0012's planned follow-up).** That keeps a second mechanism alive and spends effort on a path with no current user. Rejected for now. A new decision can revive services later.
- **Leave it in place, undocumented as deprecated.** That is the drift invariant 19 forbids: the architecture would describe a path nobody intends to maintain.
- **Rename the internal crate at the same time.** It would reduce the name collision, but it touches every crate. Deferred: once the external Sact path is gone, the collision mostly disappears.

## Consequences

**Easier**
- One capability mechanism, one registration path, one contract.
- No remaining Valle-shaped types once the code is removed.
- 0013 (capability sources) only has to handle signed component releases.

**Follow-up slice: remove the code** (to be scheduled as a work item):
- `capability`: remove `service` (`crates/capability/src/service.rs`, its re-exports in `lib.rs`) and the 0011 golden tests that pin Valle shapes.
- `cruntime`: remove `service.rs` and the service adapter.
- `cpm`: remove `services.rs` and its uses in `lib.rs` and `local.rs`. Keep the stored rows readable through run inspection.
- `crules`: remove service policy hooks. Retire `policies/local-services.star`.
- `grundyoke`: remove the `register-service` command and service wiring in `main.rs`.
- `sact`: remove the service variant from `contract.rs` if one exists only for this path.
- Docs: retire `docs/runbooks/components/native-services.md` (keep it, marked historical) and update `services/README.md`.
- Verify: build, tests, a component call through MCP, and `run_inspect` on an old service-call receipt.

**Harder**
- Anything that genuinely needs a long-running process now needs its own decision first. That is intended.

## Removal (directed 2026-12-23 through plan 0019)

The checklist above was carried out on branch `isolation`. Evidence: [plan 0019, task 5](../../plans/completed/0019-gemini-handoff.md#task-5-evidence).

- **Removed:**
  - `capability::service` and its two Valle golden tests;
  - `cruntime::service` and its `object_store` and `futures-util` dependencies;
  - `cpm::services`, with its tool listing, its dispatch, and its collision check in component registration;
  - the service policy hooks in `crules` and `policies/local-services.star`;
  - `grundyoke register-service`;
  - `sact::contract::Execution::Service` and `sact::INVOKE_SERVICE`;
  - the service wording in Wallace's preamble.
- **Kept for history (12):**
  - The `service_bindings` and `service_calls` tables are still created in every state, so `inspect`'s joins resolve.
  - `inspect` still shows each call's binding digest, input and idempotency key.
  - `run_inspect` reads a retired tool's attempt with the generic registered-tool references.
  - The retired policy's source stays in each state's `policies` table.
- **Behavior now:** a retired tool name is refused as "unknown Grundyoke capability", the same answer any unknown name gets.
- **Side effect:** `cargo check -p cpm` now builds on its own. Before, `cruntime::service` needed reqwest's `json` feature, which only workspace unification supplied.
- **No listed check was retired.** The two removed tests are not in the [check map](../../invariant-checks.md).

## Acceptance

The lead accepted this record on 2026-12-23 and added a note on future services:

- **The record overstates how hard a service would be.** A capability that needs a long-running process could be a local daemon, with a signed component as its utility: the routine that holds the capability's logic. The daemon owns only the process, and the component stays the unit Grundyoke verifies, approves and records.
- **The requirement stands.** Grundyoke does not depend on the external Sact repository, its protocol, or its registration path, and a future service still arrives through its own record (decision 5). That record should start from the daemon-plus-component shape above rather than from the retired protocol.
