# Architectural decision records

Significant architectural decisions are recorded here (invariant 19). Each record states the problem, the alternatives considered, the chosen approach, and its consequences.

## How to use this index

Read this index, not the whole archive. Find the records whose **subsystems** or **invariants** your task touches, and open those. Before proposing a dependency, service, or mechanism, check [Rejected and removed](#rejected-and-removed). If what you want is listed there, supersede that record first; don't quietly reintroduce it. Decision [0021](0021-documentation-structure-and-completion-evidence.md) sets these conventions.

## Conventions

- One file per decision: `NNNN-short-title.md`, numbered sequentially.
- **Decision status** is one of:
  - **Proposed**: a recommendation, not yet approved;
  - **Accepted**: approved by the human lead;
  - **Superseded by NNNN**;
  - **Rejected**.

  Agents may write Proposed records. Only a human makes a record Accepted (AGENTS.md, "Human Authority").
- **Implementation status** is tracked separately, in this index only:
  - **Not started**;
  - **Partial**: some slices are built;
  - **Implemented**: built and tested, but not demonstrated through the user-facing path, or not recorded;
  - **Verified**: demonstrated through the user-facing path, with the evidence linked.

  A decision can be Accepted and Not started, or Proposed and Verified. Update this column in the same change as the work. Never mark Verified without an evidence link. For research features, implementation and experimental validation are separate milestones, and the summary says which one is done.
- Architectural changes start here, before implementation ([0017](0017-decisions-before-implementation.md), invariant 24). [CONTRIBUTING.md](../../CONTRIBUTING.md) sets the threshold.
- Do not rewrite an accepted record to reflect a new direction. Write a new record that supersedes it.
- Every record lists the alternatives it rejected, including dependencies it removes, and why. Add lasting rejections to [Rejected and removed](#rejected-and-removed).

## Template

```markdown
# NNNN — Title

- Status: Proposed | Accepted | Superseded by NNNN | Rejected
- Date: YYYY-MM-DD
- Decided by: (human name/role, or "pending"; say what the lead directed)
- Subsystems: (crates, components, documents, or processes affected)
- Invariants: (the invariants it applies or changes)
- Builds on / supersedes: (earlier records)

## Context
What problem is being solved, and what forces apply.

## Decision
What was decided.

## Alternatives
What else was considered, including options that keep or reintroduce a dependency, and why each was not chosen.

## Consequences
What becomes easier, what becomes harder, what follow-up is required.
Which invariant checks cover it (docs/invariant-checks.md), or which gaps remain.
```

Then add a row to the index below, with the implementation status **Not started**.

## Index

Implementation statuses for records before 0021 were set by a development agent on 2026-12-23 from ARCHITECTURE.md §11 and the plan records. They await the lead's confirmation.

| # | Title | Decision | Implementation | Subsystems | Invariants | Builds on | Summary |
|---|---|---|---|---|---|---|---|
| [0001](0001-repository-structure-and-crate-boundaries.md) | Repository structure and initial crate boundaries | Accepted (structure); Proposed (scaffold details); repository scope superseded by 0004 | Implemented | workspace, all crates | 04, 19, 20, 22 | — | A Cargo workspace of separate crates whose dependency directions ARCHITECTURE.md §4 permits. |
| [0002](0002-fec-indiv-slice.md) | Local FEC INDIV slice | Proposed (never formally accepted) | Implemented ([runbook](../runbooks/components/fec-indiv.md)) | `cpm`, `cruntime::fec`, `wallace`, `cmcp`, CLI | 04, 07, 09 | 0001 | First runnable slice: Wallace finds, retains, and imports FEC INDIV through MCP, with a WASM line normalizer and SQLite receipts. Its `fec_import` and WASM normalizer were removed under 0030. |
| [0003](0003-vact-component-hosting.md) | Hosting signed Vact releases in Grundyoke | Proposed; contract parts superseded by 0011, then 0012 | Implemented (hosting, under 0012's contract) | `cruntime::vact`, `cpm` | 04, 05 | 0001 | Verify and run signed WASM releases in-process, with fuel, memory, and input limits, a compiled cache, and execution slots. |
| [0004](0004-external-components-and-services.md) | External components and services | Accepted; Sact part superseded by 0016 | Partial | `cpm`, `cruntime`, `capability` | 04, 05 | supersedes 0001's single-repo rule | Grundyoke owns policy and receipts. Capability repositories ship signed components. External native services were the second path (code removed under 0016). |
| [0005](0005-table-definitions-and-dataset-revisions.md) | Table definitions, append-only dataset revisions, and links | Proposed | Verified ([plan 0004](../plans/completed/0004-fec-committee-history.md)) | `cpm::datasets`, `crules`, policies | 07, 12, 14 | 0002 | Definitions are proposed from retained documentation and checked deterministically. Publication appends pinned revisions, and links pin both revisions. |
| [0006](0006-duckdb-dataset-storage.md) | Typed DuckDB dataset storage and SQLite operational receipts | Proposed | Implemented | `cpm`, `cruntime::analytical`, `datasets.duckdb` | 07, 12 | revises 0005 (storage) | Published rows go to typed DuckDB tables; SQLite keeps operational receipts. **No alternatives recorded:** why not Postgres, ClickHouse, or SQLite rows is undocumented. |
| [0007](0007-electron-desktop.md) | Electron live desktop and recorded cancellation | Proposed (move to Electron directed by the lead) | Verified ([plan 0005](../plans/completed/0005-electron-desktop.md)) | `ui/desktop`, CLI | 09, 10, 16 | — | An Electron window drives the CLI and reads receipts. Cancellation is recorded by Grundyoke, never by the window. Replaces Godot. |
| [0008](0008-dataset-queries-and-capability-contracts.md) | Read-only dataset queries, run inspection, and capability contracts | Proposed (observer path decided by the lead); executor parts superseded by 0009 | Verified ([plan 0007](../plans/completed/0007-query-and-run-inspection.md)) | `sact`, `cruntime::analytical`, `cpm`, `cmcp`, `crules` | 07, 08, 09, 13 | 0006 | Sandboxed single-source DuckDB queries behind a parser-based guard. Bounded `run_list` and `run_inspect`, capability contracts in `tools/list`, and a read-only observer. |
| [0009](0009-saved-results-and-query-executors.md) | Saved results, saved queries, pluggable query executors, and Wallace's latitude | Proposed (direction set by the lead) | Verified ([plan 0009](../plans/completed/0009-saved-results-and-query-executors.md)) | `sact`, `cruntime::analytical`, `cpm` | 04, 08, 12, 15 | 0008 | Large results are kept as immutable Parquet artifacts with lineage. Executors are a registry of dialect descriptors. Wallace chooses its SQL. |
| [0010](0010-preference-crate.md) | `preference`: tool-transition posteriors over grundy-sim Parquet traces | Proposed (direction from the lead's spec) | Partial: library, inspector and opt-in Wallace selection. Real-model benefit unmeasured | `preference`, grundy-sim traces | 07, 21 | — | Learns tool-transition posteriors from Parquet traces with DuckDB and selects by argmax Thompson sampling. |
| [0011](0011-own-vact-release-format.md) | Grundyoke owns its copy of the Vact release and Sact service wire formats | Superseded by 0012 | — (intermediate step) | `capability` | 04 | partly supersedes 0003 | Intermediate step that dropped Valle `core` by copying the formats in. |
| [0012](0012-capability-contract-in-grundyoke.md) | Grundyoke owns the capability contract; capability repositories hold capabilities only | Proposed (direction set by the lead) | Verified ([plan 0013](../plans/active/0013-capability-contract.md)) | `capability`, `capability-sdk`, `grundyctl`, `cruntime::vact` | 04, 05, 22 | 0003, 0011 | One copy of the contract (`grundy:capability@1.0.0`), the SDK, and `grundyctl` live in Grundyoke. Capability repositories depend on the SDK. |
| [0013](0013-capability-registry.md) | Capability sources: a registry for connecting independent capability repositories | Proposed, amended by accepted 0022 | [Local slice verified](../plans/completed/0021-capability-sources.md#verification), remote transport deferred | `cpm`, `capability`, `grundyctl` | 13, 15, 20 | 0012 | Operators connect capability repositories as sources with a static signed index, instead of registering releases one by one. |
| [0014](0014-remote-wallace-execution.md) | Remote Wallace execution (`grundyoke serve` and remote Electron transport) | Proposed; deferred systemd and wake items taken up by 0024 | Verified ([plan 0014](../plans/completed/0014-remote-wallace.md)) | `grundyoke serve`, `ui/desktop` | 09, 13, 16 | 0007, 0008, 0009 | A loopback HTTP/SSE server over SSH forwarding supervises CLI workers. Run lifetime belongs to the server, and cancellation settles in CPM. |
| [0015](0015-temperament.md) | Temperament: Wallace's behavioral parameters, held outside the model | Accepted | Partial — [profile and selection](../plans/active/0018-context-notes-temperament.md), [controlled fixture](../experiments/E-0001-temperament.md). Real models pending | `wallace`, `crules`, `preference`, profiles (0018) | 07, 13, 20, 21 | 0010 | Versioned behavioral parameters choose among policy-permitted moves. Recorded per run and measured from traces. Research: implementation and experiment are separate milestones. |
| [0016](0016-retire-external-sact-services.md) | Retire the external Sact service path | Accepted 2026-12-23 (removal directed through [plan 0019](../plans/active/0019-gemini-handoff.md)) | Verified ([plan 0019](../plans/active/0019-gemini-handoff.md#task-5-evidence)) | `cpm::services`, `capability::service`, `cruntime` (all removed) | 12, 17, 19, 20 | supersedes part of 0004 and 0012 | Remove external native services. Signed components become the only capability mechanism. A future service needs its own record; the lead's direction is a local daemon with a component as its routine. |
| [0017](0017-decisions-before-implementation.md) | Decisions before implementation: how humans and agents contribute | Proposed (direction set by the lead) | Implemented (invariant 24, CONTRIBUTING, AGENTS) | process | 18, 19, 24 | — | Architectural change starts as a Proposed record, reviewed before code, by the same rules for humans and agents. |
| [0018](0018-thread-centric-analytics.md) | Threads: prompt runs, rolling context, a notepad, and isolation | Accepted | [Five slices verified](../plans/active/0018-context-notes-temperament.md#thread-context-acceptance) | `cpm::threads`, `sact::thread`, CLI, `serve`, `ui/desktop`, `wallace` | 01, 02, 07, 08, 09, 12, 13, 14, 15, 16, 25 | 0014, 0015, 0020 | A prompt run is the audited unit, and a thread is an isolated circuit of runs with rolling context, a notepad, profiles, and CPM-computed analytics. The desktop groups views by thread and saves immutable summary charts. |
| [0019](0019-pinned-links-as-query-sources.md) | Pinned links as query sources | Accepted | Verified ([plan 0010](../plans/active/0010-wallace-investigation-views.md)) | `sact::query`, `cruntime::analytical`, `cpm::queries`, `crules` | 08, 14, 15, 16, 23, 25 | 0005, 0009, 0020 | `dataset_query` takes a recorded link. The source is joined whole to the link's reference revision, without a new row bound. |
| [0020](../plans/completed/0020-transient-data-configurable-tools.md) | Transient data: configurable, reusable tools over hard-coding (invariant 25) | Accepted | Completed at lead direction. Invariant 25 in force. Review [inventoried](../plans/active/0019-gemini-handoff.md#task-4-inventory), and preamble source wording removed ([evidence](../plans/active/0019-gemini-handoff.md#task-4-evidence)). `fec_import`, ceilings and FEC datasets proposed in 0023 | all tools, `wallace` preamble | 13, 25 | 0009 | Code must not encode particular datasets or step sequences. What can't be inferred is configuration. Operations cover whole sources unless narrowed. |
| [0022](0022-capability-sources-component-only.md) | Capability sources: component-only, trusted auto-approval, and key-bound component IDs | Accepted 2026-12-23 | [Verified for local sources](../plans/completed/0021-capability-sources.md#verification) | `capability`, `grundyctl`, `cruntime::vact`, `cpm::components`, CLI | 09, 12, 13, 15, 16, 17, 20, 21, 22, 24 | 0012, 0013, 0016 | Sources publish only signed components with a signed index. Trusted sources auto-approve on sync and others stage; a component ID stays with its first signing key; components and keys need human-readable names. |
| [0023](0023-hard-coding-review.md) | Hard-coding review under 0020: retire `fec_import`, configure ceilings, describe FEC datasets as data | Proposed (review directed by the lead through [plan 0019](../plans/active/0019-gemini-handoff.md)) | Partial: [§1 built](../plans/active/0024-source-capabilities-leave.md#progress); §3 replaced by 0030 | `sact`, `cpm::local`, `cruntime::fec`, `cruntime::analytical`, `components/fec-indiv`, CLI | 08, 12, 13, 16, 17, 23, 25 | 0002, 0005, 0008, 0009, 0020 | Removes the legacy import and its silent sample, and makes host ceilings operator configuration that defaults to today's values. FEC datasets become data in the FEC tooling. |
| [0024](0024-smackstation-service-and-wake.md) | Run `serve` as a systemd user service, hold sleep during runs, and wake Smackstation over LAN | Accepted 2026-12-24 | Verified ([plan 0022](../plans/completed/0022-smackstation-service-and-wake.md#verification)) | `grundyoke serve`, `run-smackstation.py`, `scripts/systemd` | 09, 16, 17, 20, 23 | 0014 | A user unit runs `serve` and drains on stop. `--inhibit-sleep-during-runs` blocks suspend only while a run holds the slot. The launcher sends Wake-on-LAN to the Wi-Fi MAC. |
| [0025](0025-smackstation-power-policy.md) | Smackstation power policy: an opt-in sleep policy for a local Linux development box | Accepted 2026-12-24 (revised before acceptance to scope it to an opt-in local box and drop scheduled wake) | Partial: all three slices verified live ([plan 0023](../plans/active/0023-smackstation-power-policy.md#live-verification-2026-12-24-after-the-leads-install)); a run longer than the threshold not yet observed | Smackstation host, `grundyoke serve` (`/health`), launcher, `ui/desktop` | 09, 13, 16, 20, 23, 25 | 0014, 0024 | A host timer suspends after a configured idle period, respecting run inhibitors. `serve` reports `idle_seconds`. The launcher and desktop wake the box over wired or Wi-Fi WoL. Opt-in, Linux with systemd only; runs are never cut off for power, and there is no scheduled wake. |
| [0026](0026-statistical-claims-carry-their-model.md) | Statistical claims carry their model (invariant 26) | Proposed (directed by the lead) | Not started | INVARIANTS.md, `preference`, Wallace findings, grundy-sim scoring, experiment write-ups | 07, 14, 15, 16, 26 | 0010, 0015, 0021 | Every probability or statistical result records its priors, likelihood sources, combined evidence, independence assumptions and sample size, and reports uncertainty. No independence without justification; invalid computations fail visibly. |
| [0027](0027-step-transitions-evidence-authorization-stop.md) | Wallace's step transitions carry evidence, authorization and a stop state | Proposed (gaps recorded at the lead's direction) | Not started | `wallace`, `crules`, `policies/`, `cpm`, `sact`, profiles | 03, 06, 07, 09, 13, 14, 15, 16, 20, 21, 25 | 0015, 0018, 0021, 0026 | Checks extend from tools to Wallace's own steps: a step policy (constraints, not workflows) with receipts for each transition, an explicit stop state with one recorded reason, budgets moved to the profile, and receipts required for "verified" and "done". |
| [0021](0021-documentation-structure-and-completion-evidence.md) | Documentation structure, navigable index, invariant checks, completion evidence | Proposed (directed by the lead) | Implemented | `docs/`, AGENTS.md, CONTRIBUTING.md, `scripts/` | 17, 18, 19, 21, 22, 24 | 0001, 0017 | Docs are split by purpose. This index tracks implementation separately. Invariants map to checks, and completion requires evidence. |
| [0028](0028-retained-document-retrieval.md) | Retained document retrieval and citations | Proposed overall; slices 1–2 lead-directed | Partial. [Reader and signed HTML/PDF extraction verified locally](../plans/active/0008-unstructured-retrieval.md#verification) | `cpm`, `sact`, `crules`, extraction components, desktop | 04, 07, 08, 09, 10, 12–17, 19–22, 24, 25 | 0008, 0012, 0016, 0018, 0020, 0022 | Read bounded page text, trace citations through existing component receipts, search a thread's retained text, and measure OCR in a component. |
| [0029](0029-stabilize-existing-workflows.md) | Stabilize existing workflows before adding capabilities | Proposed; §1–4 directed through 0030 | Partial: [§1–4 built](../plans/active/0024-source-capabilities-leave.md#progress), live desktop check open | desktop, `serve` tests, `cpm`, legacy FEC import, runbooks | 09, 10, 12, 13, 15–20, 22–25 | 0007, 0008, 0014, 0018, 0021, 0023, 0025 | Stabilize the test baseline, prevent ambiguous desktop resubmission, preserve terminal outcomes, and retire the redundant FEC write path. |
| [0030](0030-source-capabilities-leave-grundyoke.md) | Source capabilities live outside Grundyoke | Accepted 2026-12-27 | Partial: [step 1 built](../plans/active/0024-source-capabilities-leave.md#progress) | `cruntime`, `sact`, `cpm`, `capability`, `capability-sdk`, `crules`, `policies/`, `grundy-barn` | 04, 05, 08, 09, 12, 13, 15–17, 20–25 | 0004, 0012, 0016, 0022, 0023, 0029 | Code that names a source (FEC, SEC) moves to signed WASM components in `grundy-barn`. The contract gains declared parameters, host-performed fetch and bounded reads; table definition and publication become generic. SEC moves first, then FEC. |
| [0031](0031-wallace-defines-schemas.md) | Wallace defines schemas for data nobody prepared | Accepted 2026-12-27 (stretch goal) | Not started ([plan 0025](../plans/active/0025-wallace-defines-schemas.md)) | `sact::table`, `cpm::datasets`, dataset policy, desktop, grundy-sim experiments | 07–09, 11–17, 20, 21, 25, 26 | 0005, 0006, 0030 | Wallace proposes a schema without official documentation. Each field states whether it is documented, observed or inferred; anything short of documented is provisional, flagged wherever it is used, and open to operator override. A rejected proposal opens a review item, and the data can load under an interim schema instead of being lost. Tested by hiding known schemas before it is relied on. |
| [0033](0033-review-inbox-and-operator-alerts.md) | Review inbox, operator alerts and remote access | Proposed | Not started | `cpm`, desktop, `serve`, notifier | to be confirmed | 0014, 0024, 0025, 0031 | Wallace's proposals wait for the operator. Alerts carry no model-written text. Email and remote access come after hardening. |

## Rejected and removed

Options that a record deliberately rejected or removed. Reintroducing one needs a record that supersedes the one named here.

| Option | Rejected or removed by | Why, in short |
|---|---|---|
| Valle `core` and `vact-host-bindings` as dependencies | [0011](0011-own-vact-release-format.md), [0012](0012-capability-contract-in-grundyoke.md) | Grundyoke owns the one copy of the capability contract. Valle is a builder and control plane Grundyoke doesn't need. |
| External Sact native-service path | [0016](0016-retire-external-sact-services.md) (accepted; code removed 2026-12-23) | A second capability mechanism with no current user. |
| `vworker` as the component host | [0003](0003-vact-component-hosting.md) | Pulls in queues, a database, and object-store clients, and keeps resident instances. |
| A second copy of the WIT, or path dependencies on sibling checkouts | [0003](0003-vact-component-hosting.md), [0012](0012-capability-contract-in-grundyoke.md) | Two copies of a contract drift. Path dependencies encode one machine's layout. |
| Independently deployed services per subsystem | [0001](0001-repository-structure-and-crate-boundaries.md), invariant 04 | Logical boundaries are not deployment boundaries. |
| Binding component IDs to directories or key labels, unsigned listings and unrecorded sync | [0022](0022-capability-sources-component-only.md) | The signing public key establishes ownership across directories. The signed set and recorded attempts make publisher intent and partial failures visible. |
| A central registry service | [0013](0013-capability-registry.md) | Premature, and it contradicts component-first. A static index suffices. |
| Service descriptors or deployment bindings in capability sources | [0022](0022-capability-sources-component-only.md) (accepted), with [0016](0016-retire-external-sact-services.md) | Unnecessary: a component can be the capability to use a service, so sources carry signed components only. |
| Automatic approval for every source; per-source tool namespaces | [0022](0022-capability-sources-component-only.md) (lead's answers, 2026-12-23) | Auto-approval is a recorded, per-source grant of trust, not the default (13). Namespaces would change tool names and the MCP contract. |
| Godot live controller | [0007](0007-electron-desktop.md) | The lead moved the desktop to Electron. |
| Desktop writing CPM state, embedding CPM, or streaming unrecorded progress | [0007](0007-electron-desktop.md), [0014](0014-remote-wallace-execution.md) | Grundyoke is the only writer, and progress comes from committed records. |
| A hand-written SQL parser or allowlist (sqlparser-rs), or catalog isolation without a guard | [0008](0008-dataset-queries-and-capability-contracts.md) | A second parser can disagree with DuckDB. Without a guard, other tables were reachable. |
| Multi-source SQL written by the caller | [0019](0019-pinned-links-as-query-sources.md) | Removes the single-source guard. Joins come from recorded links. |
| A separate capped lookup tool (`result_lookup`), or row caps by default | [0019](0019-pinned-links-as-query-sources.md), [0020](../plans/completed/0020-transient-data-configurable-tools.md) | Operations cover whole sources unless narrowed. Fixed label formats and caps are hard-coding. |
| Saved results stored as DuckDB tables, or silently truncated | [0009](0009-saved-results-and-query-executors.md) | Mixes derived data into the publication store, or poses as complete. |
| Raising the response bound instead of saving results | [0009](0009-saved-results-and-query-executors.md) | Model context is the real limit. |
| Linking to the latest snapshot instead of a pinned revision | [0005](0005-table-definitions-and-dataset-revisions.md) | New data would silently change old results (invariant 12). |
| Prompt persona as the personality mechanism; fine-tuning per personality; temperament inside policy; Wallace adjusting its own temperament | [0015](0015-temperament.md) | Not inspectable or enforceable; ties personality to one model; mixes permission with preference; violates invariant 13. |
| A prompt layer between threads and runs; threads without context; model-assembled context; editable notes | [0018](0018-thread-centric-analytics.md) | One prompt, one run. Threads carry context. Assembly must be deterministic. Notes are append-only. |
| Concurrent recorded runs on one state | [0008](0008-dataset-queries-and-capability-contracts.md), [0014](0014-remote-wallace-execution.md) | Deferred, not rejected: recovery assumes one writer. |
| An ADR for every change, ADRs written after the code, or separate rules for agents | [0017](0017-decisions-before-implementation.md) | Friction, lost reasoning, and a double standard. |
| Recomputing summary views on open | [0018](0018-thread-centric-analytics.md) | A view preserves the immutable result its receipt identifies. |
| Grundyoke suspending its host, or a cross-platform power module in Grundyoke | [0025](0025-smackstation-power-policy.md) | Host power isn't Grundyoke state. Sleep is an opt-in host setup for one local Linux box; Grundyoke only reports `idle_seconds` and holds a run inhibitor. |
| Scheduled wake, working hours or power time limits for Wallace runs | [0025](0025-smackstation-power-policy.md) | Wallace is probabilistic, so a schedule would wake an idle box or cut off a run still making progress. Runs end by graceful cancel. Autonomy may revisit how work starts in its own record. |
| Source-specific code in this workspace, in any crate; dynamic native libraries as capabilities; components that open their own connections | [0030](0030-source-capabilities-leave-grundyoke.md) | Grundyoke would still grow with every source. Native libraries have no sandbox or limits. The host could not limit, retain or record a fetch it did not make. |
| `fec_import`, its WASM normalizer and the `--component` flag | [0023](0023-hard-coding-review.md) §1, through [0030](0030-source-capabilities-leave-grundyoke.md) §5 | A second write path with a fixed schema, a silent sample and no reader. Its old tables and receipts stay. |
| Losing or silently trimming data when a proposed schema fails | [0031](0031-wallace-defines-schemas.md) §3 | A rejection is an item to handle. The data stays usable, flagged, under an interim schema. |
