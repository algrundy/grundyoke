# Dataset queries, saved results, and run inspection

Wallace, a human, or any MCP client can:

- run a read-only query against one published dataset revision or one saved result, in any installed dialect, optionally joined through a recorded link to the reference revision it resolves to;
- keep a large result whole as a saved result, then page it or query it further;
- save a statement under a name and rerun it;
- read what any run did, or is doing, from CPM's durable receipts.

Design: [decision 0008](../../decisions/0038-datasets-queries-and-results.md) (queries, run inspection, contracts), [decision 0009](../../decisions/0038-datasets-queries-and-results.md) (saved results and queries, executors, latitude), and [decision 0019](../../decisions/0019-pinned-links-as-query-sources.md) (pinned links as query sources). Work items: [0007](../../plans/completed/0007-query-and-run-inspection.md) and [0009](../../plans/completed/0009-saved-results-and-query-executors.md).

## Tools

| Tool | Effect | What it does |
| --- | --- | --- |
| `dataset_catalog` | `read_source` | Lists published revisions (with their column names), links (with both fields, dataset names, and cycle), saved results (with column names, lineage, and coverage), the latest version of each saved query, and the installed dialects with their grammar. In a Wallace thread, results and saved queries are those made in the thread ([threads](threads.md#isolation)); revisions and links are shared. With `{"revision": N}` or `{"result": N}` it returns that source's typed columns, coverage, the relation and dialects that read it, and the links that can join it (or, for a result with none, what is missing). With `{"link": N}` it returns the link's record and the columns of the relation it forms. |
| `dataset_query` | `query_dataset` | Runs one read-only statement over the relation `dataset`, which is the named revision or result and nothing else, in the chosen `dialect` (default `duckdb`). With `link` (and `on` for a result), `dataset` is that source joined to the link's reference revision; see [Linked sources](#linked-sources). It takes `sql` or a `saved_query` name. With `save`, it keeps every row as a saved result and returns a preview. Returns columns, rows (exact decimals as strings), and a truncation reason. |
| `result_page` | `read_records` | Returns a page of a saved result in saved order without SQL (`offset`, `limit` ≤ 1000), with `next_offset`, `rows_total`, and coverage. |
| `query_save` | `record_evidence` | Saves the statement of a completed `dataset_query` attempt under a name. Saving the name again adds a version. |
| `run_list` | `read_records` | Lists runs newest first with typed filters (`status`, `actor`), paging (`before`, `limit` ≤ 50), and each run's latest recorded attempt. |
| `run_inspect` | `read_records` | Returns one run: its status, its answer or error, and a page of attempts (`attempt_offset`, `attempt_limit` ≤ 100). Each attempt has its tool, status, timestamps, clipped arguments and errors, and the references its contract returns. Also the revisions and links the run created, and a `recorded_state` sentence. With `attempt`, returns that attempt's whole recorded output in parts of 4,000 characters (`output_offset`). |
| `view_save` | `record_evidence` | Saves a titled bar chart, connection graph or table over a saved result and returns a view ID. |
| `view_catalog` | `read_records` | Lists saved views, newest first, or opens one by view ID. Pass `before` to page back. In a Wallace thread it lists and opens only that thread's views. |

Every tool in `tools/list` carries its capability contract in `_meta["grundyoke/contract"]` (see [Capability contracts](#capability-contracts)). The `dataset_query` contract lists the installed dialects. Read-only tools also carry the MCP `readOnlyHint`.

## Asking questions

```bash
grundyoke wallace -- "Which contributor names appear most often in the published 2026 sample?"
grundyoke wallace -- "Save every contribution of \$1,000 or more from the published 2026 sample so I can browse them, then tell me which states those contributions come from most."
```

Wallace calls `dataset_catalog` and queries what it finds, without downloading anything. It chooses the dialect and writes the statement itself. Its preamble holds only facts and obligations:

- report values exactly;
- state the coverage note;
- say what rows are grouped by and what numbers measure;
- describe a column by the title `dataset_catalog` documents for it, and a value as what the source reported: a reported name is not an identified person.

The preamble names no source. What a source's values mean is in its tool's description (for example `fec_search` says an INDIV `NAME` is a name as the filer reported it) and in the column titles the catalog takes from the retained documentation. See [plan 0019](../../plans/completed/0019-gemini-handoff.md#task-4-inventory).

For the second question it typically saves the matching contributions (`save: true`), then queries the saved result by ID, grouped by state.

The same steps without a model:

```bash
grundyoke call dataset_query '{"revision":1,"save":true,"label":"$1,000 or more","sql":"SELECT * FROM dataset WHERE TRANSACTION_AMT >= 1000 ORDER BY source_line"}'
grundyoke call dataset_query '{"result":1,"sql":"SELECT STATE, count(*) AS records, sum(TRANSACTION_AMT) AS amount FROM dataset GROUP BY ALL ORDER BY records DESC LIMIT 10"}'
grundyoke call query_save '{"attempt":<attempt ID of the query above>,"name":"states by records"}'
grundyoke call dataset_query '{"revision":1,"saved_query":"states by records"}'
grundyoke call result_page '{"result":1,"offset":0,"limit":50}'
```

A full-cycle answer needs a complete revision. That is published only on an explicit request, with `--allow-full-import` or the operator's approval of that import; see [0006](../../plans/backlog/0006-full-cycle-donor-ranking.md). A saved result keeps its source's coverage, so a result derived from a prefix sample says so whenever it is queried or paged.

## Linked sources

A recorded link ([`table_link`](fec-tables.md)) resolves a field of one revision to the key of a *reference* revision of the same cycle, such as contributions' `CMTE_ID` to Committee Master. Passing `link` to `dataset_query` joins the source to that reference, so a statement can use its names, filter by them, or save them, without retyping any value ([decision 0019](../../decisions/0019-pinned-links-as-query-sources.md)).

Arguments to `dataset_query` (through `grundyoke call dataset_query '<json>'`, MCP, or Wallace) that name the committees of saved result 1 and keep its rows in order:

```json
{"result": 1, "link": 1, "on": "recipient_committee", "save": true,
 "sql": "SELECT contributor_state, recipient_committee, transaction_count, ref_CMTE_NM, coalesce(ref_CMTE_NM || ' (' || recipient_committee || ')', recipient_committee || ' (not in revision 2)') AS committee_label FROM dataset ORDER BY result_row"}
```

Then `view_save` with `"target": "committee_label"` graphs it, keeping one node per committee ID even where two committees share a name. Every row of a revision with its reference:

```json
{"revision": 1, "link": 1, "sql": "SELECT ref_CMTE_NM, count(*) AS n FROM dataset GROUP BY ALL ORDER BY n DESC LIMIT 10"}
```

What the relation holds:

- **Every row of the source, unchanged.** Nothing is sampled or capped. Narrowing is the statement's choice, and the receipt records it.
- **Every column of the reference revision, prefixed `ref_`,** including `ref_source_line`, the reference record's line for `fec_source_lines`. They are null where the key is null or has no match.
- **For a result, `result_row`,** its 1-based saved position. The relation is in that order. A revision source has `source_line` and no imposed order, because sorting a whole revision is the statement's choice.
- The link guarantees the reference key is unique, so the join never adds rows.

Admission checks, from CPM's records:

- A revision must be the link's left revision. A result must have been read from it: CPM follows `source_result` to the result's root revision. Links are recorded only within one cycle, so a 2018 result cannot be read through a 2026 link.
- For a result, `on` names the column holding the left field's values. It defaults to the left field's name, and its SQL type must match the field's. CPM cannot prove that a renamed column, such as `recipient_committee` aliased from `CMTE_ID`, came from the field, so the receipt records `on` as given, and the match counts are computed on the actual values.
- A source column that the relation would add (`ref_…`, `result_row`, `file_row_number`) is refused by name.
- When the link does not start from the source's revision, the error, like `dataset_catalog {result}`'s `links_note`, says what is missing, from the records: what links from the same dataset resolve to in other cycles, and whether a reference revision of the source's cycle is published but unlinked, or not published at all. Nothing is acquired.

The limits are the ordinary query limits. A whole-revision join that runs past them fails with its code.

## Read-only paths

| Path | Lock | Recorded? | Use |
| --- | --- | --- | --- |
| The tools through `grundyoke wallace`, `grundyoke call`, or `grundyoke mcp` | writer lock | yes, as attempts | Wallace and operators. |
| `grundyoke mcp --read-only` | none | no | A second client can call `run_list`, `run_inspect`, `dataset_catalog`, `result_page`, and `view_catalog`. |
| `grundyoke observe TOOL '{...}'` | none | no | Reads one of the same observer tools from the terminal or desktop. |
| `grundyoke runs [--status running] [--actor wallace]` | none | no | Terminal listing of runs. |
| `grundyoke inspect <run>` | none | no | The full attempt record of one run. |

The read-only paths open SQLite read-only and read saved results from their immutable artifacts, so they work while another `grundyoke` process holds the state directory. A second *recorded* run (for example a second `grundyoke wallace`) still cannot start while one is live; that is an open decision in 0008.

`recorded_state` states only what the receipts show. A running attempt reads "is recorded as running since … UTC and has no recorded outcome yet". It is never described as finished or stuck.

## Saved views

`view_save` accepts `title`, a saved `result` ID, `kind`, and the column names:

| Kind | Column arguments | Display |
| --- | --- | --- |
| `bar` | `label`, `value` | One bar per row. The value column must be numeric. |
| `connections` | `source`, `target`, optional `detail` | One edge per row between the two named columns. Equal values within a column share a node. Selecting a node filters the displayed connection list. |
| `table` | optional `columns` | Up to 1,000 rows with search, column filters and sorting; the desktop can graph the filtered rows. |

Save a query with `dataset_query` (1–40 rows for a bar chart or graph, up to 1,000 for a table) and pass its result ID to `view_save`. CPM checks the row count and column names from the saved result. The completed attempt is the view's durable record, and its ID is the view ID. It stores the column mapping, originating run, result ID, digest, and coverage. The Parquet artifact remains the source of the plotted values. The desktop opens the receipt with `view_catalog`, reads and checks the result reference with `result_page`, and reports rows omitted by the response bound or missing values.

## Query receipts

Each call to `dataset_query` is an attempt in the caller's run. The attempt records:

- **`arguments`**: the caller's arguments as sent.
- **`policy_sha256` and `decision`**: the digest of `policies/local-queries.star` that decided it, and the policy's reason. A denial also records the resolved facts: source kind and status, storage engine, dialect, and whether it saves.
- **`output.result.query`**: the dialect, the relation, the statement, its SHA-256, and for a saved query its ID, name, and version.
- **`output.result.source`**: either the full revision receipt (`revision`: storage table, coverage, row count, definition, normalizer, and source archive SHA-256, URL, and member), or the saved result's receipt (`result`: digest, rows, bytes, label, the attempt that saved it, and its own source).
- **`output.result.coverage_note`, `limits`, and `save`**: the limits are timeout, response rows and bytes, memory, threads, and the saved-result bounds.
- **For a linked source**, `output.result.source` also holds `link` (the recorded link: both revisions and fields, counts, digest), `reference` (the reference revision's receipt), and `on`. The coverage note adds "joined by link N to" the reference's coverage. `output.result.matches` gives rows, matched, unmatched (key present, no match), empty (null key), and up to 20 unmatched keys. A result source's counts are taken over the relation before the statement runs. A revision source's counts are the link's recorded counts over the same pinned revisions.
- **On success**: the engine version, the columns with their SQL types, the rows, `row_count`, `truncated` (`null`, `max_rows`, or `max_result_bytes`), and `elapsed_ms`. With `save`, also `saved`: the result ID, digest, rows, bytes, label, and its coverage note. A saved result's `source` is `{revision, result, link}`, so a view leads to its result, the result it was read from, the link, and the reference revision.
- **On failure**: `error`, `code`, and `elapsed_ms`. The status is `denied` for code `refused` and `failed` otherwise.

| Code | Status | Cause |
| --- | --- | --- |
| `refused` | denied | The guard refused the statement. See [What a DuckDB statement may contain](#what-a-duckdb-statement-may-contain). |
| `invalid` | failed | The statement is empty, too long (16 KiB), or DuckDB rejects it (syntax, unknown column, type error). DuckDB's message names candidate columns. |
| `timeout` | failed | The watchdog interrupted it at `timeout_seconds`. |
| `storage_busy` | failed | A publication in this process held the storage lock until the deadline. |
| `too_large` | failed | A result to save exceeded 5,000,000 rows or 512 MiB. Nothing was kept. |
| `failed` | failed | Any other DuckDB error, including "Out of Memory" at the 1 GB limit, or a failure to retain the saved file. |

A policy denial is `denied` before execution. An unknown revision, result, or saved query, an uninstalled dialect (the error names the installed ones), or invalid arguments are `failed` at admission.

## What a DuckDB statement may contain

The descriptor's `grammar`, which `dataset_catalog` lists, describes it for the caller. In summary, a statement is one query over `dataset`:

- SELECT or FROM-first syntax;
- CTEs, including recursive ones;
- self-joins of any kind, including ASOF, POSITIONAL, SEMI, ANTI, and LATERAL;
- subqueries and set operations;
- window functions and QUALIFY;
- GROUP BY ALL, GROUPING SETS, ROLLUP, and CUBE;
- FILTER clauses, UNPIVOT, VALUES, and SAMPLE;
- casts with type parameters;
- the table functions `unnest`, `generate_series`, and `range`;
- DuckDB's scalar, aggregate, list, struct, map, regex, text, and date functions.

The guard (`cruntime/src/analytical/guard.rs`) refuses anything that could reach beyond the source:

- table functions that name files or tables by string (`read_csv`, `read_parquet`, `query`, `duckdb_tables`, …);
- qualified names and other tables or catalog views;
- `DESCRIBE` and `SUMMARIZE`;
- time travel;
- more than one statement, or any statement that is not a query;
- any tree node it does not recognize.

DuckDB cannot serialize the PIVOT statement, so PIVOT is refused, and the error suggests conditional aggregation (`sum(x) FILTER (WHERE k = 'a')`).

## Control flow and state

1. **`cmcp`** routes `dataset_query` to `Coordinator::query_dataset` (`cpm/src/queries.rs`). Every other built-in tool goes through the synchronous `Coordinator::call`.
2. **Admission** is one short transaction. It inserts a `queued` attempt and validates the arguments. It resolves:
   - the statement: inline, or the latest version of a saved query (`results::SavedQuery`);
   - the dialect's executor from `query::installed()`;
   - the source: a revision, or a saved result (`results::SavedResult`).

   It then evaluates the policy and checks that the executor reads the source's storage. For `save`, it picks the path `artifacts/.incoming/.tmp-result-<attempt>.parquet`.
3. It acquires a slot from the shared `cruntime` host (`--execution-slots`), then marks the attempt `running` in one short transaction.
4. **`QueryExecutor::run`** runs on a blocking thread with no CPM lock. For DuckDB (`cruntime/src/analytical/duckdb_executor.rs`):
   1. For a revision, it waits for a `STORAGE` read lock until its deadline.
   2. It builds the sandbox:
      - a private in-memory DuckDB with a temp view `dataset`, over the revision's table (`datasets.duckdb` attached `READ_ONLY`) or over `read_parquet(<result>)`. For a linked source the view left-joins that base to the reference table by names CPM resolved, and for a result it counts the matches before the statement runs;
      - `allowed_paths` set to the Parquet source and the save path only;
      - then `enable_external_access = false` and `lock_configuration = true`.
   3. It serializes the statement with `json_serialize_sql` and checks the tree.
   4. To save, it wraps and re-checks the statement, then writes it with `COPY … TO <save path> (FORMAT parquet)`. The preview is read back from that file.
   5. A watchdog enforces the deadline, and rows are formatted under the row and byte caps.
5. With `save`, CPM streams the file into the artifact store and deletes the temporary file, still with no transaction open.
6. **Completion** is one short transaction. It confirms the attempt is still `running` (a cancelled run is not overwritten), commits the receipt, and for a saved result inserts its `artifacts` and `query_results` rows.

`result_page` (`cpm/src/results.rs`) resolves the result's artifact and reads a page through `query::page`. `query_save` copies the statement from a completed attempt's receipt into `saved_queries`. `run_list` and `run_inspect` (`cpm/src/runs.rs`) are plain read-only SQL. None of them holds state of its own.

State:

- **CPM** owns the receipts and the append-only `query_results` and `saved_queries` tables.
- **The artifact store** holds the Parquet bytes, by digest, read-only.
- **`query_results.source_link`** records the link a saved result was joined through. `results::migrate` adds the column to an older state when a writer starts; the read-only paths report `null` for a state not yet migrated.
- **`cruntime`** owns only the ephemeral sandbox connection and its watchdog.
- **`datasets.duckdb`** is written only by publications.

## Limits

| Limit | Default | Maximum | Where |
| --- | --- | --- | --- |
| Rows in a response | 100, or 10 with `save` | 1000 | `sact::query` |
| Bytes of rows in a response | 32 KiB | — | `cruntime::analytical::query` |
| Rows in a saved result | — | 5,000,000 | `sact::query` |
| Bytes in a saved result | — | 512 MiB | `sact::query` |
| Timeout | 30 s | 120 s | `sact::query` |
| Statement text | — | 16 KiB | `sact::query` |
| Memory | 1 GB | — | `cruntime::analytical::query` (no spill directory) |
| Threads | 4 | — | `cruntime::analytical::query` |
| Rows in a result page | 100 | 1000 | `sact::query` |
| Runs listed | 10 | 50 | `sact::query` |
| Attempts per inspect page | 25 | 100 | `sact::query` |

The response bounds exist because a model reads responses. A response is a view of the data, not the data itself: a larger result is saved and paged.

## Failure modes and known limits

- **Late interrupt.** DuckDB checks for interruption between work units, so a single long operator can run past the deadline before the interrupt lands.
- **Materialization before the cap.** An unsaved response is materialized before rows are capped. Use `LIMIT`, or save. The memory limit bounds the worst case. Saving streams to disk instead.
- **Oversized saves.** A result over the row bound writes up to *bound + 1* rows to a temporary file before it fails. The file is deleted on any failure, and also at the next writer startup.
- **Cancellation during a save.** If a run is cancelled while a save is retained, the Parquet artifact stays in the content-addressed store with no `query_results` row.
- **Paging trusts the store.** `result_page` does not re-hash the artifact on every page. The file is written once, read-only, under its BLAKE3 digest.
- **Other processes.** `STORAGE` coordinates only within one process. A publication by another process meets DuckDB's file lock, and the query fails.
- **Same-file re-attach.** After the configuration lock, DuckDB still allows attaching the same database file again. The guard refuses ATTACH.
- **Fail closed.** After a DuckDB upgrade, an unrecognized node type in a valid query is refused. Add it to `STRUCTURAL` in `guard.rs` only after confirming it cannot hold a table reference, and add it to `the_advertised_grammar_runs`.
- **Model behaviour.** A small local model sometimes passes invented arguments or guesses column names. Both errors are explicit, and the model usually corrects itself. It may also interpret "save every X" as saving a summary of X. The receipts show which.
- **Single executor and retention.** Only the DuckDB 1.5.3 `QueryExecutor` is installed and exercised, full-size 512 MiB / 5,000,000-row saves have not been benchmarked at full width, and saved-result retention or expiry is not implemented ([plan 0007](../../plans/completed/0007-query-and-run-inspection.md#verification), [plan 0009](../../plans/completed/0009-saved-results-and-query-executors.md#verification)).

## Capability contracts

`sact::CapabilityContract` (`crates/sact/src/contract.rs`) declares, for every tool:

- `effect`, `read_only`, and `execution` (`native`, `component`, or `service`).
- `accepts`: each target kind (`dataset_revision`, `query_result`, `saved_query`, `attempt`, `retained_archive`, `artifact`, `run`, …), the argument that carries it, and for artifacts the producing tool and the Sact contracts accepted.
- `syntax`: for statement-taking tools, the argument, the language, the `dialects` (filled from the installed executors by `CapabilityContract::advertise`, which `cpm::contract` calls), the `relation`, and the statement form.
- `returns`: typed references (`attempt_id`, `revision_id`, `result_id`, `saved_query_id`, `archive_sha256`, `artifact_digest`, `source_line`, …), each with a JSON pointer into the output. `*` matches every array element. `sact::contract::resolve` evaluates them, and `run_inspect` uses them to list each attempt's references.

Registered components and services get contracts from `ComponentTool::registered_contract`.

## Adding a query executor

A dialect is an implementation of `cruntime::analytical::query::QueryExecutor`:

```rust
pub trait QueryExecutor: Send + Sync {
    fn descriptor(&self) -> &DialectDescriptor; // name, language, reads, grammar
    fn run(&self, request: &Request<'_>) -> Result<Output, Failure>;
}
```

To add, for example, a DataFusion or PostgreSQL dialect:

1. **Implement the trait** in a module next to `analytical/duckdb_executor.rs`.
   - `descriptor().reads` lists the storage it can read: `duckdb` tables, `parquet` results, or a new engine.
   - `grammar` tells a caller what a statement may contain.
   - `run` must confine the statement to `request.source` with that engine's own parser and sandbox, enforce every field of `Limits`, be interruptible at the deadline, return exact values, and, when `request.save` is set, write the whole result to that Parquet path within the saved bounds or leave no file.
2. **Register it** in `query::installed()`. The catalog, the `dataset_query` contract, and admission pick it up from there. No change to `sact`, CPM's dispatch, or MCP is needed.
3. **Authorize it** by adding its name to the dialect allowlist in `policies/local-queries.star`. Until then CPM denies it, with the facts recorded.
4. **Storage.** If it reads a new engine, publications must write there, and CPM must report that engine for the revision (`queries.rs`, `Resolved::revision`).
5. **Tests.** Copy the grammar, refusal, sandbox, save, and bounds tests from `duckdb_executor.rs`, and extend `tests/dataset-query/mcp_client.py`.

An executor that runs out of process implements the same trait behind an adapter and is registered in the same place.

To remove a dialect, unregister it and drop it from the policy. Old receipts and saved queries keep their recorded dialect. A saved query in a removed dialect fails at admission, and the error names the installed dialects.

## Adding a retrieval or extraction capability

The next slice is [backlog 0008](../../plans/active/0008-unstructured-retrieval.md). A capability that reads or derives from retained objects:

1. **Declare it.** Choose its target and reference kinds, adding a variant to `TargetKind` or `ReferenceKind` only when none fits. A built-in capability gets a `Capability` variant with a `contract()` arm. An external one is a signed component registered with `grundyoke register` (see [capabilities.md](capabilities.md)), and gets its contract from `registered_contract`. The Sact service route was removed under [0016](../../decisions/0037-capabilities-and-sources.md).
2. **Authorize it** with an effect in the policy that governs it. Read-only effects are listed in `CapabilityContract::read_only`.
3. **Record it.** Outputs that are artifacts go through CPM's artifact store by digest. Its returns pointers make the digests, locations, and source references visible in `run_inspect` with no change there. Tabular output can be retained as Parquet and registered as a saved result, so `dataset_query` and `result_page` read it.

## Verification

`tests/dataset-query/mcp_client.py` drives a real `grundyoke mcp` process and a separate `grundyoke mcp --read-only` observer, with no model. It runs 32 checks:

- **Contracts:** each tool's contract, dialect advertisement, and read-only hints.
- **Catalog:** the catalog's dialects, and revision detail.
- **Ranking:** the ranking query and its exact receipt.
- **Refusals and rejections:** ten refusals recorded as `denied`; an unknown revision, and an uninstalled dialect.
- **Grammar:** the widened grammar, and the PIVOT refusal with its alternative.
- **Saved results:**
  - a saved result (a Parquet artifact with a bounded preview);
  - a query over it that matches the same filter applied to the revision, with its coverage;
  - lineage from a result saved from a result;
  - paging order;
  - a result over the bound (failed with nothing kept);
  - saved queries and their versions;
  - catalog listings.
- **Limits:** the memory limit, and a 1 s timeout.
- **During a 6 s query:**
  - from the observer: the run and attempt listing, result paging, and the catalog;
  - `run_inspect` in the same session, and `grundyoke inspect`;
  - a short SQLite write transaction.

```bash
export DUCKDB_DOWNLOAD_LIB=1 LD_LIBRARY_PATH="$PWD/target/debug/deps"
cargo build -p grundyoke
python3 tests/dataset-query/mcp_client.py --grundyoke target/debug/grundyoke --state /path/to/state-copy --revision 1
```

Run it against a **copy** of a state directory that has at least two published revisions, because the script adds a run, saved results, and saved queries to that state.

`tests/dataset-query/linked_case.py` checks [linked sources](#linked-sources) the same way on a copy of the retained FEC committee case (its docstring lists what the state must hold). It runs 20 checks: the catalog's link fields and result links, the labeled save of result 1 with its eight rows, order, counts, and receipt, a new view beside view 69, an unmatched ID, a shared committee name, the 2018 cycle refusal and its explanation, a whole-revision join, argument errors, and a join column that matches nothing.

```bash
python3 tests/dataset-query/linked_case.py target/debug/grundyoke /path/to/state-copy
```

What was verified, and what remains unverified, is recorded in the work items [0007](../../plans/completed/0007-query-and-run-inspection.md#verification) and [0009](../../plans/completed/0009-saved-results-and-query-executors.md#verification).
