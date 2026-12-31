# 0008 — Read-only dataset queries, run inspection, and capability contracts

- Status: Proposed. The second-caller design (a read-only observer path) was decided by the human lead on 2026-12-13. The rest is the development agent's recommendation.
- Date: 2026-12-13
- Decided by: pending (second-caller path: human lead)
- Work item: [0007](../../plans/completed/0007-query-and-run-inspection.md). Runbook: [Dataset queries and run inspection](../../runbooks/components/queries.md).
- Partly superseded by [0009](0009-saved-results-and-query-executors.md) (2026-12-13). The `QueryDialect` enum and the deferred executor trait became `DialectDescriptor` and `QueryExecutor`. The 256 KiB response bound became 32 KiB plus saved results. The guard admits more of DuckDB's grammar. The Wallace preamble no longer prescribes a statement. The rest stands.

## Context

Two questions asked through the desktop showed gaps that tools would have to fill.

- **"Which contributor names appear most often in the 2026 sample?"** A 50,000-row 2026 INDIV revision was already published in DuckDB, but no tool could aggregate it. Wallace could only download the archive again, profile it, and rank rows itself. That is slow, does not reproduce, and says nothing about coverage.
- **"What did Wallace do in run 13?"** Runs and attempts were durable in SQLite, but only `grundyoke inspect` could read them, and Wallace had no access to them. A second caller also could not watch a live run through MCP, because every `grundyoke` command that serves tools takes the state directory's single writer lock.

The handoff also asked that capabilities declare what they accept, which syntax and dialect they speak, and which IDs and evidence references they return. A future SQL backend, or a retrieval capability served by a Sact service, should then plug in through the same declaration rather than with prompt text.

Forces:

- **Invariant 13.** Authority is enforced outside Wallace. A query must not be able to reach anything except the revision it names, whatever SQL the model writes.
- **CPM owns receipts.** Its SQLite transactions must stay short, as they do for component calls in [0003](0003-vact-component-hosting.md).
- **Storage.** DuckDB is the analytical store ([0006](0006-duckdb-dataset-storage.md)), and its SQL dialect is the one available.
- **Scope.** The handoff ruled out a SQL parser of Grundyoke's own and any new services.

## Decision

### 1. `dataset_query`: one revision, one SELECT, run by DuckDB in a sandbox

- **Arguments.** A caller names a revision ID and one SQL statement. It may also give a dialect (`duckdb`, the default), a row cap (at most 1000), and a timeout (at most 120 s).
- **Stable relation.** The statement reads the relation `dataset`, whatever the physical table is called (`fec_individual_contributions_r1`). The columns `dataset_catalog {"revision": N}` documents are the columns the statement sees.
- **Admission.** CPM admits the call in one short SQLite transaction:
  - It resolves the revision from its own records.
  - It evaluates `policies/local-queries.star` on facts it resolved itself: actor, effect, revision status, storage engine, and dialect.
  - It records a queued attempt whose arguments are pinned: the SQL and its SHA-256, the dialect, the relation, the full revision receipt with its source digest, the coverage note, and the limits.
  - It then takes an execution slot from the shared runtime host and marks the attempt running in a second short transaction.
- **Execution.** `cruntime::analytical::query::run` executes on a blocking thread with no CPM lock held:
  1. It opens a private in-memory DuckDB with extension autoloading off, a memory limit (1 GB), a thread limit (4), and no temporary directory, so a query that outgrows memory fails rather than spilling.
  2. It attaches `datasets.duckdb` `READ_ONLY` under a catalog that is not on the search path, and creates the temporary view `dataset` over the revision's table.
  3. It sets `enable_external_access = false`, then `lock_configuration = true`. From then on the statement cannot read files, use COPY, install or load extensions, attach other databases, or change any setting.
  4. DuckDB's own parser (`json_serialize_sql`) produces the statement tree, and a guard walks it (`analytical/guard.rs`). The guard requires exactly one SELECT. Every table reference must be unqualified and name `dataset` or a CTE in scope at that point. It refuses table functions, `DESCRIBE`/`SUMMARIZE`, and time travel. It refuses any node type it does not recognize.
  5. A watchdog thread interrupts the connection at the deadline. Rows and result bytes (256 KiB) are capped as they are formatted.
  6. DECIMAL, BIGINT beyond JSON precision, dates, and timestamps are returned as DuckDB's text rendering. Amounts stay exact, for example `"-3351.00"`.
- **Completion.** One short transaction completes the attempt. A guard refusal is recorded as `denied`. A SQL error, timeout, memory exhaustion, or busy storage is recorded as `failed` with a stable `code`. A success is recorded as `completed` with the columns, rows, truncation reason, engine version, and elapsed time.
- **Publication.** A process-wide reader/writer lock (`analytical::STORAGE`) keeps a query in this process from reading `datasets.duckdb` while a publication in the same process writes it. A query waits for the lock only until its own deadline.

### 2. Run inspection is part of CPM, plus a read-only observer path

- **`run_list` and `run_inspect`.** These are ordinary recorded tools with the new `read_records` effect, which `local-fec.star` allows.
  - `run_list` filters by typed status and actor, and pages with `before` and `limit` (at most 50).
  - `run_inspect` pages attempts (at most 100 per call). Each attempt has a clipped summary: its tool, status, timestamps, error, arguments, and the references its contract says it returns.
  - The answer includes a `recorded_state` sentence built only from receipts, such as "attempt 51 (run_inspect) is recorded as running since … and has no recorded outcome yet". It never infers progress.
  - CPM owns the SQL (`cpm/src/runs.rs`). The tools take only typed filters.
- **The observer path (the human lead's decision).** `grundyoke runs`, `grundyoke inspect`, and `grundyoke mcp --read-only` open SQLite read-only. They take no writer lock and record no run, so they work while another process holds the lock. `grundyoke mcp --read-only` serves only the two run tools.
- **Unchanged.** The writer lock and startup recovery are untouched. A second *recorded* Wallace run still cannot start while one is live; see the open decision below.

### 3. Capability contracts in `sact`

`sact::CapabilityContract` is a plain data declaration for every tool. It covers:

- The tool's name, effect, whether it is read-only, and how it executes: native, a hosted component, or a registered service.
- The kinds of target it **accepts** (`dataset_revision`, `retained_archive`, `artifact`, `run`, and so on), each with the argument that carries it. For artifacts it also gives the source tool and the Sact contracts accepted.
- Its **syntax**, when it takes a statement: the argument, the language, the dialects, the relation, and the statement form.
- The **references it returns**, as a typed reference kind plus a JSON pointer into its output. `*` matches every array element.

`cmcp` publishes the contract in each tool's `_meta["grundyoke/contract"]` and sets the MCP read-only hint. `run_inspect` uses the same contracts to pull IDs and digests out of any attempt's output. A registered component or service gets a contract derived from its signed descriptor or its service binding, with `execution` set to `component` or `service` and its returns set to the attempt ID and the input and output digests.

A query backend is a `sact::QueryDialect` variant with an executor in `cruntime` (see the runbook). Every contract that lists dialects then advertises it, and the policy's dialect allowlist decides whether it may run.

## Alternatives considered

- **A hand-written SQL parser or a SQL allowlist (sqlparser-rs).** Rejected. A second parser can disagree with DuckDB about what a statement means, and that gap is where confinement would fail. The guard reads DuckDB's own tree for the exact statement it will run.
- **Catalog isolation alone (only the view visible), without a guard.** Rejected after testing on DuckDB 1.5.3. Without a guard, `grundyoke_source.other_table`, `information_schema`, `sqlite_master`, and the `query()` table function can each reach other tables. With the guard alone, a gap in the walk would expose them. Both layers are kept.
- **Copy the revision into a scratch database per query.** Rejected. This costs seconds and disk for large revisions and adds nothing over a read-only attachment with a locked configuration.
- **Reuse the writer's DuckDB connection.** Rejected. Its configuration is not locked, and external access is needed for publishing.
- **Return amounts as JSON numbers.** Rejected. Floats lose exactness and FEC amounts are DECIMAL. Text keeps the exact value that the receipt digests.
- **A `QueryExecutor` trait object registry.** Deferred. With one dialect, an enum plus a `match` in CPM is simpler and keeps dispatch visible. A trait becomes worth it when a backend lives outside `cruntime`.
- **Allow concurrent recorded runs now.** Not chosen by the human lead. It needs per-run liveness in startup recovery instead of marking every `running` run interrupted.

## Consequences

- Wallace answers sample questions in seconds without new downloads. The receipt pins the SQL, the revision receipt, the source digest, the coverage, and the limits, so the exact answer can be recomputed.
- A newer DuckDB may refuse a statement it could run (fail closed on unknown node types). The fix is to add the node type to the guard with a test, after confirming it cannot carry a table reference.
- **Known limits:**
  - The interrupt is checked between DuckDB work units, so a timeout can land late on a single long step. The unit test uses a join that interrupts promptly.
  - `query_arrow` materializes the whole result before the row cap applies. The 1 GB memory limit bounds this.
  - Re-attaching the same file is still possible after the configuration lock. The guard refuses ATTACH, and it would only give read access to the same file.
  - Publications from another process are not coordinated by `STORAGE`. DuckDB's own file locking then makes the query fail with `storage_busy` or a DuckDB error rather than read a partial table.
- `fec_download` now says it always fetches again, and the Wallace preamble checks the catalog first. Neither stops a model that ignores the description; nothing in policy forbids a redundant download.
- **Open decision for the human lead:** allow a second *recorded* run (for example a read-only Wallace question) while another run is live. That needs per-run liveness, such as a lock per run or a heartbeat, so that startup recovery marks only dead runs interrupted.
- **Open question:** where registered capability contracts are persisted (ARCHITECTURE §10.4) is narrowed but not settled. Built-in contracts are code in `sact`. Registered ones are derived from the stored release or binding at startup and are not stored separately.
