# 0009 — Saved results, saved queries, and pluggable query executors

- Status: **completed 2026-12-24** (closed at the lead's direction; active since 2026-12-13). Verified below through `tests/dataset-query/mcp_client.py` (32/32) and Wallace trials on `qwen3.5:9b`. Several items listed as out of scope or unverified were built later: saved charts and graphs in Electron's Views pane ([plan 0010](../active/0010-wallace-investigation-views.md#verification), extended with thread grouping and summary snapshots in [plan 0016](0016-thread-viewer.md#verification); a general tabular results browser remains unbuilt), joining a source to a reference revision through a recorded link ([decision 0019](../../decisions/0019-pinned-links-as-query-sources.md), Accepted, verified in [plan 0010](../active/0010-wallace-investigation-views.md#pinned-links-decision-0019-2026-12-23)), and per-thread catalog isolation for Wallace's saved results and queries under accepted [decision 0018](../../decisions/0018-thread-centric-analytics.md) ([plan 0020](../active/0020-claude-handoff.md#task-3-evidence)). Source-specific preamble wording was removed under [decision 0020](0020-transient-data-configurable-tools.md) ([plan 0019](../active/0019-gemini-handoff.md#task-4-evidence)), and configurable query/save ceilings are proposed in [decision 0023](../../decisions/0023-hard-coding-review.md). Open query-executor, retention, and full-scale save limits moved to the [queries runbook](../../runbooks/components/queries.md#failure-modes-and-known-limits).
- Owner: development agent (Claude Code), directed by the human lead.
- Follows [0007](0007-query-and-run-inspection.md). Decision record: [0009](../../decisions/0009-saved-results-and-query-executors.md) (Proposed). Runbook: [Dataset queries and run inspection](../../runbooks/components/queries.md).

## Objective

Large query results stop being thrown away, and Wallace chooses how to query.

1. **Saved results.** With `save`, a `dataset_query` result is written in full to Parquet, retained by digest in the artifact store, and recorded as a numbered result with its lineage. What Wallace sees stays bounded: the row count, the columns, the digest, and the first rows. Saved results are bounded, and a result over the bound fails cleanly; nothing spills into the model's context.
2. **Query over saved results.** `dataset_query` reads a saved result as the relation `dataset`, just as it reads a revision, so Wallace and the human can narrow a big result without rerunning it. Coverage carries through, so a result derived from a prefix revision says so.
3. **Paging.** `result_page` returns a stable page of a saved result without SQL. It is served on the recorded path and on the read-only observer, so the desktop can page while Wallace works. The observer also serves `dataset_catalog`, so a client can list results without the writer lock.
4. **Saved queries.** `query_save` names the SQL of a completed `dataset_query` attempt, as append-only versions linked to the attempt that ran it. `dataset_query {saved_query}` reruns it against any revision or result.
5. **Query executor trait.** `cruntime::analytical::QueryExecutor` defines the boundary for a query language: a descriptor (dialect name, the storage it reads, a grammar summary) and `run`. CPM holds a registry of executors. Dialects become strings advertised from the registry in `dataset_catalog` and in the tool contract, so Wallace picks among what is installed. Policy still allowlists dialects, for audit.
6. **Wallace's latitude.** The human lead directed this on 2026-12-13: hard-code audit and safety boundaries, not how Wallace works. Accordingly:
   - **Guard.** It is widened to DuckDB's SELECT grammar wherever that grammar cannot reach outside the authorized data. It newly admits casts with type parameters (DECIMAL, LIST, STRUCT), UNPIVOT, and the pure table functions `unnest`, `generate_series`, and `range`. Refusals say what to use instead.
   - **Preamble.** It drops the prescribed SQL statement and keeps only facts and honesty obligations: coverage, exact values, and what a grouping means.

## Scope

| Crate | Change |
| --- | --- |
| `sact` | A `DialectDescriptor` replaces the `QueryDialect` enum. `DatasetQueryArgs` gains `result`, `saved_query`, `save`, and `label`. New `QuerySaveArgs` and `ResultPageArgs`, the `query_save` and `result_page` capabilities, result and saved-query target and reference kinds, and saved-result bounds. |
| `crules` + `local-queries.star` | The query facts gain `source_kind` (revision or result) and `saves_result`. |
| `cruntime::analytical` | The `QueryExecutor` trait and `Executors` registry. The DuckDB executor reads a table or a Parquet source, optionally saves the full result to one allowed Parquet path, and pages a saved result. Guard widening. |
| `cpm` | `query_results` and `saved_queries` tables (append-only). Admission resolves a revision or result source and a saved query. Retention of the Parquet file into the artifact store happens outside SQLite transactions. Also `query_save`, `result_page`, catalog lists and result detail, and contracts with registry dialects. |
| `cmcp`, `grundyoke` | Routing, and the observer serving `result_page` and `dataset_catalog`. |
| `wallace` | Preamble rewrite (see 6). |
| Tests and docs | Unit tests, extensions to `tests/dataset-query/mcp_client.py`, Wallace runs on state copies, decision 0009, and runbook and ARCHITECTURE updates. |

Out of scope:

- **The Electron results view and the graph.** Both come next. `ui/desktop/` has someone else's uncommitted work, and this slice gives the UI what it needs through the observer.
- **Object storage backends.** Artifacts stay local and keyed by digest.
- **Deleting or expiring results.** Retention is open for the human lead.
- **Queries binding more than one source at once,** for example joining a result back to its revision. This is the natural next step for latitude.

## Decisions

- Directed by the human lead (2026-12-13): saved results and saved queries; implement the executor trait; give Wallace latitude over grammar, and hard-code only for audit.
- Proposed in decision 0009:
  - Parquet in the content-addressed artifact store.
  - A result over its bound fails, and is not silently truncated.
  - A saved query records the SQL of an attempt that actually ran.
  - Results keep the coverage of their source.

## Progress

Implemented on 2026-12-13. It awaits human review: decision 0009 is Proposed, and nothing is committed.

- **`sact`:**
  - `DialectDescriptor` replaces `QueryDialect`.
  - `DatasetQueryArgs` gained `result`, `saved_query`, `save`, and `label`, and its `revision` and `sql` are now optional.
  - New `QuerySaveArgs`, `ResultPageArgs`, and the capabilities `query_save` and `result_page`.
  - New target kinds `query_result`, `saved_query`, and `attempt`; new reference kinds `result_id` and `saved_query_id`.
  - `CapabilityContract::advertise`.
  - `OBSERVE` now includes `dataset_catalog` and `result_page`.
- **`crules`:** the query policy facts gained `source_kind` and `saves_result`.
- **`cruntime::analytical`:**
  - `query.rs` holds the `QueryExecutor` trait, `Executors`, `installed()`, `Source`, `Request`, `Limits` (with saved bounds), and `page`.
  - `duckdb_executor.rs` holds the DuckDB executor: Parquet sources, saving through one allowed path, and paging.
  - The guard admits type info, UNPIVOT, and pure table functions, and names alternatives when it refuses.
  - The response byte bound is now 32 KiB.
- **`cpm`:**
  - New tables `query_results` and `saved_queries`, both append-only.
  - `queries.rs` handles admission over revision and result sources, saved queries, and the registry; it retains saved files outside transactions.
  - `results.rs` handles saved results, paging, saved queries, and catalog lists with column names and dialects.
  - `cpm::contract`.
- **`cmcp`:** contracts advertise the installed dialects, and the observer serves the catalog and `result_page`.
- **`wallace`:** the preamble now holds facts and obligations only.
- **Tests:** cruntime executor tests for grammar, refusals, saves, ordering, bounds, and Parquet sources. `tests/dataset-query/mcp_client.py` now has 32 checks.
- **Docs:** [decision 0009](../../decisions/0009-saved-results-and-query-executors.md), the rewritten [runbook](../../runbooks/components/queries.md), and ARCHITECTURE, README, tests/README, the decision index, and the 0008 and 0007 cross-links.

## Verification

All of this was run on 2026-12-13 against copies of the local `.grundyoke` state, never the original.

**Build and unit tests.** `cargo fmt --check`, `cargo clippy --workspace --all-targets -D warnings`, and `cargo test --workspace` pass: cpm 9, cruntime 14 (7 of them executor tests), sact 5, crules 3. `cargo doc --workspace` has one warning, in `grundyoke/src/main.rs`, which predates this work.

**DuckDB behaviour this design relies on**, probed on 1.5.3 before building:

- After `enable_external_access = false` and `lock_configuration = true`, `allowed_paths` lets COPY write exactly the allowed file, and refuses other paths and `/etc/passwd`.
- A view over an allowed Parquet file reads after the lock.
- Parquet keeps `DECIMAL(12,2)`, and `read_parquet` works with extension autoloading off.
- Casts carry `*_TYPE_INFO` nodes, UNPIVOT is a `PIVOT` node, and `unnest`, `generate_series`, and `range` are `TABLE_FUNCTION` nodes with a function name. The PIVOT statement cannot be serialized.
- Order is preserved through `SELECT * FROM (… ORDER BY …) LIMIT n` (unit test).

**MCP without a model** (`tests/dataset-query/mcp_client.py`, 32 of 32 checks passed):

- The installed dialect and its grammar are advertised in the catalog and the contract. An uninstalled dialect fails and names the installed ones.
- The widened grammar runs: a DECIMAL cast, `unnest` in FROM, UNPIVOT, QUALIFY, and FILTER. PIVOT is refused, and the error suggests FILTER.
- `read_parquet` and `query()` are refused along with the eight earlier refusals, and all are recorded as `denied`.
- The 2,647 contributions of $500 or more were saved as a 29,076-byte Parquet artifact (`PAR1` header, and the size matches the record) in 12 ms, with a 5-row preview.
- A query over that result equals the same filter applied to the revision, and carries "saved result 1: … a prefix sample". A result saved from it records `source_result`.
- `result_page` pages in saved order with `next_offset`.
- A 5,050,000-row save failed with `too_large` in 42 ms. It left no result row and no `.tmp` file.
- `query_save` refuses a denied attempt. A saved query reruns against the revision, a second save is version 2, and the catalog lists both results and the saved query.
- During a 6 s query, the observer paged the saved result, listed the catalog, and inspected the run; reads took 2–6 ms.
- All earlier checks still pass: the 1 s timeout (1.004 s), the memory limit, live inspection, and no open write transaction.

**Wallace** (`grundyoke wallace --model qwen3.5:9b`, the command the desktop runs; each run on a fresh copy):

- **"Which contributor names appear most often in the published 2026 sample?"** (2 runs on the latitude preamble). Both answered from revision 1 with no download, stated the prefix coverage, and described NAME as a name string. Both chose record counts only. One listed 10 names and the other 20. With the statement no longer prescribed, neither added reported sums.
- **"Save every contribution of $1,000 or more … then tell me which states those contributions come from most."** This question drove three tool fixes:

  | Round | Tool state | Runs | Outcome |
  | --- | --- | --- | --- |
  | 1 | As first built | 2 | 1 good. In the other, Wallace bounded the save with `LIMIT 1000` (taking `max_rows` to limit saves), read a 1,000-row preview, and never answered the question. |
  | 2 | Save preview defaults to 10 rows; clearer `max_rows` description | 3 | 1 good. One ended with no report after a 1,000-row `result_page`. One read a 1,000-row preview and described the JSON instead of answering. Cause: 256 KiB responses overflow a 9B model's context. |
  | 3 | Responses capped at 32 KiB; the `max_rows` error says it never limits a save | 4 | All 4 answered correctly: CA 217, NY 174, FL 147, … with coverage. 2 saved all 1,600 contributions and queried the saved result. 2 saved only per-state summaries; one of those said it had saved "the contributions", which overstates what it kept. One run spent 8 calls guessing column names. |
  | 4 | Column names listed with each source in the catalog | 3 | All 3 answered correctly with no column-guessing errors. 2 saved all 1,600 contributions; 1 saved the top-20 states. |

  Since round 3: 7 of 7 answered correctly, and 4 of 7 saved the individual contributions as asked. Self-correction from explicit errors was seen repeatedly: invented arguments (`query_save`, `revisions`, `result: ""`) and wrong column names, each followed by a corrected call.
- **"What did Wallace do in run 14?"** (3 runs, asked after the save question): all 3 used one `run_inspect` call. They listed the attempts in order, including failed attempts with their errors, the saved result IDs and row counts, and the archive digest, all matching the receipts.

**Not verified:**

- **The desktop.** No results view or graph exists yet, and the Electron window was not exercised. The observer path it would use was.
- **Other executors.** Only one is installed. The trait's guarantees are exercised through DuckDB alone.
- **A full-size save.** Real 512 MiB or 5,000,000-row saves were not run. The bound was tested by row count at small width.
- **Concurrency.** Cancellation during a save, and a publication from another process during a Parquet read, were not tested.
- **Other models.** Only qwen3.5:9b was run, and the run counts above are small.
- **Retention.** No deletion or expiry exists.
