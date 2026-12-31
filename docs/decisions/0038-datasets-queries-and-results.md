# 0038 — Datasets, queries and saved results

- Status: **Accepted** by the lead on 2026-12-30. A consolidation: it restates rules already in force and adds none. The records it replaces are in the [archive](archive/README.md).
- Date: 2026-12-30
- Decided by: the human lead, 2026-12-30. A development agent wrote the text.
- Subsystems: `cpm`, `sact`, `cruntime::analytical`, `crules`, `policies/`, `cmcp`
- Invariants: 04, 07, 08, 09, 12, 13, 14, 15, 16
- Builds on / supersedes: replaces 0002, 0005, 0006, 0008, 0009 and 0023. Linked sources are [0019](0019-pinned-links-as-query-sources.md). Provisional schemas are [0031](0031-wallace-defines-schemas.md), and generic publication is [0030](0030-source-capabilities-leave-grundyoke.md) §4; neither is built.

## Context
Six records described one data path as it grew. `fec_import`, which two of them describe, is removed.

## Decision

### Definitions, revisions and links
- A table definition is data, stored under the SHA-256 of its canonical JSON. Values are stored verbatim as text, and declared types are claims checked against every value.
- A proposal keeps the claim, the documented value and the measurement separate. "Validated" means every deterministic check passed; rejected checks are recorded too.
- Revisions are append-only and policy-gated. An identical publication returns the original receipt. SQLite triggers refuse changes to published records.
- Receipts live in SQLite and typed rows in one `datasets.duckdb` per state directory. A table is resolved only from a committed receipt. The state directory is backed up whole, with the writer stopped.
- A link is many-to-one to the right side's declared key, within one scope. It records match counts, a sample of misses and a digest that `table_join` can re-check.

### Queries
- `dataset_query` runs one SELECT over the relation `dataset`: one revision or saved result, optionally through a recorded link.
- DuckDB runs it in a private sandbox: read-only attach, no external access, locked configuration, 1 GB, 4 threads, no spill directory.
- A guard walks DuckDB's own parse tree and refuses unknown node types, qualified names, functions that name files or tables, `DESCRIBE`, `SUMMARIZE`, time travel and PIVOT.
- Limits: 1000 rows, 120 s, 16 KiB of SQL, 32 KiB of response. A refusal is `denied`; an error or a limit is `failed` with a stable code.
- Dialects come from an executor registry, and `local-queries.star` allowlists them.

### Saved results and queries
- A saved result keeps every row as content-addressed Parquet with its lineage and coverage note. Over 5,000,000 rows or 512 MiB it fails and keeps nothing.
- A result can be queried and paged like a revision. Its preview is 10 rows. Results are never deleted.
- A saved query comes from a completed attempt and is versioned append-only.
- [0034](0034-gaps-found-dogfooding.md) D2 and D3 change how coverage and views are reported.

### Inspection
- `run_list` and `run_inspect` are recorded tools that report only what receipts say.
- `grundyoke runs`, `inspect` and `mcp --read-only` read without the writer lock.
- Every tool declares a contract in `sact`, published in its MCP metadata.

## Alternatives
Rejected options are in the [index](README.md#rejected-and-removed). Why DuckDB was chosen over Postgres, ClickHouse or SQLite rows was never recorded.

## Consequences
Not built or still open:
- **Limits as operator configuration** (0023 §2). Directed for review and never built: the ceilings are still constants.
- Retention or expiry of saved results.
- A second recorded run while another is live.
- Parameterized saved queries.
- Composite keys, other date layouts, and quarantine of malformed rows.
- Publication holds CPM's lock for the whole import; so do some long built-ins.
- Full-cycle performance ([plan 0006](../plans/backlog/0006-full-cycle-donor-ranking.md)).

Checks are unchanged: see [invariant checks](../invariant-checks.md).
