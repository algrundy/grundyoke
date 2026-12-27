# 0006 — Full-cycle donor ranking

- Status **backlog**, proposed 2026-12-12 by the development agent at the human lead's request. No owner.

## Objective

Answer "who are the top individual donors in a cycle?" from a **complete** INDIV snapshot. Use a deterministic DuckDB aggregation whose receipt pins the revision and states its coverage.

## Context

On 2026-12-12 a desktop question asked for the top 10 individual donors in the 2026 cycle. This is run 2 in the local `.grundyoke` state. Wallace did the following:

- Retained the 2.7 GB `indiv26.zip` archive.
- Called the legacy `fec_import` twice. Both calls failed because the legacy INDIV parser component (`target/fec-indiv.component.wasm`) was not built.
- Validated a definition on the second proposal.
- Published a 50,000-row prefix (revision 1, coverage `prefix`).

A ranking from a prefix is not a ranking of the cycle. No tool aggregates a revision, so the model would have to rank rows itself.

## Update 2026-12-13: what 0007 already provides

Work item [0007](../completed/0007-query-and-run-inspection.md) added `dataset_query`, a read-only DuckDB SELECT over one pinned revision. It ranks the 50,000-row sample by reported contributor name, with record counts and exact reported sums, and labels the coverage. Its receipt records the SQL, revision, coverage, and source digest ([runbook](../../runbooks/components/queries.md)). A dedicated aggregation tool is therefore no longer needed. Still open here:

- Publishing and benchmarking a complete revision.
- Whether a ranking over a `prefix` revision should be refused rather than labelled.
- Source lines per group.
- The question of donor identity.

## Proposed scope

- Publish a complete INDIV snapshot for a modern cycle under the existing full-import grant. Measure load time, disk size, and peak memory. This is also the benchmark open in [0004](../completed/0004-fec-committee-history.md).
- ~~Add a read-only aggregation tool.~~ Superseded by `dataset_query` (0007). What remains: return source lines for a group's contributing rows. Original text: It groups a pinned revision by documented fields (for example `NAME`, `ZIP_CODE`), sums `TRANSACTION_AMT`, and returns the top N. The receipt records the revision ID, coverage, the query, and source lines for each group's contributing rows.
- Refuse an unqualified ranking over a `prefix` revision, or state the coverage explicitly.
- Decide with the human how to treat donor identity. FEC names are not unique people, so a ranking by name and ZIP is a ranking of name strings.

## Open questions

- *Settled 2026-12-27: `fec_import` was removed ([plan 0024](../active/0024-source-capabilities-leave.md)).* Whether `fec_import` should stay visible to Wallace while its component is not built. The 0003 cutover would remove it. Since 0007, the Wallace preamble calls it a legacy demo path that must not be used to answer questions, but the tool is still listed. In run 13, before 0007, Wallace downloaded the archive again and called `fec_import`, although revision 1 was already published.
