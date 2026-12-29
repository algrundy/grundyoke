# Grundyoke — Architecture

> **Status: DRAFT, pending human review.**
> Last revised 2026-12-22 for decisions [0015](docs/decisions/0015-temperament.md), [0016](docs/decisions/0016-retire-external-sact-services.md) and [0017](docs/decisions/0017-decisions-before-implementation.md).
> [FEC tables](docs/runbooks/components/fec-tables.md) and [signed capability components](docs/runbooks/components/capabilities.md) are runnable. The broader design remains proposed. Section 11 records what is implemented.
> Binding requirements are in [INVARIANTS.md](INVARIANTS.md). Where this document and the invariants disagree, the invariants win. Report the disagreement; don't settle it silently.

## 1. Overview

Grundyoke is a component-oriented environment where Wallace and human operators work together on objectives. In it they compose capabilities, retain knowledge, inspect evidence, and revise work.

The architecture separates five concerns:

| Concern | Question it answers | Owner |
|---|---|---|
| Contracts | What is a capability, and what does it require and produce? | the `sact` crate (internal tool semantics); `capability` (the external component contract) |
| Rules | Is this action, recipe, or composition allowed and valid? | `crules` (evaluates), `cpm` (enforces) |
| Supervision | Should this work run, and what is its durable state? | `cpm` |
| Execution | How is authorized work actually run? | `cruntime` |
| Decision-making | Which actions should be taken to pursue an objective? | `wallace` or a human, shaped by a temperament ([0015](docs/decisions/0015-temperament.md), accepted) |

`cmcp` and the desktop in `ui/desktop/` are interfaces. `grundyoke` assembles the backend. In local mode, the Electron desktop runs each question through `grundyoke wallace`, follows the active attempt with read-only `grundyoke inspect`, and shows the persisted receipt. In remote mode, `grundyoke serve` exposes a loopback HTTP/SSE API (reached over SSH port forwarding) that supervises `grundyoke wallace` on the runtime host, reuses CPM's read-only observer for SSE progress and artifact reads, and owns run lifetime independently of client windows. Cancellation is recorded by Grundyoke in CPM. See [Live Grundyoke desktop](docs/runbooks/desktop.md), [Remote Wallace execution](docs/runbooks/remote.md), [decision 0007](docs/decisions/0007-electron-desktop.md), and [decision 0014](docs/decisions/0014-remote-wallace-execution.md).

## 2. Repository layout

| Path | Purpose |
|---|---|
| `crates/` | The Rust workspace crates (see §3). |
| `components/` | A description of the component model. Component code lives in `grundy-barn` ([0030](docs/decisions/0030-source-capabilities-leave-grundyoke.md)). |
| `services/` | Guidance for independently managed capabilities. |
| `recipes/` | Persistent Starlark recipe definitions (none yet). |
| `policies/` | Starlark policy definitions. |
| `ui/` | The eventual user interface (no framework selected). |
| `docs/decisions/` | Architectural decision records and their index. |
| `docs/plans/` | Work items (active, backlog, completed): durable coordination between humans and agents. |
| `docs/roadmap/`, `docs/research/`, `docs/experiments/` | Sequencing, hypotheses, and empirical results. |
| `docs/runbooks/` | Operational procedures; `components/` has one runbook per component. |
| `docs/invariant-checks.md` | Which checks enforce each invariant. |
| `scripts/` | Repository fitness checks (`check-crate-edges.py`, `check-doc-links.py`) and helpers. |
| `tests/` | Cross-crate and user-facing workflow tests. `vact-csv-to-json/` drives a real `grundyoke mcp` process. |

Grundyoke owns coordination, execution, and the capability contract (`crates/capability`, [decision 0012](docs/decisions/0012-capability-contract-in-grundyoke.md)). Capability repositories such as Vact hold capabilities only. Their signed releases (built with `capability-sdk`, published with `grundyctl`) run in-process. Grundyoke has one capability mechanism: signed components.

> **Naming.** "the `sact` crate" below always means the internal crate in `crates/sact`. The separate Sact repository of native services is no longer used: its service path was removed under [decision 0016](docs/decisions/0016-retire-external-sact-services.md) (§11).

## 3. Crate responsibilities

Each crate's `lib.rs` or `main.rs` holds the authoritative short description of its purpose, ownership, and boundaries. A summary:

- **`grundyoke`** (binary): the entry point and composition root. It handles initialization, configuration, building dependencies, subsystem lifecycle, startup, and graceful shutdown. It should contain minimal application logic.
- **`cpm`**, the Grundyoke Project Manager: the authoritative operational subsystem. It manages projects, objectives, and tasks. It handles job submission and execution supervision, durable execution state, recovery, retries, and cancellation. It registers recipes and policies, keeps artifacts, evidence, and history, and applies authorization and operational constraints. CPM is domain-independent and usable without Wallace or an inference model. It decides *whether* work is permissible, not *which* work is useful.
- **`sact`** (the internal crate, unrelated to the retiring Sact repository): Grundyoke's tool semantics and action contracts. It covers definitions, schemas, preconditions and effects, resource requirements, compatibility, invocation contracts, retry semantics, and validation. It must not depend on databases, application state, inference providers, MCP, Starlark, or runtimes.
- **`cruntime`**: the capability execution environment. It covers WASM hosting, loading and registering components, invocation, host resources, limits and isolation, shared pools and caches, and native and service adapters. It runs authorized work and owns no objectives, durable job state, or planning.
- **`crules`**: declarative evaluation of rules and recipes, using Starlark. It covers recipes, adaptive strategies, policies, capability relationship constraints, preconditions, and evaluation of proposed actions. It does no investigative work, does not execute components, and owns no durable state. Its outputs must be inspectable, deterministic within their evaluation environment, and enforceable by CPM.
- **`cmcp`**: the Model Context Protocol interface. It covers capability discovery, exposure of tools and resources, job submission, inspection of project state, discovery of recipes and policies, and retrieval of results. It is an interface to CPM, not a second implementation, and it keeps no operational state of its own.
- **`wallace`**: Wallace's cognitive architecture and agent lifecycle. It is deliberately unformalized. Wallace is not an LLM. Inference models are replaceable capabilities within it.
- **`capability`**: the contract with capability repositories: the component WIT (`grundy:capability@1.0.0`), the signed release format, and Wasmtime host bindings behind feature `host`. The native-service protocol it used to carry was removed under [0016](docs/decisions/0016-retire-external-sact-services.md). External repositories compile against it, so it stays small and has no internal dependencies.
- **`capability-sdk`**: the guest-side SDK capability repositories depend on. It generates bindings from `capability`'s WIT file and depends on no Grundyoke crate.
- **`grundyctl`** (binary): packages, validates, signs, and publishes capability releases into a release directory. It depends only on `capability`.
- **`preference`** (proposed, [0010](docs/decisions/0010-preference-crate.md)): tool-transition posteriors learned from grundy-sim Parquet traces, with Thompson selection. It is a pure-CPU library with no internal dependencies and no owned state. The `grundyoke` binary connects it to Wallace when the profile enables deference.

## 4. Dependency boundaries

These are **architectural permissions**, not a list of current Cargo dependencies. Add a dependency edge only when an implementation needs it, and only if this table permits it. Grundyoke has no external contract dependencies. `capability` is the contract that capability repositories depend on ([decision 0012](docs/decisions/0012-capability-contract-in-grundyoke.md)). `cpm` uses it only through `cruntime::vact`. Grundyoke does not depend on Valle or on any capability repository.

| Crate | Permitted internal dependencies |
|---|---|
| `sact` | None |
| `capability` | None *(external repositories depend on it)* |
| `capability-sdk` | None *(reads `capability`'s WIT file at build time)* |
| `grundyctl` | `capability` |
| `cruntime` | `sact`, `capability` |
| `crules` | `sact` |
| `cpm` | `sact`, `cruntime`, `crules` |
| `cmcp` | `cpm`, `sact` |
| `wallace` | `sact`, MCP client interface *(provider undecided; see §10)* |
| `grundyoke` | All required application crates |
| `preference` | None *(proposed in [0010](docs/decisions/0010-preference-crate.md))* |

```
              grundyoke   (composition root; may depend on any crate it assembles)
           ┌────┴─────────────┐
           ▼                  ▼
         cmcp ◀· · · · · · wallace      · · ·  MCP protocol, not a Rust dependency
           │                  │         ───▶  permitted crate dependency
           ▼                  │
          cpm                 │
        ┌──┴─────┐            │
        ▼        ▼            │
   cruntime    crules         │
        └──┬─────┘            │
           ▼                  │
          sact ◀──────────────┘
```

Rules:

- Circular dependencies are prohibited.
- `sact` is the leaf. It must stay free of runtime, storage, protocol, and language dependencies so that every layer can share it.
- `wallace` has **no** permitted dependency on `cpm`. Wallace uses the same operational interfaces as other agents and humans, and never manipulates CPM's internal state directly.
- Neither `cruntime` nor `crules` may depend on `cpm`. They are subordinate to it.

## 5. State ownership

Under invariant 22 ("Components must have clear ownership and boundaries"), every piece of persistent state has exactly one owner.

| State | Owner | Durable? | Notes |
|---|---|---|---|
| Projects, objectives, tasks | `cpm` | Yes | Authoritative. |
| Jobs, execution progress, retries, cancellation, recovery | `cpm` | Yes | Language runtimes and execution hosts are never authoritative over job progress. |
| Artifacts, evidence, execution history | `cpm` | Yes | Revision must not destroy history (invariant 12). |
| Registered recipes and policies | `cpm` | Yes | Stored and versioned by CPM. Evaluated by `crules`. |
| Capability contracts (definitions) | `sact` defines the types | — | Built-in contracts are code in `sact` (`CapabilityContract`). Registered components derive theirs from the stored release. `cmcp` publishes each in `tools/list` `_meta["grundyoke/contract"]`. See [0008](docs/decisions/0008-dataset-queries-and-capability-contracts.md). |
| Local capability sources, keyring snapshots and release provenance | CPM | Yes | `capability_sources` records operator grants. The earliest `component_releases` row binds each ID to a public key. Sync and approval attempts identify the published bytes and decision. |
| Loaded components, resource pools, caches, in-flight invocations | `cruntime` | No | Ephemeral. Rebuilt from CPM's record after a restart. |
| Rule evaluation results | `crules` produces them | No | CPM records any result it relies on for enforcement. |
| Protocol sessions | `cmcp` | No | No operational state. |
| Configuration | `grundyoke` | — | Process-level only. |
| Wallace's memory, knowledge, procedural knowledge | **Undecided** | Must be (invariant 01) | See §10. |

SQLite stores local runs, policy revisions, source metadata, and receipts. The legacy INDIV import keeps its original SQLite table. Archived bytes are retained on disk by SHA-256.

CPM owns table definitions, checks, publication receipts, and links between pinned revisions. The receipts point to named typed tables in embedded DuckDB, written under CPM's authorization through `cruntime::analytical`. Read-only queries of one revision or saved result, optionally joined through a recorded link to its reference revision ([0019](docs/decisions/0019-pinned-links-as-query-sources.md)), run through a pluggable `QueryExecutor` (DuckDB today) in a sandbox, and their receipts are attempts in SQLite ([0008](docs/decisions/0008-dataset-queries-and-capability-contracts.md)). CPM also owns the append-only `query_results` and `saved_queries` tables. A saved result's rows are a Parquet artifact in the content-addressed store ([0009](docs/decisions/0009-saved-results-and-query-executors.md)). FEC-specific acquisition, documentation, and proposal rules live in `cruntime::fec`. See [decision 0006](docs/decisions/0006-duckdb-dataset-storage.md).

For components, CPM also owns the `artifacts`, `component_releases`, `component_calls`, and `component_outputs` tables. Artifact bytes live under `<state>/artifacts/<algorithm>/<hex>` and are published before SQL refers to them. `cruntime` owns the shared Wasmtime engine, the byte-bounded compiled-component cache, and the execution slots. None of these are durable.

## 6. Wallace's relationship to CPM

- CPM decides whether work is **permissible** and supervises its execution. Wallace decides **which** work is useful and **how** to pursue an objective.
- Wallace works within rules and permissions that are enforced from outside it, by CPM using `crules` evaluations. It cannot expand its own authority (invariant 13).
- Wallace reaches Grundyoke through the same operational interfaces available to other agents (MCP via `cmcp`), and the UI reaches it through the same capabilities. A human can do anything Wallace can (invariant 10).
- CPM must work fully without Wallace or any inference model.
- Everything Wallace does through CPM is recorded by CPM, so it can be inspected and revised (invariants 09, 11).

## 7. The roles of the `sact` crate, Starlark, and MCP

- **The `sact` crate** describes capabilities: what they need, what they produce, their effects, and how they are invoked. It gives Wallace enough information to decide whether a capability applies ("Action semantics" in the invariants). It also gives CPM and `cruntime` a shared contract that doesn't depend on how a capability is implemented.
- **Starlark** (in `crules`) describes and evaluates **rules**: recipes, policies, constraints, and validation of proposed actions. A temperament ([0015](docs/decisions/0015-temperament.md), accepted) is applied only after policy evaluation, to the permitted moves. It can never widen what policy allows. It does not execute work and does not own execution state. CPM owns execution and enforcement. No custom language, grammar, interpreter, or workflow engine will be built. The local FEC policy gates the FEC tools, `policies/local-datasets.star` authorizes appending dataset revisions, `policies/local-components.star` gates component calls, and `policies/local-queries.star` authorizes dataset queries by dialect.
- **MCP** (in `cmcp`) is how agents, including Wallace, reach Grundyoke. It translates protocol requests into CPM operations and adds no logic of its own. The FEC tools and one tool per approved component release are served over an in-process MCP connection or stdio. `grundyoke mcp --read-only` serves only the read-only views (runs, the catalog, and saved-result pages) from a read-only connection, without the writer lock.

## 8. Components versus services

Capabilities are ordinarily implemented as **composable WASM components** hosted by `cruntime` (invariant 04, "Component Primacy and Service Justification").

An **independently managed service** requires an explicit operational justification, such as:

- An expensive initialization that the host cannot reasonably amortize.
- Persistent live resources that are genuinely needed.
- Native runtime requirements that the component environment cannot meet.
- Necessary process isolation.
- Independent resource management or scaling requirements.

Logical separation alone does not justify a service. A service does not have to run continuously, and on-demand execution is preferred where practical. The capability contract is the same whether a capability is a WASM component, a native library, or a service. Wallace and humans should not have to care which it is.

The criteria are elaborated in [components/README.md](components/README.md) and [services/README.md](services/README.md).

## 9. Logical boundaries versus deployment boundaries

The crates are **logical** boundaries. They define responsibility, ownership, and contracts. They are **not** deployment boundaries. The intended deployment is a single `grundyoke` process that links the crates it needs, plus any services that are individually justified.

A new crate, component, or recipe never on its own justifies a new process, a network hop, or new infrastructure. Introducing an operational boundary requires its own justification and a decision record.

## 10. Open questions (unresolved, require human decision)

1. **Which crate provides Wallace's "MCP client interface"?** `cmcp` is described as the server-side interface to Grundyoke. The options are a client module in `cmcp`, a separate crate, or a third-party MCP client. It is also undecided whether Wallace, if it runs in the same process as `grundyoke`, reaches CPM over a real MCP transport or through an in-process equivalent with the same semantics.
2. **Where does Wallace's durable memory live?** Invariant 01 requires it to be durable and externally accessible. If CPM stores it, CPM must hold it without becoming Wallace-specific. If `wallace` owns its own store, that adds a second owner of durable state, which needs justification.
3. **Does Wallace run inside the `grundyoke` process?** The table allows `grundyoke` to depend on `wallace`, which implies that Wallace runs in the same process. This has not been stated as a decision.
4. **Where are registered capability contracts persisted?** For Vact releases, CPM stores the signed release in `component_releases` (proposed in [0003](docs/decisions/0003-vact-component-hosting.md)). Since [0008](docs/decisions/0008-dataset-queries-and-capability-contracts.md), every tool also has a derived `sact::CapabilityContract`, which is not stored separately. The general answer for other capability kinds is still open.
5. **Where will user-facing workflow tests live?** [0003](docs/decisions/0003-vact-component-hosting.md) proposes external MCP clients under `tests/` that drive the real binary. See [tests/README.md](tests/README.md).
6. **May a second recorded run start while another is live?** Today each recorded run holds the state directory's writer lock, and startup recovery marks every `running` run interrupted. Read-only observers (`grundyoke runs`, `grundyoke inspect`, `grundyoke mcp --read-only`) work alongside a live run. Concurrent recorded runs would need per-run liveness. See [0008](docs/decisions/0008-dataset-queries-and-capability-contracts.md).

## 11. Implemented versus proposed

| Item | State |
|---|---|
| Cargo workspace, edition 2024, resolver 3: `grundyoke`, `cpm`, `sact`, `cruntime`, `crules`, `cmcp`, `wallace`, `capability`, `capability-sdk`, `grundyctl`, `preference` | **Implemented** |
| `grundyoke` binary | **Implemented** for local Wallace, loopback remote server (`grundyoke serve`), direct tool calls, MCP stdio, and run inspection. |
| Crate-level documentation of responsibilities and boundaries | **Implemented** |
| FEC and SEC tools | **Built in, leaving.** Eight tools still name a source. [0030](docs/decisions/0030-source-capabilities-leave-grundyoke.md) (Accepted) moves them to signed components in `grundy-barn`. The first slice's `fec_import` and WASM parser are removed. See [plan 0024](docs/plans/active/0024-source-capabilities-leave.md). |
| Schemas for data nobody prepared | **Accepted, not started** ([0031](docs/decisions/0031-wallace-defines-schemas.md), stretch goal). See [plan 0025](docs/plans/active/0025-wallace-defines-schemas.md). |
| Table definitions, dataset revisions, and links | **Implemented** for FEC Committee Master and INDIV: documentation retention, validated proposals, policy-gated append-only snapshots, and pinned links. CPM tracks revisions in SQLite, and their typed rows live in DuckDB ([0006](docs/decisions/0006-duckdb-dataset-storage.md)). See [0005](docs/decisions/0005-table-definitions-and-dataset-revisions.md) and the [runbook](docs/runbooks/components/fec-tables.md). |
| Signed capability components | **Implemented** for local release directories: `grundyctl` publishing, operator registration, MCP discovery and calls, bounded in-process execution, durable receipts. See [0003](docs/decisions/0003-vact-component-hosting.md) and [0012](docs/decisions/0012-capability-contract-in-grundyoke.md). |
| Capability sources (registry) | **Local directories verified** under [0013](docs/decisions/0013-capability-registry.md) as amended by [0022](docs/decisions/0022-capability-sources-component-only.md). Component-only sources (a component may be the routine that uses a service), a signed index, trusted sources auto-approve and others stage, component IDs bound to their first signing key, and required human-readable names. See [verification](docs/plans/completed/0021-capability-sources.md#verification) and the [operator workflow](docs/runbooks/components/capabilities.md#operator-workflow). |
| Documentation structure and fitness checks | **Implemented** ([0021](docs/decisions/0021-documentation-structure-and-completion-evidence.md), Proposed; directed by the lead): docs split by purpose, a decision index with implementation status and rejected options, [invariant checks](docs/invariant-checks.md), `scripts/check-crate-edges.py` and `scripts/check-doc-links.py`, and the required checks in AGENTS.md. |
| Threads and prompt runs | **Slice 1 and [desktop viewer](docs/plans/completed/0016-thread-viewer.md) verified** ([0018](docs/decisions/0018-thread-centric-analytics.md), Accepted): every Wallace run is a prompt run of a thread and records its model, profile, and preamble digest; threads have append-only titles, labels, and profiles; `thread_list` and `thread_inspect` compute timelines and analytics in CPM; the desktop restores threads and groups views through their runs. [Thread controls](docs/plans/completed/0017-thread-controls.md) append title, label and profile changes through CPM. CLI and `serve` save immutable summary charts as human runs. [Context snapshots, replay and notes](docs/plans/active/0018-context-notes-temperament.md#thread-context-acceptance) verified with a real two-model replay on Smackstation. [Catalog isolation](docs/plans/completed/0020-claude-handoff.md#task-3-evidence) verified on Smackstation: Wallace's `dataset_catalog`, `view_catalog`, `query_save` and saved-query names cover only its thread's saved work, revisions and links stay shared, and operators still see everything. See the [runbook](docs/runbooks/components/threads.md#isolation). |
| Dataset queries and run inspection | **Implemented** for DuckDB revisions and Parquet saved results: `dataset_query` through the `QueryExecutor` registry in a sandbox with a parser-based guard; saved results, saved queries, and `result_page`; revisions and results joined through a recorded link (`link`, [0019](docs/decisions/0019-pinned-links-as-query-sources.md)); `run_list`/`run_inspect`; capability contracts in `tools/list` with the installed dialects; and a read-only observer path. See [0008](docs/decisions/0008-dataset-queries-and-capability-contracts.md), [0009](docs/decisions/0009-saved-results-and-query-executors.md), and the [runbook](docs/runbooks/components/queries.md). The desktop results view is not built. |
| Native Sact services | **Removed** under [0016](docs/decisions/0016-retire-external-sact-services.md) (Accepted 2026-12-23; removal directed through [plan 0019](docs/plans/completed/0019-gemini-handoff.md#task-5-evidence)). Registration, the adapter, protocol types, policy and MCP discovery are gone. `service_bindings` and `service_calls` stay, and old calls open through `inspect` and `run_inspect`. |
| `preference` crate and `preference-inspect` | **Implemented** as a library and an inspection binary over Parquet traces. Wallace can use it via an operator-supplied corpus and a human-set thread profile. See [0010](docs/decisions/0010-preference-crate.md) and the [runbook](docs/runbooks/components/preference.md). |
| Remote Wallace execution (`grundyoke serve` + remote Electron mode) | **Implemented** on loopback HTTP/SSE over SSH port forwarding with private `0600` bearer auth, process-supervised cancellation settlement, graceful drain, crash recovery, and remote Electron reconnection. See [0014](docs/decisions/0014-remote-wallace-execution.md) and [Remote Wallace execution](docs/runbooks/remote.md). On Smackstation `serve` runs as a systemd user unit that holds a sleep inhibitor during runs, and the launcher wakes the box over Wi-Fi ([0024](docs/decisions/0024-smackstation-service-and-wake.md), Accepted). `/health` reports `idle_seconds` for the host's idle-suspend timer ([0025](docs/decisions/0025-smackstation-power-policy.md), Accepted, an opt-in setup for a local Linux box, verified live). In remote mode the desktop wakes a sleeping host on demand, and the launcher restores the tunnel. |
| Temperament (behavioral parameters outside the model) | **Accepted, partially implemented** under [0015](docs/decisions/0015-temperament.md). Versioned TOML, choice receipts, policy-filtered sampling and entropy. [Fixture experiment](docs/experiments/E-0001-temperament.md) only. Labeled outcomes and model trials pending. |
| Decisions-first contribution process | **Proposed** in [0017](docs/decisions/0017-decisions-before-implementation.md): invariant 24, [CONTRIBUTING.md](CONTRIBUTING.md), AGENTS.md "Decisions first". |
| Broader runtime, recipes, persistent agent memory, and desktop integration | **Proposed** |
| Retained document text, search, and citations | **Reader and signed HTML/PDF extraction verified** under [0028](docs/decisions/0028-retained-document-retrieval.md). Citations resolve through CPM's existing component input and output receipts. Thread search, OCR, and desktop page opening are later slices. See [verification](docs/plans/active/0008-unstructured-retrieval.md#verification) and the [runbook](docs/runbooks/components/documents.md). |
| Cleanup of existing workflows | **§1–4 of [0029](docs/decisions/0029-stabilize-existing-workflows.md) implemented** through [plan 0024](docs/plans/active/0024-source-capabilities-leave.md#verification-2026-12-27). The live desktop demonstration is open. |
