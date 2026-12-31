# 0009 — Saved results, saved queries, pluggable query executors, and Wallace's latitude

- Status: Proposed. Its direction was set by the human lead on 2026-12-13: keep large results instead of discarding them, add saved queries and results, implement the query executor trait, and let Wallace choose how to query while hard-coding only what audit and safety need. The mechanisms below are the development agent's recommendation.
- Date: 2026-12-13
- Decided by: pending (direction: human lead)
- Builds on [0008](0008-dataset-queries-and-capability-contracts.md), and supersedes its deferral of an executor trait and its fixed `QueryDialect` enum. Work item: [0009](../../plans/completed/0009-saved-results-and-query-executors.md). Runbook: [Dataset queries and run inspection](../../runbooks/components/queries.md).

## Context

0008 bounded every query response, to 1000 rows and 256 KiB. That kept results out of a model's context, but anything past the bound was lost. A human who wanted to go through a large result could not, and a follow-up question had to recompute it.

The query vocabulary was also closed. Dialects were a `sact` enum, and the guard refused some harmless DuckDB grammar: casts to `DECIMAL(p,s)`, UNPIVOT, and `unnest` in `FROM`. Wallace's preamble prescribed the exact ranking statement.

The human lead's direction is that the project's ethos is a capable Wallace with good tooling. Audit and safety boundaries are hard-coded. How Wallace works is not.

## Decision

### Saved results

- **Saving.** `dataset_query {save: true}` keeps every row of the result as Parquet. The DuckDB executor writes it with `COPY (SELECT * FROM (<checked statement>) LIMIT <bound+1>) TO <one allowed path>`. The wrapped text is checked by the guard again, and `allowed_paths` names only that file, so external access stays disabled for everything else.
- **Retention.** CPM streams the file into the content-addressed artifact store (BLAKE3), outside any SQLite transaction. One short transaction then records the `artifacts` row and an append-only `query_results` row: digest, rows, bytes, columns, dialect, SQL and its SHA-256, the source revision or source result, coverage, and label.
- **Bounds.** A result over 5,000,000 rows or 512 MiB fails with code `too_large`, and nothing is kept. A truncated result never poses as complete.
- **Coverage.** A result records its source's coverage note ("all 2,647 rows of a query over first 50,000 rows … a prefix sample, not the complete cycle"). That note follows any query of the result and any result saved from it.
- **A result is a source.** `dataset_query {result}` reads a result as the relation `dataset`, through `read_parquet` in the same sandbox. `result_page` returns rows in saved order without SQL.
- **The observer.** `grundyoke mcp --read-only` serves `dataset_catalog` and `result_page` as well as the run tools, so a desktop can list and page results while Wallace holds the writer lock.

### Bounded views

- **Response size.** A response's rows are capped at 32 KiB of JSON, down from 256 KiB, because a model with a small context window reads them. A response that hits the cap says `truncated: max_result_bytes`.
- **Previews.** A saved result's response defaults to a 10-row preview.
- **Paging.** `result_page` returns `next_offset`.
- **The full data** stays in the saved result, for the human, for later queries, and for paging.

### Saved queries

- **Saving.** `query_save {attempt, name, description}` records the statement and dialect of a *completed* `dataset_query` attempt, linked to that attempt and to the attempt that saved it. A saved query is therefore a statement that has actually run.
- **Versions.** Saving a name again adds a version (`saved_queries` is append-only).
- **Rerunning.** `dataset_query {saved_query: name}` runs the latest version against any revision or result. The receipt pins the saved query's ID, name, and version.

### The query executor trait

- **The trait.** `cruntime::analytical::query::QueryExecutor` has `descriptor() -> DialectDescriptor` and `run(&Request) -> Result<Output, Failure>`.
  - A `Request` carries the state directory, the authorized `Source` (a revision's table or a result's Parquet file), the relation name, the statement, the `Limits`, and an optional save path.
  - The executor alone confines the statement to the source, enforces the limits, stops at the deadline, keeps values exact, and saves within bounds or leaves no file.
- **The descriptor.** `sact::DialectDescriptor` (name, language, the storage it reads, a grammar summary) replaces the `QueryDialect` enum. Dialects are strings that the registry advertises.
- **The registry.** `query::installed()` is the registry for this build. Today it holds only `DuckDb` (`analytical/duckdb_executor.rs`).
  - `dataset_catalog` lists every descriptor.
  - `cpm::contract()` fills the `dataset_query` contract's `syntax.dialects` from the registry.
  - Admission looks up the requested dialect, rejects one that is not installed (naming those that are), and checks that the executor reads the source's storage.
- **Policy.** `policies/local-queries.star` still allowlists dialects, so installing an executor does not authorize it. The policy facts gained `source_kind` and `saves_result`.

### Wallace's latitude

- **The guard admits DuckDB's whole query grammar** wherever the grammar cannot reach outside the source:
  - type parameters (`*_TYPE_INFO`) and UNPIVOT;
  - the pure table functions `unnest`, `generate_series`, and `range`, whose arguments are still checked;
  - everything it admitted before.
- **What it still refuses:** table functions that name files or tables by string (`read_*`, `query`, `duckdb_*`), qualified names, `DESCRIBE`/`SUMMARIZE`, time travel, and unknown node types.
- **PIVOT.** DuckDB cannot serialize the PIVOT statement, so it is refused. The error names conditional aggregation as the alternative.
- **The preamble** keeps facts and honesty obligations: check the catalog first, report values exactly, state coverage, say what rows are grouped by and what numbers measure, and that a NAME is a name string. It no longer prescribes any statement. It tells Wallace that it chooses the dialect and statement, when to save, and that errors explain how to adjust.
- **Feedback over procedure.** Where small models stumbled, the fix went into the tools: a smaller preview with `save`, an error that says `max_rows` never limits a save, and column names listed with each source in the catalog.

## Alternatives considered

- **Raise the response bound instead of saving.** Rejected. A model's context window is the real limit, and a larger response degraded a 9B model's answers further (see the work item's verification).
- **An external object store (MinIO or S3) for results.** Deferred. The artifact store is already keyed by digest. A second backing can sit behind the same digests later without changing tools, and adding a service now would need its own justification (invariant 04).
- **Save results as DuckDB tables in `datasets.duckdb`.** Rejected. It would mix derived data into the publication store and its write lock. Parquet is immutable, portable, typed (decimals exact), and readable by any dialect that reads Parquet.
- **Silently truncate an oversized saved result.** Rejected. It would pose as complete. The bound fails, so the caller filters or aggregates instead.
- **Regenerate canonical SQL (`json_deserialize_sql`) for the COPY.** Considered. It works on DuckDB 1.5.3 but can rewrite what the caller wrote. Wrapping the original text and re-checking the wrapped statement keeps the caller's exact statement.
- **Keep `QueryDialect` as an enum.** Rejected. Every new dialect would then change `sact` and every match. A descriptor is data, so the registry is the one place a dialect is added.
- **Saved queries as free text without a source attempt.** Rejected. Linking to a completed attempt records that the statement ran, and where.

## Consequences

- Wallace and the human can work in a curated set of results. Every result and query is reproducible from receipts, and lineage is recorded.
- The Electron app can browse results through the observer path (`dataset_catalog`, `result_page`) without blocking Wallace. Building that view is next.
- **The executor's guarantees are now a trait contract.** A second executor must meet them. Its tests should copy the allowed and refused statement tables and the save tests.
- **Retained results are never deleted.** Retention or expiry is open for the human lead. Content addressing deduplicates identical results.
- **Small writes outside a record.** A result over the row bound writes up to *bound + 1* rows to disk before failing, and the temporary file is deleted. A saved file retained for an attempt that was cancelled meanwhile stays in the store with no result row.
- **Variance with a local 9B model** (qwen3.5:9b) remains. With the prescribed SQL gone, rankings choose their own measures, for example counts without sums. When asked to "save every contribution", 4 of 7 runs saved the individual contributions and 3 saved per-state summaries, while all 7 answered the question correctly.
- **Open:**
  - Binding more than one source in one statement, for example joining a result back to its revision.
  - Parameterized saved queries.
  - The results view and graph in the desktop.
  - Retention.
