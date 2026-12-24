# 0007 — Query published data and inspect runs

- Status: **completed 2026-12-24** (closed at the lead's direction; active since 2026-12-13). Verified below through `tests/dataset-query/mcp_client.py` and Wallace runs. Partly superseded by [plan 0009](0009-saved-results-and-query-executors.md) ([decision 0009](../../decisions/0009-saved-results-and-query-executors.md)), which replaced `QueryDialect` with `DialectDescriptor` and the `QueryExecutor` registry, lowered the response bound from 256 KiB to 32 KiB with saved Parquet results, widened the DuckDB guard, added `dataset_catalog` and `result_page` to the read-only observer, and removed the prescribed ranking statement from the Wallace preamble. Later extended by accepted [decision 0019](../../decisions/0019-pinned-links-as-query-sources.md) (pinned-link joins in `dataset_query`, verified in [plan 0010](../active/0010-wallace-investigation-views.md#pinned-links-decision-0019-2026-12-23)); source-specific preamble wording was removed under [decision 0020](0020-transient-data-configurable-tools.md) ([plan 0019](../active/0019-gemini-handoff.md#task-4-evidence)), and configurable query ceilings are proposed in [decision 0023](../../decisions/0023-hard-coding-review.md). The Electron desktop window was exercised later in [plan 0010](../active/0010-wallace-investigation-views.md#verification), [plan 0014](0014-remote-wallace.md#verification-2026-12-22-macbook--smackstation-fedora-45--rtx-4090), and [plan 0018](../active/0018-context-notes-temperament.md#thread-context-acceptance). Full-cycle donor ranking stays in [backlog 0006](../backlog/0006-full-cycle-donor-ranking.md), unstructured retrieval is active in [plan 0008](../active/0008-unstructured-retrieval.md), and open query limits moved to the [queries runbook](../../runbooks/components/queries.md#failure-modes-and-known-limits).
- Owner: development agent (Claude Code), on instruction from the human lead.
- Related: [0006 — Full-cycle donor ranking](../backlog/0006-full-cycle-donor-ranking.md) (this slice supplies its query tool for the sample; the full-cycle part stays there), [0004](0004-fec-committee-history.md) (revisions and the DuckDB layout this reads), [decision 0006](../../decisions/0006-duckdb-dataset-storage.md).
- Decision record: [0008 — Read-only dataset queries, run inspection, and capability contracts](../../decisions/0008-dataset-queries-and-capability-contracts.md) (Proposed).
- Runbook: [Dataset queries and run inspection](../../runbooks/components/queries.md).
- Followed by [0009](0009-saved-results-and-query-executors.md) (2026-12-13). That item replaced the prescribed ranking statement in the Wallace preamble with facts and obligations, at the human lead's direction. The Wallace ranking results recorded below predate it.

## Objective

A user asks Wallace, through the normal `grundyoke wallace` path the desktop uses:

1. "Which contributor names appear most often in the published 2026 sample?" Wallace checks the catalog, then queries the existing 50,000-row 2026 revision. It does not download anything. It ranks reported contributor names by record count, gives the exact reported dollar sum for each, and labels the result "first 50,000 rows, grouped by reported contributor name".
2. "What did Wallace do in run 13?" Wallace reads run 13's durable receipts and reports what they show.

A second caller can inspect an active run while it works. Every capability can also be exercised through MCP without a model.

## Scope (declared before implementation)

| Area | Change |
| --- | --- |
| `sact` | A `CapabilityContract` describing every tool: the targets it accepts (and from which argument), its syntax and dialects, the IDs and evidence references it returns (JSON pointers into its output), its effect, and whether it is read-only. A `QueryDialect` enum (DuckDB today) and `dataset_query`, `run_list`, `run_inspect` argument types with typed filters. |
| `crules` + `policies/local-queries.star` | A query policy evaluated on facts CPM resolves: actor, effect, revision status, storage engine, dialect. `local-fec.star` gains the `read_records` effect for the run tools. |
| `cruntime::analytical` | A read-only DuckDB executor. It opens a private in-memory DuckDB, attaches `datasets.duckdb` read-only, exposes one revision's table as the stable relation `dataset`, then disables external access and locks the configuration. DuckDB's own parser checks for exactly one SELECT whose table references are `dataset` or CTEs in scope. A watchdog interrupts at the deadline. Memory, threads, rows, and result bytes are bounded. Exact decimals are returned as strings. A process-wide reader/writer guard keeps a query from reading the file while a publication in the same process writes it. |
| `cpm` | `dataset_query` is supervised like component calls. Admission resolves and authorizes the revision in one short transaction. The query runs in an execution slot with no CPM lock held. Completion commits the receipt in one short transaction. The receipt records the SQL, revision, coverage, source digest, limits, and outcome. `run_list` and `run_inspect` are bounded views over `runs` and `attempts`. They extract references using each tool's contract and are usable through a recorded attempt or a read-only connection. `dataset_catalog` gains a `revision` detail view with the stable relation, dialects, and documented columns. |
| `cmcp` | Each tool in `tools/list` carries its contract in `_meta["grundyoke/contract"]` and a read-only hint. `dataset_query` is routed to the async supervisor. A read-only `Observer` server serves only the run tools from a read-only connection. |
| `grundyoke` | `grundyoke runs` (read-only listing) and `grundyoke mcp --read-only` (observer, no writer lock, no recorded run). |
| `wallace` | Preamble: check the catalog before acquiring data, query instead of re-downloading, report coverage and exact values, explain runs only from receipts. |
| Tests and docs | Unit tests per crate, plus an external MCP client in `tests/dataset-query/` for timeouts, rejections, and concurrent inspection. Decision 0008, the runbook, ARCHITECTURE, README, the 0006 update, and a backlog item for the unstructured-data slice. |

Out of scope: publishing a complete 2026 revision (0006), retrieval or extraction capabilities (backlog [0008](../active/0008-unstructured-retrieval.md)), streaming result sets, desktop UI changes, and changes to the writer lock.

## Decisions

- **Second caller (decided by the human lead, 2026-12-13).** The second caller uses a read-only observer path: `grundyoke inspect`, `grundyoke runs`, and `grundyoke mcp --read-only`. Each recorded run holds the state directory's single writer lock, so a second recorded Wallace run still cannot start while another run is live. Whether to allow concurrent recorded read-only runs is an open decision. It would mean changing CPM's startup recovery to per-run liveness instead of marking every `running` run interrupted.
- Proposed (for review in decision 0008): a guard built on DuckDB's own parser rather than a hand-written SQL parser; a stable relation name `dataset`; and guard refusals recorded as `denied`, with SQL errors and timeouts recorded as `failed`.

## Progress

Implemented on 2026-12-13 and awaiting human review: decision 0008 is Proposed, and nothing is committed. The item stays in `active/` until a human accepts it or asks for changes.

- Code:
  - `sact`: `contract.rs`, `query.rs`, and the new capabilities.
  - `crules`, plus `policies/local-queries.star` and `local-fec.star`.
  - `cruntime::analytical`: `query.rs`, `guard.rs`, and the `STORAGE` lock.
  - `cpm`: `queries.rs`, `runs.rs`, catalog revision detail, and contracts for registered tools.
  - `cmcp`: contracts in `tools/list` and the `Observer` server.
  - `grundyoke`: `runs` and `mcp --read-only`.
  - `wallace`: the preamble.
- Docs:
  - [Decision 0008](../../decisions/0008-dataset-queries-and-capability-contracts.md).
  - The [runbook](../../runbooks/components/queries.md), including how to add a query executor or a retrieval capability.
  - Backlog [0008](../active/0008-unstructured-retrieval.md) for the unstructured-data slice.
  - Updates to [0006](../backlog/0006-full-cycle-donor-ranking.md), ARCHITECTURE §5/§7/§10/§11, README, and tests/README.
- Tests: unit tests in `sact`, `crules`, `cruntime`, and `cpm`, plus the external client `tests/dataset-query/mcp_client.py`.
- Concurrent work: `docs/runbooks/desktop.md`, `run-grundyoke.py`, and `ui/desktop/electron/main.cjs` had uncommitted changes from someone else and were not touched.

## Verification

All of this was run on 2026-12-13 against copies of the local `.grundyoke` state, never the original. The copies hold published revision 1: INDIV 2026, the first 50,000 rows of `itcont.txt`, source SHA-256 `7aa18149…5431`.

**Build and unit tests.** `cargo fmt --check`, `cargo clippy --workspace --all-targets -D warnings`, and `cargo test --workspace` all pass: cpm 9, cruntime 11, sact 5, crules 3. `cargo test -p cruntime` on its own fails to build, because reqwest's `json` feature arrives only through workspace feature unification. That predates this work.

**MCP without a model** (`tests/dataset-query/mcp_client.py`, 20 of 20 checks passed):

- Every tool carries a contract. `dataset_query` advertises `duckdb` over the relation `dataset`. The read-only hints match the contracts.
- The ranking returns exact decimal strings (`JEROME, PEGGY`, 371 records, `"-3351.00"`), and its SQLite receipt records the SQL and its SHA-256, the revision, the coverage note, the source digest, and the limits.
- Eight out-of-revision statements are refused and recorded as `denied`:
  - a qualified `grundyoke_source` table
  - `information_schema`
  - `read_csv`
  - `query()`
  - ATTACH
  - COPY
  - two statements in one call
  - a CTE forward reference
- An unknown revision fails at admission.
- An 18-way cross join hits the 1 GB memory limit and is recorded as `failed`. A 1 s timeout interrupted the query at 1.004 s and was recorded with code `timeout`.
- While a 6 s query was running:
  - A separate `grundyoke mcp --read-only` process listed the run and inspected it, about 1–2 ms per call. It refused every other tool.
  - Its `recorded_state` said the query was still running with no outcome.
  - The writer session answered its own `run_inspect` in 3 ms.
  - `grundyoke inspect` showed the attempt as running.
  - A `BEGIN IMMEDIATE` on SQLite succeeded, so no write transaction was held while DuckDB worked.
- `run_inspect` returns the query's revision and archive references, and the writer exits cleanly.
- `grundyoke call dataset_query …` and `grundyoke runs` work as the runbook shows.

**Wallace** (`grundyoke wallace --model qwen3.5:9b`, the same command the desktop runs, with Ollama; a separate `grundyoke mcp --read-only` observer polled each run):

- **"Which contributor names appear most often in the published 2026 sample?"** On the final preamble, all three fresh runs called `dataset_catalog`, sometimes `dataset_catalog {"revision": 1}`, then a single `dataset_query`, and downloaded nothing. Each ran `SELECT NAME, COUNT(*) AS records, SUM(TRANSACTION_AMT) AS reported_amount … LIMIT 10`, answered in 7–12 s, stated "first 50,000 rows … a prefix sample, not the complete cycle", said the rows are grouped by reported contributor name, and listed the top 10 with counts and sums matching the receipt. One run wrote the amounts as currency (`-$3,351.00`). Earlier preamble wordings, which described the SUM only in prose, led the model to omit it in 5 of 6 runs. The preamble now gives the statement explicitly.
- **"What did Wallace do in run 13?"** Wallace made one `run_inspect` call and listed attempts 39–47 in order:
  - search, then a redundant 1m44s download
  - documentation
  - a 10,000-row profile, then a legacy `fec_import`
  - a catalog check, then a 100,000-row profile
  - source lines 1–50, then a catalog check

  This matches the receipts, including the archive digest. It also summarised run 13's recorded answer accurately, including the cited `MILLES, WILLIAM` lines.
- **Live inspection.** The observer process followed each Wallace run as it ran. On an earlier build, asked "What is run 15 doing right now?", Wallace inspected itself. It reported its own `run_inspect` attempt as recorded running with no outcome yet, which is what the receipts showed.

**Not verified:**

- **Desktop window.** The Electron window itself was not exercised. Its command path (`grundyoke wallace`) was.
- **Real state.** Run 13 was explained from a copy of `.grundyoke`, not from `.grundyoke` itself.
- **Full cycle.** No complete revision exists, so a full-cycle answer is untested. That remains [0006](../backlog/0006-full-cycle-donor-ranking.md).
- **Model variance.** Three ranking runs on one local model is not a reliability measurement. Other models are untested.
- **Concurrent publication.** A publication from another process during a query was not tested, and neither were DuckDB versions other than 1.5.3.
- **Streaming.** Results are materialized before the row cap, with the memory limit as the bound. Streaming results are not implemented.
