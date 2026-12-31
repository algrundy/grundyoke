# Architectural decision records

Significant architectural decisions are recorded here (invariant 19). Each record states the problem, the alternatives considered, the chosen approach, and its consequences.

## How to use this index

Read this index, not the whole archive. Find the records whose **subsystems** or **invariants** your task touches, and open those. Before proposing a dependency, service, or mechanism, check [Rejected and removed](#rejected-and-removed). If what you want is listed there, supersede that record first; don't quietly reintroduce it. Decision [0040](0040-how-work-is-decided-and-documented.md) sets these conventions.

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
- Architectural changes start here, before implementation ([0040](0040-how-work-is-decided-and-documented.md), invariant 24). [CONTRIBUTING.md](../../CONTRIBUTING.md) sets the threshold.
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
| [0010](0010-preference-crate.md) | `preference`: tool-transition posteriors over grundy-sim Parquet traces | Proposed (direction from the lead's spec) | Partial: library, inspector and opt-in Wallace selection. Real-model benefit unmeasured | `preference`, grundy-sim traces | 07, 21 | — | Learns tool-transition posteriors from Parquet traces with DuckDB and selects by argmax Thompson sampling. |
| [0015](0015-temperament.md) | Temperament: Wallace's behavioral parameters, held outside the model | Accepted | Partial — [profile and selection](../plans/active/0018-context-notes-temperament.md), [controlled fixture](../experiments/E-0001-temperament.md). Real models pending | `wallace`, `crules`, `preference`, profiles (0018) | 07, 13, 20, 21 | 0010 | Versioned behavioral parameters choose among policy-permitted moves. Recorded per run and measured from traces. Research: implementation and experiment are separate milestones. |
| [0018](0018-thread-centric-analytics.md) | Threads: prompt runs, rolling context, a notepad, and isolation | Accepted | [Five slices verified](../plans/active/0018-context-notes-temperament.md#thread-context-acceptance) | `cpm::threads`, `sact::thread`, CLI, `serve`, `ui/desktop`, `wallace` | 01, 02, 07, 08, 09, 12, 13, 14, 15, 16, 25 | 0014, 0015, 0020 | A prompt run is the audited unit, and a thread is an isolated circuit of runs with rolling context, a notepad, profiles, and CPM-computed analytics. The desktop groups views by thread and saves immutable summary charts. |
| [0019](0019-pinned-links-as-query-sources.md) | Pinned links as query sources | Accepted | Verified ([plan 0010](../plans/active/0010-wallace-investigation-views.md)) | `sact::query`, `cruntime::analytical`, `cpm::queries`, `crules` | 08, 14, 15, 16, 23, 25 | 0005, 0009, 0020 | `dataset_query` takes a recorded link. The source is joined whole to the link's reference revision, without a new row bound. |
| [0020](../plans/completed/0020-transient-data-configurable-tools.md) | Transient data: configurable, reusable tools over hard-coding (invariant 25) | Accepted | Completed at lead direction. Invariant 25 in force. Review [inventoried](../plans/completed/0019-gemini-handoff.md#task-4-inventory), and preamble source wording removed ([evidence](../plans/completed/0019-gemini-handoff.md#task-4-evidence)). `fec_import`, ceilings and FEC datasets proposed in 0023 | all tools, `wallace` preamble | 13, 25 | 0009 | Code must not encode particular datasets or step sequences. What can't be inferred is configuration. Operations cover whole sources unless narrowed. |
| [0026](0026-statistical-claims-carry-their-model.md) | Statistical claims carry their model (invariant 26) | Proposed (directed by the lead) | Not started | INVARIANTS.md, `preference`, Wallace findings, grundy-sim scoring, experiment write-ups | 07, 14, 15, 16, 26 | 0010, 0015, 0021 | Every probability or statistical result records its priors, likelihood sources, combined evidence, independence assumptions and sample size, and reports uncertainty. No independence without justification; invalid computations fail visibly. |
| [0027](0027-step-transitions-evidence-authorization-stop.md) | Wallace's step transitions carry evidence, authorization and a stop state | Proposed (gaps recorded at the lead's direction) | Not started | `wallace`, `crules`, `policies/`, `cpm`, `sact`, profiles | 03, 06, 07, 09, 13, 14, 15, 16, 20, 21, 25 | 0015, 0018, 0021, 0026 | Checks extend from tools to Wallace's own steps: a step policy (constraints, not workflows) with receipts for each transition, an explicit stop state with one recorded reason, budgets moved to the profile, and receipts required for "verified" and "done". |
| [0028](0028-retained-document-retrieval.md) | Retained document retrieval and citations | Accepted 2026-12-30 | Partial. [Reader and signed HTML/PDF extraction verified locally](../plans/active/0008-unstructured-retrieval.md#verification); thread search built | `cpm`, `sact`, `crules`, extraction components, desktop | 04, 07, 08, 09, 10, 12–17, 19–22, 24, 25 | 0008, 0012, 0016, 0018, 0020, 0022 | Read bounded page text, trace citations through existing component receipts, search a thread's retained text, and measure OCR in a component. |
| [0030](0030-source-capabilities-leave-grundyoke.md) | Source capabilities live outside Grundyoke | Accepted | Partial: [plan 0024](../plans/active/0024-source-capabilities-leave.md) steps 1–2 | `cruntime`, `sact`, `cpm`, `capability`, `policies/`, `grundy-barn` | 04, 05, 08, 09, 12, 13, 15–17, 20–25 | 0037 | If it names a source, it is not in Grundyoke. |
| [0031](0031-wallace-defines-schemas.md) | Wallace defines schemas for data nobody prepared | Accepted | Not started ([plan 0025](../plans/active/0025-wallace-defines-schemas.md)) | `sact::table`, `cpm::datasets`, `policies/`, desktop | 07–09, 11–17, 20, 21, 25, 26 | 0030, 0038 | Fields state their basis; a rejected schema becomes work to do, not lost data. |
| [0033](0033-review-inbox-and-operator-alerts.md) | Review inbox, operator alerts and remote access | Proposed | Not started | `cpm`, desktop, `serve`, notifier | To be confirmed | 0031, 0039 | Staged review items, alerts without model text, private-network access, one-off budget exceptions. |
| [0034](0034-gaps-found-dogfooding.md) | Gaps found dogfooding: whole datasets, answers, views and context within a run | Accepted 2026-12-30 | Partial ([plan 0034](../plans/active/0034-gaps-found-dogfooding.md)): token counts, the 16K default, coverage under answers, table views, import approval and budget, and context shortening are built; most not yet run on a real model. OCR and citations moved to [plan 0008](../plans/active/0008-unstructured-retrieval.md) | `wallace`, `cpm`, `ui/desktop`, `policies/`, `sact::view` | 01, 02, 08, 09, 12, 13, 14, 16, 25 | 0018 | Run the full-publication benchmark and the new slices on Smackstation. |
| [0035](0035-running-on-other-hosts.md) | Running Grundyoke on other hosts | Proposed | Not started | launcher, `scripts/`, `serve`, runbooks | 13, 16, 20, 23, 25 | 0039 | Choices for cloud and other hosts. |
| [0036](0036-contributor-setup-and-what-work-needs.md) | Contributor setup, and stating what a piece of work needs | Proposed | Not started | `docs/`, plans | 18, 19, 24 | 0040 | Plans say what they need to work on. |
| [0037](0037-capabilities-and-sources.md) | Capabilities and sources | Accepted 2026-12-30 | Verified for local sources ([evidence](../plans/completed/0021-capability-sources.md#verification)) | `capability`, `grundyctl`, `cruntime::vact`, `cpm::components` | 05, 09, 12, 13, 15–17, 20, 22 | — | One mechanism: signed components from approved sources. |
| [0038](0038-datasets-queries-and-results.md) | Datasets, queries and saved results | Accepted 2026-12-30 | Verified for FEC data ([evidence](../plans/completed/0009-saved-results-and-query-executors.md)); configurable limits not built | `cpm`, `sact`, `cruntime::analytical`, `crules`, `policies/` | 04, 07–09, 12–16 | — | Append-only typed revisions, sandboxed queries, saved results, inspection. |
| [0039](0039-desktop-and-remote-execution.md) | Desktop and remote execution | Accepted 2026-12-30 | Verified ([evidence](../plans/completed/0014-remote-wallace.md)) | `ui/desktop`, `grundyoke serve`, CLI | 09, 10, 12, 13, 16 | — | Sandboxed desktop, loopback server, supervised runs, recorded cancellation. |
| [0040](0040-how-work-is-decided-and-documented.md) | How work is decided and documented | Accepted 2026-12-30 | Implemented | `docs/`, AGENTS, CONTRIBUTING, `scripts/` | 17–19, 21, 22, 24 | 0001 | Decide before building; status and evidence; archive what is replaced. |
| [0041](0041-ui-first-and-document-upload.md) | The UI first, and document upload | Proposed | Not built | `ui/desktop`, `grundyoke serve`, CLI, `cpm` | 09, 10, 12, 13, 16, 24 | 0018, 0028, 0039 | New features get a UI route; the CLI keeps core operations; upload a document into a thread. |
| [0042](0042-publisher-tool-name.md) | Name the publisher tool for what it does | Proposed | Not built | `grundyctl`, `grundy-barn` | 05 | 0030, 0037 | Rename `grundyctl` to `grundy-publish`; component home is already decided. |
| [0043](0043-polite-outbound-requests.md) | Tiered, editable policy, starting with polite outbound requests | Proposed | Not built | `cpm`, `crules`, `policies/`, `cruntime`, `serve`, `ui/desktop` | 07, 12, 13, 16, 25 | 0030 | Rules decide over stored settings in floor, global and override tiers, edited in the UI; first rule refuses a tool after three failures. |
| [0044](0044-network-routes.md) | Network routes: direct, VPN and Tor | Proposed | Not built | host fetch, `cpm`, `crules`, services | 09, 13, 15, 16, 23 | 0030, 0043 | One named route per source; never changed to evade a refusal; fail closed. |
| [0045](0045-credentials.md) | Credentials Wallace can use and cannot see | Proposed | Not built | `capability`, `grundyctl`, host fetch, `cpm`, `crules` | 09, 12, 13, 16 | 0030, 0037, 0043 | Releases declare which credential goes where; secrets stay encrypted on the box and the host attaches them. |
| [0046](0046-watching-the-box.md) | Wallace watches the box; programs with no model act on it | Accepted 2026-12-31 | Partial: [slices 1 and 2](../plans/active/0046-watching-the-box.md#slices) done | host sensor and enforcer, `cpm`, `crules`, `serve` | 07, 12, 13, 14, 16, 20 | 0037, 0043 | Deterministic sensor and enforcer under host policy; Suricata inline on Grundyoke's traffic; Wallace explains and proposes. |
| [0047](0047-repeatable-work-is-automated.md) | Repeatable work is automated | Accepted 2026-12-31 | Partial: the rule is in place; [slice 8](../plans/active/0046-watching-the-box.md#slices) of plan 0046 adds its check | `INVARIANTS.md`, plans, runbooks, checks | 10, 13, 16, 28 | 0040 | Repeated processes are automated where that is a good choice; a closed plan says what is automated and what stays manual. |

## Archived

20 replaced records are in the [archive](archive/README.md), which says where each one's rules went. They are history; don't implement from them.

## Rejected and removed

Options that a record deliberately rejected or removed. Reintroducing one needs a record that supersedes the one named here.

| Option | Rejected or removed by | Why, in short |
|---|---|---|
| Valle `core` and `vact-host-bindings` as dependencies | [0011](0037-capabilities-and-sources.md), [0012](0037-capabilities-and-sources.md) | Grundyoke owns the one copy of the capability contract. Valle is a builder and control plane Grundyoke doesn't need. |
| External Sact native-service path | [0016](0037-capabilities-and-sources.md) (accepted; code removed 2026-12-23) | A second capability mechanism with no current user. |
| `vworker` as the component host | [0003](0037-capabilities-and-sources.md) | Pulls in queues, a database, and object-store clients, and keeps resident instances. |
| A second copy of the WIT, or path dependencies on sibling checkouts | [0003](0037-capabilities-and-sources.md), [0012](0037-capabilities-and-sources.md) | Two copies of a contract drift. Path dependencies encode one machine's layout. |
| Independently deployed services per subsystem | [0001](0001-repository-structure-and-crate-boundaries.md), invariant 04 | Logical boundaries are not deployment boundaries. |
| Binding component IDs to directories or key labels, unsigned listings and unrecorded sync | [0022](0037-capabilities-and-sources.md) | The signing public key establishes ownership across directories. The signed set and recorded attempts make publisher intent and partial failures visible. |
| A central registry service | [0013](0037-capabilities-and-sources.md) | Premature, and it contradicts component-first. A static index suffices. |
| Service descriptors or deployment bindings in capability sources | [0022](0037-capabilities-and-sources.md) (accepted), with [0016](0037-capabilities-and-sources.md) | Unnecessary: a component can be the capability to use a service, so sources carry signed components only. |
| Automatic approval for every source; per-source tool namespaces | [0022](0037-capabilities-and-sources.md) (lead's answers, 2026-12-23) | Auto-approval is a recorded, per-source grant of trust, not the default (13). Namespaces would change tool names and the MCP contract. |
| Godot live controller | [0007](0039-desktop-and-remote-execution.md) | The lead moved the desktop to Electron. |
| Desktop writing CPM state, embedding CPM, or streaming unrecorded progress | [0007](0039-desktop-and-remote-execution.md), [0014](0039-desktop-and-remote-execution.md) | Grundyoke is the only writer, and progress comes from committed records. |
| A hand-written SQL parser or allowlist (sqlparser-rs), or catalog isolation without a guard | [0008](0038-datasets-queries-and-results.md) | A second parser can disagree with DuckDB. Without a guard, other tables were reachable. |
| Multi-source SQL written by the caller | [0019](0019-pinned-links-as-query-sources.md) | Removes the single-source guard. Joins come from recorded links. |
| A separate capped lookup tool (`result_lookup`), or row caps by default | [0019](0019-pinned-links-as-query-sources.md), [0020](../plans/completed/0020-transient-data-configurable-tools.md) | Operations cover whole sources unless narrowed. Fixed label formats and caps are hard-coding. |
| Saved results stored as DuckDB tables, or silently truncated | [0009](0038-datasets-queries-and-results.md) | Mixes derived data into the publication store, or poses as complete. |
| Raising the response bound instead of saving results | [0009](0038-datasets-queries-and-results.md) | Model context is the real limit. |
| Linking to the latest snapshot instead of a pinned revision | [0005](0038-datasets-queries-and-results.md) | New data would silently change old results (invariant 12). |
| Prompt persona as the personality mechanism; fine-tuning per personality; temperament inside policy; Wallace adjusting its own temperament | [0015](0015-temperament.md) | Not inspectable or enforceable; ties personality to one model; mixes permission with preference; violates invariant 13. |
| A prompt layer between threads and runs; threads without context; model-assembled context; editable notes | [0018](0018-thread-centric-analytics.md) | One prompt, one run. Threads carry context. Assembly must be deterministic. Notes are append-only. |
| Concurrent recorded runs on one state | [0008](0038-datasets-queries-and-results.md), [0014](0039-desktop-and-remote-execution.md) | Deferred, not rejected: recovery assumes one writer. |
| An ADR for every change, ADRs written after the code, or separate rules for agents | [0017](0040-how-work-is-decided-and-documented.md) | Friction, lost reasoning, and a double standard. |
| Recomputing summary views on open | [0018](0018-thread-centric-analytics.md) | A view preserves the immutable result its receipt identifies. |
| Grundyoke suspending its host, or a cross-platform power module in Grundyoke | [0025](../plans/backlog/0023-smackstation-power-policy.md) | Host power isn't Grundyoke state. Sleep is an opt-in host setup for one local Linux box; Grundyoke only reports `idle_seconds` and holds a run inhibitor. |
| Scheduled wake, working hours or power time limits for Wallace runs | [0025](../plans/backlog/0023-smackstation-power-policy.md) | Wallace is probabilistic, so a schedule would wake an idle box or cut off a run still making progress. Runs end by graceful cancel. Autonomy may revisit how work starts in its own record. |
| Source-specific code in this workspace, in any crate; dynamic native libraries as capabilities; components that open their own connections | [0030](0030-source-capabilities-leave-grundyoke.md) | Grundyoke would still grow with every source. Native libraries have no sandbox or limits. The host could not limit, retain or record a fetch it did not make. |
| `fec_import`, its WASM normalizer and the `--component` flag | [0023](0038-datasets-queries-and-results.md) §1, through [0030](0030-source-capabilities-leave-grundyoke.md) §5 | A second write path with a fixed schema, a silent sample and no reader. Its old tables and receipts stay. |
| Losing or silently trimming data when a proposed schema fails | [0031](0031-wallace-defines-schemas.md) §3 | A rejection is an item to handle. The data stays usable, flagged, under an interim schema. |
| A model with shell or `sudo` to defend the host | [0046](0046-watching-the-box.md) | Hostile input would become commands. |
