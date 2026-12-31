# Archived decision records

History, not guidance. These records were replaced on 2026-12-30 and are kept verbatim apart from link paths. The [index](../README.md) lists what is in force. Originals are also in git at `851500a`.

| # | Title | Status when archived | Rules now in |
|---|---|---|---|
| [0002](0002-fec-indiv-slice.md) | Local FEC INDIV slice | Implemented | [0038](../0038-datasets-queries-and-results.md) |
| [0003](0003-vact-component-hosting.md) | Hosting signed Vact releases in Grundyoke | Proposed | [0037](../0037-capabilities-and-sources.md) |
| [0004](0004-external-components-and-services.md) | External components and services | Accepted | [0037](../0037-capabilities-and-sources.md) |
| [0005](0005-table-definitions-and-dataset-revisions.md) | Table definitions, append-only dataset revisions, and links | Proposed | [0038](../0038-datasets-queries-and-results.md) |
| [0006](0006-duckdb-dataset-storage.md) | Typed DuckDB dataset storage | Implemented | [0038](../0038-datasets-queries-and-results.md) |
| [0007](0007-electron-desktop.md) | Electron live desktop and recorded cancellation | Proposed | [0039](../0039-desktop-and-remote-execution.md) |
| [0008](0008-dataset-queries-and-capability-contracts.md) | Read-only dataset queries, run inspection, and capability contracts | Proposed | [0038](../0038-datasets-queries-and-results.md) |
| [0009](0009-saved-results-and-query-executors.md) | Saved results, saved queries, pluggable query executors, and Wallace's latitude | Proposed | [0038](../0038-datasets-queries-and-results.md) |
| [0011](0011-own-vact-release-format.md) | Grundyoke owns its copy of the Vact release and Sact service wire formats | Superseded by 0012 | [0037](../0037-capabilities-and-sources.md) |
| [0012](0012-capability-contract-in-grundyoke.md) | Grundyoke owns the capability contract; capability repositories hold capabilities only | Proposed | [0037](../0037-capabilities-and-sources.md) |
| [0013](0013-capability-registry.md) | Capability sources: a registry for connecting independent capability repositories | Proposed | [0037](../0037-capabilities-and-sources.md) |
| [0014](0014-remote-wallace-execution.md) | Remote Wallace execution (`grundyoke serve` and remote Electron transport) | Proposed | [0039](../0039-desktop-and-remote-execution.md) |
| [0016](0016-retire-external-sact-services.md) | Retire the external Sact service path | Accepted | [0037](../0037-capabilities-and-sources.md) |
| [0017](0017-decisions-before-implementation.md) | Decisions before implementation: how humans and agents contribute | Proposed | [0040](../0040-how-work-is-decided-and-documented.md) |
| [0021](0021-documentation-structure-and-completion-evidence.md) | Documentation structure, a navigable decision index, executable invariant checks, and completion evidence | Proposed | [0040](../0040-how-work-is-decided-and-documented.md) |
| [0022](0022-capability-sources-component-only.md) | Capability sources: component-only, trusted auto-approval, and key-bound component IDs | Accepted | [0037](../0037-capabilities-and-sources.md) |
| [0023](0023-hard-coding-review.md) | Hard-coding review under 0020: retire `fec_import`, configure ceilings, describe FEC datasets as data | Proposed | [0038](../0038-datasets-queries-and-results.md) |
| [0024](0024-smackstation-service-and-wake.md) | Run `serve` as a systemd user service, hold sleep during runs, and wake Smackstation over LAN | Accepted | [plan 0023](../../plans/backlog/0023-smackstation-power-policy.md) |
| [0025](0025-smackstation-power-policy.md) | Smackstation power policy: an opt-in sleep policy for a local Linux development box | Accepted | [plan 0023](../../plans/backlog/0023-smackstation-power-policy.md) |
| [0029](0029-stabilize-existing-workflows.md) | Stabilize existing workflows before adding capabilities | Proposed | no successor; built through [plan 0024](../../plans/active/0024-source-capabilities-leave.md) |
