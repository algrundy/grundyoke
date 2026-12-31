# 0004 — Infer and link FEC committee history

- Status: **completed 2026-12-24** (closed at the lead's direction; active since 2026-12-12). Owner: development agent (Claude Code), on instruction from the human lead. See [Implementation](#implementation). The completion checks are met by [Verification](#verification) and the [typed DuckDB follow-up](#typed-duckdb-follow-up). The modern-cycle benchmark is carried by [backlog 0006](../backlog/0006-full-cycle-donor-ranking.md). The other items under [Not verified or still open](#not-verified-or-still-open) stay unaddressed.
- Related work [0003 — FEC INDIV through Vact](0003-fec-indiv-through-vact.md). Use its retained archives, signed normalizer and receipt boundaries. The two-cycle proof can start with the working INDIV path while bounded Vact I/O is in progress.

## Objective

Ask Wallace to fetch the official FEC documentation and archives, build a committee history across two election cycles, and link individual contribution records to the committee identified in the matching cycle's archive. Inspect the resulting table definitions, the evidence for the link, and source lines from both tables through Grundyoke. Wallace and an authorized human use the same MCP capabilities.

## First slice

1. Extend the working FEC catalog and acquisition path to retain Committee Master and the two datasets' official file descriptions and header files. Return references to the retained bytes. Use the 1979–1980 and 1981–1982 Committee Master archives and the 1979–1980 INDIV archive. Keep FEC-specific acquisition and schema information with the FEC tooling.
2. Have Wallace propose a table definition from the retained header, field descriptions, and a bounded profile. The files are positional, so the official headers supply names and the descriptions supply field meanings. Deterministic code validates widths, types, and proposed keys. Record which claims were inferred, which source supports them, and what the checks measured. Identifiers such as `CMTE_ID` stay text.
3. Publish each approved Committee Master snapshot through CPM under a Starlark policy that authorizes append and requires a pinned cycle, source digest, approved schema and normalizer revision. An identical publication returns its existing receipt. A different approved source or normalization revision appends a snapshot and leaves previous snapshots queryable. A duplicate committee ID inside one snapshot or a request to overwrite or delete history fails. CPM's writer enforces these rules at publication and commits rows only after validation.
4. Have Wallace propose a many-to-one link from `INDIV.CMTE_ID` to `Committee Master.CMTE_ID` with a Committee Master snapshot pinned to the INDIV archive's election cycle. Verify right-side uniqueness and count matches and misses across the selected coverage. Save the link with both data revision IDs and validation results. Carry unmatched contributions through a left join. Keep the archive digest, member, and physical source line for rows on both sides.

## Storage proposal

The first FEC slice uses SQLite for both CPM state and FEC rows, with atomic row and receipt commits. There is no recorded Grundyoke decision to move that state to PostgreSQL. The current FEC importer holds CPM's database lock through ingestion, so long imports and investigation queries deserve separate measurement. See [decision 0002](../../decisions/0038-datasets-queries-and-results.md) and the [capability components runbook](../../runbooks/components/capabilities.md#limits-of-this-slice).

Keep SQLite as CPM's authority for runs, policies, and receipts. Prototype DuckDB for local analytical queries over immutable Parquet artifacts from the FEC tooling. If adopted, the runtime stages and verifies the output before CPM publishes its digest and receipt. A reader resolves committed artifact references through CPM, so a failed publication or orphan file never becomes a visible dataset. Use the first two-cycle join to check correctness. Measure load time, peak memory, disk size, join latency, and inspection during ingestion on a representative modern cycle before changing the existing INDIV storage path. Revisit PostgreSQL if shared transactional access across multiple Grundyoke processes becomes a requirement. See the [DuckDB Parquet documentation](https://duckdb.org/docs/stable/data/parquet) and [PostgreSQL architecture documentation](https://www.postgresql.org/docs/current/tutorial-arch.html).

## Source check on 2026-12-12

A read-only scratch check fetched the official releases, counted fields and keys, and measured an exact `CMTE_ID` match. This established reference results for the first slice. Wallace, the proposed policy, and the analytical storage path still need the operational proof.

| Input | Observation |
| --- | --- |
| `1980/cm80.zip`, `cm.txt` | 7,884 rows, 15 fields per row, 7,884 distinct nonblank committee IDs. SHA-256 `5a51d65f44188127d3cb41fe2e5bb714811e897a07b81f75e58fcd78fa206ef8`. |
| `1982/cm82.zip`, `cm.txt` | 8,291 rows, 15 fields per row, 8,291 distinct nonblank committee IDs. SHA-256 `8e58a3e2ab74cd1f73289ed500b649780ac093d7ecbb7e4fa79b6b00b4620c3e`. |
| Committee ID overlap | 6,049 IDs occur in both snapshots. The committee name differs for 560 of those IDs. |
| `1980/indiv80.zip`, `itcont.txt` | All 25 prefix rows match. Across all 308,696 rows, 308,686 match and 10 remain unmatched across three committee IDs. SHA-256 `a670edc1d9c2909d34e7c24cb6e152a958654f15a690baa5e014ce92d1066a20`. |

Sources [FEC bulk catalog](https://www.fec.gov/data/browse-data/?tab=bulk-data), [Committee Master description](https://www.fec.gov/campaign-finance-data/committee-master-file-description/), [INDIV description](https://www.fec.gov/campaign-finance-data/contributions-individuals-file-description/).

## Completion checks

- A tool-capable model finds and retains both definitions and the requested cycle archives, proposes the schemas and the committee link, and reports the committed receipts and match counts.
- Reopening the run retrieves both versioned table definitions, the policy decision, the link evidence, and source lines from both archives. A 1980 lookup gives the 1980 recorded name even after appending 1982.
- Retrying a snapshot leaves its row count and receipt unchanged. A changed same-cycle snapshot preserves the prior revision. Malformed rows, duplicate committee IDs within one snapshot, and overwrite or delete requests cannot publish a snapshot.
- The full historical INDIV join preserves all 308,696 input rows, including the 10 unmatched rows. A supplied modern-cycle benchmark records the storage decision separately.

## Implementation

Declared on 2026-12-12 before implementation. This covers the first slice through SQLite. The DuckDB and Parquet prototype and the full-INDIV join through the new path stay out of scope until the slice works through Wallace.

### Scope

| Area | Change |
| --- | --- |
| FEC tooling (`cruntime::fec`) | `fec_search` and `fec_download` take a `dataset` (`individual_contributions` by default, or `committee_master`). `fec_documentation` retains the official description page and header CSV and parses their field table. `fec_profile` measures a bounded prefix of a retained member. `fec_propose_table` checks a proposed definition against the retained documentation and the profile. `fec_source_lines` reopens physical lines from a retained archive. FEC-specific type and documentation rules stay in this module. |
| Contracts (`sact`) | A generic `TableDefinition` (ordered fields with `text`, `integer`, `decimal`, or `date` type, width, required flag, and an optional single-field key) and deterministic row validation. |
| CPM (`cpm::datasets`) | Versioned table definitions with recorded check evidence. Append-only dataset revisions (snapshots) with rows, a receipt, and a policy decision. Links between two pinned revisions with match counts and a result digest that can be recomputed. All new state lives in SQLite. Triggers refuse updates and deletes of published history. |
| Policy (`policies/local-datasets.star`) | Authorizes `append` only, for a validated definition, a pinned cycle and source digest, and a pinned normalizer revision. A full publication also needs the operator's `--allow-full-import` grant. |
| Wallace | A longer turn budget and a preamble covering the definition workflow. |

The existing `fec_import` into `fec_indiv` stays unchanged as the 0003 regression baseline. The new path is the host-side dataset writer that 0003 anticipates. When the Vact normalizer lands, it replaces the native line normalizer, and the legacy table is removed.

### Decisions (proposed, for human review)

- **Generic row storage.** Revision rows are stored as a JSON array of verbatim field text, keyed by revision and physical source line, with the declared key in an indexed column. Types are validated claims, not storage conversions. This avoids DDL built from model-proposed names. The trade-off is slower ad hoc SQL over large tables, which is part of the DuckDB question.
- **Native line normalizer.** Decoding (UTF-8 with a Windows-1252 fallback) and pipe splitting run in `cruntime::fec::lines`. Its revision is the SHA-256 of that module's source, so any code change pins a new revision. This choice keeps the slice small. It is a candidate for a Vact component under 0003.
- **Approval means deterministic validation.** A Wallace proposal becomes `validated` only when every check passes. The record keeps the proposed claims, the documented values, and the measured values separately. No human approval gate exists yet. The dataset policy is where to add one.

## Verification

Verified on 2026-12-12 on Linux with Rust 1.100. Wallace used Qwen 3.5 9B (Q4_K_M) through Ollama on an RTX 4090. The final code pins normalizer `fec-pipe-lines@sha256:fd09f918…fc66f80`.

### Wallace through the real CLI (final code, run 5)

The objective from the handoff was passed verbatim to `grundyoke --state $W --max-download-mib 32 --allow-full-import wallace --model qwen3.5:9b '…'`. The run exited 0, and `grundyoke inspect 1` after exit shows run 1, actor `wallace`, status `completed`, and 21 attempts.

| Step | Attempts | Recorded result |
| --- | --- | --- |
| Discovery and retention | 1–7 | `fec_search` found both datasets and their documentation links in the catalog. `cm80.zip` failed once with a connection reset (attempt 3, recorded `failed`), and Wallace retried it. Archives SHA-256: `5a51d65f…` (cm80), `a670edc1…` (indiv80). Documentation: Committee Master page `blake3:399da175…`, header `blake3:2e02485a…`; INDIV page `blake3:cddb8339…`, header `blake3:9c1a8c74…`. |
| Profiles | 8, 9, 16 | cm80: 7,884 rows, complete. indiv80: 10,000-row prefix. cm82: 8,291 rows, complete. |
| Definitions | 10, 11, 17 | Committee Master definition 1 (`1e6ff584…`, key `CMTE_ID`). INDIV definition 2 (`ce1e3df8…`, key `SUB_ID`). Both validated on the first proposal. Definition 1 was checked again against cm82 and passed. |
| Publications | 12, 13, 18 | Revision 1: Committee Master 1980, 7,884 rows, 7,884 distinct keys, complete. Revision 2: INDIV 1980, 25 rows, prefix. Revision 3: Committee Master 1982, 8,291 rows, complete. Each records dataset policy `cba62565…` with "append of a validated definition from a pinned source and normalizer". |
| Link | 14 | Link 1: revision 2 `CMTE_ID` → revision 1 `CMTE_ID`, many-to-one, 25 matched, 0 unmatched, result digest `f4116d7f9af171c0…`. |
| After the 1982 append | 19 | `table_join` on link 1 still resolved to revision 1 (cycle 1980), 25 rows, `recheck.unchanged: true`. |
| Evidence | 20, 21 | Wallace reopened source lines from both archives. |

Every ID, count, and digest in Wallace's final report matches `inspect`.

**Joined example:** `itcont.txt` line 5 of `a670edc1…` (`C00078287|A|Q1||79031231889|15||BLANCHARD, JOHN A|…|03201979|200|…`) links to `cm.txt` line 2267 of `5a51d65f…` (`C00078287|CNA CITIZENS FOR GOOD GOVERNMENT|…`). The same committee in cm82 line 1908 is `CNA FINANCIAL CORPORATION CITIZENS FOR GOOD GOVERNMENT`. The pinned 1980 result still gives the 1980 name. Both lines were reopened after Wallace exited with `grundyoke call fec_source_lines`, and the header with `grundyoke artifact get blake3:2e02485a…`. Retrying the 1980 publication returned revision 1 with `existing: true`.

### Earlier Wallace runs (kept as evidence about the model and tools)

| Run | Code | Outcome |
| --- | --- | --- |
| 1 | Before `cargo fmt` changed `lines.rs` (normalizer `8f75fe02…`) | Complete and correct, with an accurate report. Wallace's INDIV proposals were rejected twice (nullable `CMTE_ID`; `TRANSACTION_AMT` precision, with 22,069 profiled values violating it) and corrected. It also called the legacy `fec_import`. The receipts pin a normalizer that the committed source no longer produces, which is why the later runs were needed. |
| 2 | Final normalizer | Work complete and correct, but the final answer was empty and the run was recorded `completed`. The Wallace change below now fails such runs. |
| 3 | Final normalizer | Accurate report, but the 1982 Committee Master was published as a 1,000-row sample (`full` omitted, default applied), and Committee Master revision 1 was linked to itself. `fec_publish_table` now requires explicit coverage, and `table_link` refuses identity links. |
| 4 | Final code | Work complete and correct. A cross-cycle link attempt was refused as designed. The run failed visibly: "the model ended without a final report". Ollama logged `n_tokens = 32767, truncated = 1`, so the 32,768-token context was exhausted. |
| 5 | Final code, temporary second Ollama server with `OLLAMA_CONTEXT_LENGTH=65536` | Clean (above). The final request used 33,379 tokens. |

The operator's Ollama service is configured for 32,768 tokens, which is too small for this objective with this model. The service configuration was not changed.

### Human path and failure checks (`grundyoke call`, separate state)

- A deliberately wrong Committee Master proposal was rejected with exactly its errors: `CMTE_ID` as integer, `CMTE_NM` required, `CMTE_ZIP` width 5. Publishing under it was denied by the dataset policy ("requires a table definition that passed validation").
- Full publication without `--allow-full-import` was denied. `operation: replace` and `operation: delete` were denied ("dataset history is append-only"). A link from INDIV 1980 to Committee Master 1982 was refused as cross-cycle.
- After the normalizer revision changed, republishing cm80 appended revision 4 for cycle 1980. Revision 1 is unchanged, and link 1 still pins it with an unchanged digest. A retry returned revision 4 with `existing: true`.
- **Full historical join:** publishing all of `itcont.txt` took 9.8 s at 61 MB peak RSS and produced revision 5 with 308,696 rows. Linking it to cm80 took 1.4 s: 308,696 left rows, 308,686 matched, and 10 unmatched across `C00109298`, `C00115766`, and `C00144170`. These figures match the source check above. The SQLite file grew by about 76 MB.
- `cargo fmt --check`, `cargo clippy --workspace --all-targets -D warnings`, and `cargo test --workspace` pass (all `--locked --offline`). New unit tests cover: row validation and definition shape (`sact`); documentation parsing (`cruntime`); the dataset policy (`crules`); and, in `cpm` against the real schema, idempotent publication, rollback on a duplicate key, malformed value, or wrong field count, append of a changed source, trigger refusal of updates and deletes, policy refusal of overwrite and unvalidated definitions, and link counts, misses, and pinning.

### Not verified or still open

- Malformed rows and duplicate keys in a real FEC archive were exercised only with in-memory fixtures. No official file contains them.
- The DuckDB/Parquet prototype and the modern-cycle benchmark were not started. The measurements above are for the 1980 cycle in SQLite only.
- Wallace's reliability with this model: two of five runs ended without a report because the context was exhausted. Wallace has no context management yet (invariant 02, ARCHITECTURE §10).
- No human approval gate exists for definitions. "Validated" means only that every deterministic check passed.
- Only the 1980 and 1982 cycles were exercised. The description pages are parsed with a regular expression over their first table, and a layout change becomes a visible `fec_documentation` failure.

## Typed DuckDB follow-up

The project lead chose named typed dataset tables in embedded DuckDB, with the operational records in SQLite. See [decision 0006](../../decisions/0038-datasets-queries-and-results.md) for the implemented storage layout, commit order, and audit workflow. The earlier verification above describes the original JSON-backed proof.

- A fresh Wallace run with the existing Qwen 3.5 9B endpoint discovered documentation, fetched and profiled Committee Master, proposed the 15-field definition, and published all 7,884 records as `fec_committee_master_r1`. Run 1, definition 1, and revision 1 were reopened after exit. DuckDB SQL reopened committee `C00078287` and its recorded name at line 2267, and `fec_source_lines` reopened that exact retained line.
- The human CLI replay published 7,884 and 8,291 Committee Master rows across the two cycles, linked the 25-row INDIV sample, and reproduced the pinned 1980 link after appending 1982. The full historical INDIV join retained all 308,696 contributions, with 308,686 matches and 10 unmatched. New publications left the SQLite JSON row table empty. The standalone DuckDB CLI verified `DECIMAL(14,2)` for amount, `DATE` for the transaction date, and `HUGEINT` for the documented 19-digit record number.
- A one-row Grundyoke page from the full historical link took about 76 ms on the development machine. A separate `verify:true` request reproduced the full link digest on a migrated copy of the old JSON proof. These checks use historical data. Throughput, memory, and spill behavior on a contemporary cycle remain unmeasured.
- Workspace tests, Clippy with warnings denied, formatting, and the application build passed with the pinned DuckDB library.
