# Architectural decision records

Significant architectural decisions are recorded here (invariant 19). Each record states the problem, the alternatives considered, the chosen approach, and its consequences.

## Conventions

- One file per decision: `NNNN-short-title.md`, numbered sequentially.
- Status is one of: **Proposed** (an agent's or human's recommendation, not yet approved), **Accepted** (approved by a human), **Superseded by NNNN**, or **Rejected**.
- Agents may write *Proposed* records. Only a human can make a decision *Accepted* (see AGENTS.md, "Human Authority").
- Architectural changes start here, before implementation ([0017](0017-decisions-before-implementation.md), invariant 24). See [CONTRIBUTING.md](../../CONTRIBUTING.md) for the threshold.
- Do not rewrite an accepted record to reflect a new direction. Write a new record that supersedes it.

## Template

```markdown
# NNNN — Title

- Status: Proposed | Accepted | Superseded by NNNN | Rejected
- Date: YYYY-MM-DD
- Decided by: (human name/role, or "pending")

## Context
What problem is being solved, and what forces apply.

## Decision
What was decided.

## Alternatives considered
What else was considered and why it was not chosen.

## Consequences
What becomes easier, what becomes harder, what follow-up is required.
```

## Index

| # | Title | Status |
|---|---|---|
| [0001](0001-repository-structure-and-crate-boundaries.md) | Repository structure and initial crate boundaries | Accepted (structure, with repository scope superseded by 0004), Proposed (scaffold details) |
| [0002](0002-fec-indiv-slice.md) | Local FEC INDIV slice | Implemented, not yet accepted |
| [0003](0003-vact-component-hosting.md) | Hosting signed Vact releases in Grundyoke | Proposed; its contract dependencies superseded by 0011 and 0012 |
| [0004](0004-external-components-and-services.md) | External components and services | Accepted (Sact part proposed to be superseded by 0016) |
| [0005](0005-table-definitions-and-dataset-revisions.md) | Table definitions, append-only dataset revisions, and links | Proposed |
| [0006](0006-duckdb-dataset-storage.md) | Typed DuckDB dataset storage and SQLite operational receipts | Implemented |
| [0007](0007-electron-desktop.md) | Electron live desktop and recorded cancellation | Proposed (the move to Electron directed by the human lead) |
| [0008](0008-dataset-queries-and-capability-contracts.md) | Read-only dataset queries, run inspection, and capability contracts | Proposed (the read-only observer path decided by the human lead); executor parts superseded by 0009 |
| [0009](0009-saved-results-and-query-executors.md) | Saved results, saved queries, pluggable query executors, and Wallace's latitude | Proposed (direction set by the human lead) |
| [0010](0010-preference-crate.md) | `preference`: tool-transition posteriors over grundy-sim Parquet traces | Proposed (direction set by the human lead's spec) |
| [0011](0011-own-vact-release-format.md) | Grundyoke owns its copy of the Vact release and Sact service wire formats | Superseded by 0012 |
| [0012](0012-capability-contract-in-grundyoke.md) | Grundyoke owns the capability contract; capability repositories hold capabilities only | Proposed (direction set by the human lead) |
| [0013](0013-capability-registry.md) | Capability sources: a registry for connecting independent capability repositories | Proposed (design only; open questions for the human lead) |
| [0014](0014-remote-wallace-execution.md) | Remote Wallace execution (`grundyoke serve` and remote Electron transport) | Proposed |
| [0015](0015-temperament.md) | Temperament: Wallace's behavioral parameters, held outside the model | Proposed |
| [0016](0016-retire-external-sact-services.md) | Retire the external Sact service path | Proposed (direction set by the human lead) |
| [0017](0017-decisions-before-implementation.md) | Decisions before implementation: how humans and agents contribute | Proposed (direction set by the human lead) |
| [0018](0018-thread-centric-analytics.md) | Threads: prompt runs, rolling context, a notepad, and isolation | Proposed (direction set by the human lead, revised 2026-12-23) |
| [0019](0019-pinned-links-as-query-sources.md) | Pinned links as query sources | Accepted |
| [0020](0020-transient-data-configurable-tools.md) | Transient data: configurable, reusable tools over hard-coding (invariant 25) | Accepted |
