# Gemini assignment — 4 then 5

- Status: **completed.** Closed 2026-12-29: the lead judged this complete. Items listed as not verified stay unverified. History: On 2026-12-23 the human lead handed this assignment to Claude, working on the `isolation` branch rather than a `gemini-config-services` worktree. Plan 0020's commits (catalog isolation, the 0022 proposal) are on the same branch, so "leave Claude's catalog filters and registry alone" holds by construction. Progress and evidence are below the assignment.

Start from the local `thread-viewer` tip including plan 0018 in a separate worktree on `gemini-config-services`. Read AGENTS.md and follow its reading order, checks and decision threshold. Do not push, merge, deploy or change live state. Leave Claude's catalog filters and registry alone. Record progress and evidence here, one commit per reviewable change.

## 4. Review hard-coded behavior under [0020](0020-transient-data-configurable-tools.md)

1. Inventory every follow-up at the end of the decision. Record file and symbol, current behavior, owner and rationale. Separate safeguards, operator choices and decisions Wallace can make from returned metadata. Read 0008, 0009 and 0019 before changing queries.
2. Start with FEC wording in `crates/wallace/src/lib.rs`. Move source-specific guidance to capability descriptions or metadata. Preserve the quoted-history and handoff instructions. Demonstrate a non-FEC question and an FEC one. Confirm new preamble digests and unchanged old receipts.
3. Review legacy `fec_import` against the generic publication path, prefix defaults and `sact::Dataset` variants. Trace consumers and retained state before removing anything. Then handle `max_rows` defaults and `sact::query` constants with the same criteria. Keep full-import consent, coverage disclosures, parser guards, policy and resource ceilings intact. Test omitted, explicit, invalid and over-limit inputs. Stop for a Proposed ADR review on any new configuration contract or changed authority.

## 5. Retire external Sact services under [0016](../../decisions/0016-retire-external-sact-services.md)

Follow the record's removal checklist across capability, cruntime, CPM, crules, policies, CLI, sact contracts and MCP discovery. Preserve internal Sact, signed Wasm components and historical inspection. Capture a disposable old service receipt before removal. Verify it still opens through run_inspect, registration and discovery are gone, and an approved component still works over MCP. Mark the native-service runbook historical and update services/README.md. Coordinate shared registration and contract changes with Claude before editing them. A listed check may only be retired under the repository decision rules.

## Verification to return

For 07–10, 13–17, 21, 24 and 25 map the relevant checks in [invariant checks](../../invariant-checks.md). Run both Python fitness scripts, workspace check, Clippy and tests, desktop tests/build if affected and the thread memory smoke test. Update the index, roadmap, architecture and runbooks. Return local commits, commands and host, demonstration IDs, remaining hard-coded values with reasons, decision gates and anything unverified.

## Task 4 inventory

Every follow-up 0020 lists, with what else the review found. **Category** says who should decide the value:

- **Safeguard**: it serves an invariant that 0020 allows to stay fixed.
- **Operator**: the operator or the deployment should decide it, as configuration.
- **Wallace**: Wallace can decide it from returned metadata.

| Follow-up | File and symbol | Current behavior | Owner | Category and rationale | Handling |
|---|---|---|---|---|---|
| FEC wording in the preamble | `crates/wallace/src/lib.rs` `PREAMBLE` | Named FEC `NAME` and `TRANSACTION_AMT`, an SEC reporting rule, the FEC table-definition procedure, and `fec_import` | `wallace` | Wallace: column meanings come from the catalog's documented titles and from each tool's description | **Done** (below). Moved to the `fec_search`, `fec_propose_table`, `fec_import` and `sec_company_concept` descriptions. The preamble keeps a general rule. |
| Residual source vocabulary | `PREAMBLE`, `cpm::datasets` catalog JSON (`cycle`) | A revision's scope is called a "cycle" in the preamble and in catalog keys | `cpm` | Generic mechanism with an FEC name. Renaming the keys changes the catalog contract | Left as is. Noted in [0023](../../decisions/0023-hard-coding-review.md). |
| `fec_import`'s fixed INDIV table | `sact::Capability::Import`, `ImportArgs`, `ImportReceipt`; `cpm::local` `Capability::Import`; `cruntime::fec::import`; `components/fec-indiv`; CLI `--component` | Loads the 21 INDIV fields, plus `amount_cents` and `source_line`, into the fixed SQLite table `fec_indiv` through a WASM normalizer. Nothing reads that table | `cruntime::fec`, `cpm` | Legacy. `fec_publish_table` does the same through a checked definition, typed DuckDB storage and explicit coverage | Proposed removal in [0023](../../decisions/0023-hard-coding-review.md). Tables `fec_imports` and `fec_indiv`, and old `fec_import` attempts, stay readable. |
| Silent sample default | `cpm::local::row_limit`, `sact::DEFAULT_SAMPLE_ROWS` (1000) | `fec_import` without `max_rows` keeps a 1000-row prefix. `fec_publish_table` already refuses an omitted coverage | `cpm` | Violates "whole unless narrowed". The receipt does state it | Removed with `fec_import` (0023). Pinned by `publication_row_limits_default_bound_and_refuse`. |
| Prefix publication without a stated reason | `fec_publish_table`, `crules::decide`, `policies/local-fec.star` | A full publication needs the operator's full-import grant (`--full`), otherwise it is a prefix of at most 100,000 rows | `crules`, `cpm` | Safeguard (13): a full import is an operator grant. The 100,000 ceiling is an operator choice | The reason is now stated in 0023. The ceiling becomes configuration under 0023. Full-import consent is unchanged. |
| `max_rows` defaults suggested to the model | `DatasetQueryArgs` (100, or 10 with save, max 1000), `ProfileArgs` (10,000 / 100,000), `JoinArgs` (25 / 100), `SourceLinesArgs` (1 / 50), `ResultPageArgs` (100 / 1000), run, thread and view listings | Defaults apply when omitted. Values over the maximum are refused and recorded, never clamped | `sact`, `cpm` | A default is Wallace's to choose and is advertised in the schema. A maximum is a safeguard (08) | Defaults stay documented defaults. Maximums become configuration under 0023. Pinned by `query_rows_and_timeouts_default_bound_and_refuse`. |
| Limits held as code constants | `sact::query` (`MAX_QUERY_ROWS`, `MAX_QUERY_TIMEOUT_SECONDS`, `MAX_QUERY_SQL_BYTES`, `MAX_SAVED_RESULT_ROWS`, `MAX_SAVED_RESULT_BYTES`, `MAX_RESULT_PAGE`); `cruntime::analytical::query` (`MEMORY_LIMIT` 1 GB, `THREADS` 4, `MAX_RESULT_BYTES` 32 KiB) | Fixed per build. Every query receipt records them under `limits` | `sact`, `cruntime` | Safeguards (08, host protection), but the values are operator choices | Proposed as operator configuration that defaults to today's values (0023). |
| `sact::Dataset` variants and FEC `Spec`s | `sact::Dataset`, `cruntime::fec::archive::spec`, `cruntime::fec::table_name` | A new FEC bulk dataset needs a new enum variant and a new `Spec` in code | `sact`, `cruntime::fec` | Source knowledge, so configuration rather than code | Proposed in 0023 as a dataset table the FEC tooling reads, with the lead choosing among the options. |
| Other fixed bounds found | `cruntime::sec` (`MAX_RESPONSE` 8 MiB, `MAX_OBSERVATIONS` 20); `cruntime::fec::archive` (`MAX_CATALOG_BYTES`, `MAX_MEMBER_BYTES`, the FEC bulk host); `wallace::MAX_TURNS` (40); `serve` request bounds | Fixed | various | Safeguards: response and download bounds (08), a network allowlist (13), and a bound on model round trips | Kept. Each now states its reason in 0023. `MAX_TURNS` is a profile candidate, listed as open. |

Parser guards (`cruntime::analytical::guard`), policies, coverage disclosures and full-import consent are safeguards. Nothing in this review changes them.

## Task 4 evidence

### Preamble (step 2)

The preamble no longer names a source. Smackstation (`smackman@192.168.0.73`) ran these steps on a disposable reflink copy of plan 0020's demonstration state (`~/.local/state/grundyoke/config-preamble-demo`), with `qwen3.5:9b`. Script: `~/grundycraft/scratch/config-preamble-demo.sh`. Log: `~/grundycraft/logs/config-preamble-demo.log`.

| Check | Result |
|---|---|
| Old receipts unchanged | Runs 17, 18, 20, 21 and 22 keep preamble `337eee8c4c9f97ac0f6ac2629d8f6596277fe4e8cd0cc57352f9dbfa59aa080d` before and after. Its stored text still hashes to that digest. |
| New preamble digest | `b9e9b2cf8372e1860fb9b68973cbb2bca57f0a1674f10dbcd9f729d3a1d7ac5f`, recorded by runs 23, 24 and 25. Its text mentions none of FEC, SEC, `TRANSACTION_AMT` or `fec_import`. |
| FEC question (thread 3, run 23) | "Which contributor names appear most often in the published individual contributions revision?" Attempt 132 called `dataset_catalog`. Attempt 133 queried revision 1 and saved result 5. The answer gives the five names with counts and sums matching attempt 133 (for example `JEROME, PEGGY`, 573, `102.00`). It states the 100,000-row prefix coverage, and that names are "reported names as written by filers, not identified individuals". It added `$` and thousands separators to the values. |
| Non-FEC question (thread 3, run 25) | "What did Wallace do in run 23?" It reported attempts 132 and 133 in order, both completed, nothing failed, and result 5, from `run_inspect`. Two slips: it said "approximately 2 seconds" for 21:57:48–21:57:56, and "publish" for saving a result. |
| Cross-thread question (thread 4, run 24) | Asked about run 18 from another thread. `run_inspect` refused it ("scoped to the active thread", 0018), and Wallace reported the refusal. It then guessed the run had been "evicted or removed", which the receipts don't say. This is model variance on a question the thread rules refuse, not a preamble change. |

**SEC path** (run later the same day, once the lead had set `SEC_USER_AGENT` in Smackstation's shell; script `scratch/sec-preamble-demo.sh`, logs `logs/sec-preamble-demo.log` and `-2.log`, same state). Both runs record preamble `e9a5b045…9acd`, the task 5 text, which carries the same source-free rule.

| Run | Result |
|---|---|
| 26 (thread 5) | Asked for C.H. Robinson's FY2023 `Revenues`. Attempts 150–154 and later fetched and retained the Company Concept response (`blake3:0e679cf3…a6f8`) and correctly returned `matched: 0`: the retained file holds `Revenues` facts only for fiscal years 2009–2018, after which the issuer tagged revenue under another concept. The question named the wrong concept. Wallace reported no match honestly, but then guessed at reasons, one of them false (that the FY2023 10-K might not be available yet). It also repeated the same call about ten times and sent the CIK as the string `"1.043277e+06"` 25 times; each such call was refused by the argument schema and recorded as a failed attempt (16). |
| 27 (thread 6) | Same question with concept `RevenueFromContractWithCustomerExcludingAssessedTax`. One call, attempt 189, `matched: 3`, retained source `blake3:5fd6b926…953f`. The answer gives `$17,596,443,000` and the three 10-K accessions `0001043277-24-000011`, `-25-000012` and `-26-000009`, all matching the receipt's exact value `17596443000`. It did not cite the retained source digest, which the tool's description asks for. |

### Limits (step 3, before any change)

`crates/cpm/src/bounds.rs` pins today's behavior through the calls Wallace's tools make:

- `query_rows_and_timeouts_default_bound_and_refuse`:
  - Omitted `max_rows` shows 100 rows (10 with `save`, which keeps all 300).
  - Omitted `timeout_seconds` is 30 s.
  - Explicit values are used and recorded under `limits`.
  - `0`, `1001`, `0 s`, `121 s` and `-1` are refused and recorded as failed attempts.
- `publication_row_limits_default_bound_and_refuse` covers the shared publication row limit: omitted, explicit, the maximum, `0`, `100001`, and `full` with `max_rows`.

Both pass in `cargo test --workspace` on Smackstation (95 passed, 0 failed; `~/grundycraft/logs/claude-test-3.log`).

Everything else in step 3 changes an MCP contract or adds a configuration contract, so it stops at [Proposed 0023](../../decisions/0023-hard-coding-review.md) for review.

## Task 5 evidence

The external service path was removed under [0016](../../decisions/0016-retire-external-sact-services.md#removal-directed-2026-12-23-through-plan-0019), following its checklist. Smackstation, branch `isolation`, disposable checkout `~/grundycraft/grundyoke-claude`.

**An old receipt, captured before removal.** No state on Smackstation had ever recorded a service call, so one was made with the pre-removal binary (kept as `~/grundycraft/bin/grundyoke-pre-0016`). It ran on `~/.local/state/grundyoke/service-retire-demo`, a reflink copy of `capability-e2e`.

- **Services used.** A stand-in service speaking protocol version 1 (`~/grundycraft/scratch/service-retire/echo_service.py`, which returns its input object), with a loopback S3 from `moto` in a scratch venv. MinIO images are no longer public on Docker Hub or quay.io.
- **Steps.** `register-service` registered `sact_echo` 0.0.1 (binding `blake3:f0e3bf79…68f1ec`).
  - Run 3, attempt 3: a failed call (the stand-in's first version crashed).
  - Run 4, attempt 4: a completed call. Input and output `blake3:decd180d…e06c`, idempotency key `codiak-866f0b4b…6469`.
- **Before views.** `tools/list` listed `sact_echo` with `execution: service`. `run_inspect` and `inspect` output was saved.
- **Afterwards.** Both servers were stopped and the ports closed.
- **Files.** Script `scratch/service-retire/capture.sh`. Logs `logs/service-retire-capture-2.log` and `logs/service-retire-verify.log`.

**After removal, on the same state:**

| Check | Result |
|---|---|
| Old receipt through `run_inspect` | Runs 3 and 4 identical to before except `as_of`. Run 4 reports attempt 4 (`sact_echo`, completed) with its output digest as a reference. |
| Old receipt through `grundyoke inspect` | Byte-identical. `service_call` still shows binding digest, input and key, and the retired policy's source still resolves. |
| Registration gone | `grundyoke register-service` is now an unrecognized subcommand. |
| Discovery gone | MCP `tools/list` (run 6) has no `sact_echo`. The only registered tool is `virgil_csv-to-json` (`execution: component`). |
| Retired name | `tools/call sact_echo` returns `isError`, "unknown Grundyoke capability sact_echo" (run 7). No attempt is recorded, which is how any unknown name behaves. |
| Approved component over MCP | `virgil_csv-to-json` completed (run 6, attempt 5), with output `blake3:06cd4767…3f9c`, 2 records. The `tests/vact-csv-to-json/mcp_client.py` suite passed all four checks (`--calls 2 --sequential`). |
| Wallace with the component | Run 9 (new thread 1, `qwen3.5:9b`) called `virgil_csv-to-json` (attempt 8) and reported attempt 8, release `virgil.csv-to-json@0.2.0`, and output `06cd4767…`. It recorded preamble `e9a5b045e6be3f38a1524134d50a340b5524ecb4d5168a51d39df740e9979acd`, the post-removal text, which no longer mentions services. |

Regression test: `a_retired_service_call_stays_readable_and_is_not_served` writes rows in the removed code's shape (copied from run 4) and checks `inspect`, `run_inspect` and the tool list.

## Verification summary

**Host and commands.** Mac (`cargo check --workspace --all-targets`, `cargo clippy --workspace --all-targets`, both clean; `python3 scripts/check-crate-edges.py`: 12 crates, 0 violations; `python3 scripts/check-doc-links.py`: 0 broken). Smackstation (`cargo test --workspace` with `DUCKDB_DOWNLOAD_LIB=1` and `LD_LIBRARY_PATH=$PWD/target/debug/deps`: 94 passed, 0 failed, `logs/claude-test-5.log`; `python3 scripts/check-thread-memory.py`: exit 0, replay digest `effc9875…9248` as before). `cargo check -p cpm` now also builds on its own. The desktop is unaffected: no UI file and no CLI argument it uses changed. Its tests mention `fec_import` only as fixture text. `cd ui/desktop && npm test` on the Mac (Node 26.7.0): 22 passed.

| Invariant | Checks for this work |
|---|---|
| 07 Deterministic work outside the model | Unchanged. The FEC table procedure moved to `fec_propose_table`'s description, and checks still decide. |
| 08 Data out of model context | `query_rows_and_timeouts_default_bound_and_refuse` pins response rows, the save preview and timeouts. |
| 09 Observable work | Every refused argument is a recorded failed attempt (bounds test). Preamble digests recorded per run (runs 23–27, 9). |
| 10 Humans first-class | Unchanged. The same tools over MCP and CLI. `register` remains the operator's registration path. |
| 12 History preserved | Old preamble `337eee8c…` unchanged on runs 17–22. `a_retired_service_call_stays_readable_and_is_not_served`. Runs 3 and 4 identical through `run_inspect` and `inspect`. |
| 13 Authority with the human | Full-import consent, policies and the guard are unchanged. 0023 keeps ceilings out of Wallace's reach. |
| 14 Evidence vs inference | Run 23 described names as reported, not identified people. Run 24 shows a model guess after a refusal (recorded above). |
| 15 Traceable findings | Run 23's figures match attempt 133. Run 27's figure and accessions match attempt 189. Run 9's output digest matches attempt 8's receipt. |
| 16 Visible failure | Over-limit and invalid values are recorded as failed attempts, never clamped. Failed service attempt 3 stays readable. |
| 17 User-facing path | Wallace runs 23, 25, 26, 27 and 9, the MCP `tools/list` and `tools/call` checks, and CLI `inspect`. |
| 21 Vertical slices | The removal was verified from CLI and MCP through receipts. 0023's follow-up names its own end-to-end checks. |
| 24 Decisions first | Contract and configuration changes stopped at Proposed 0023. The removal was directed while 0016 was Proposed, and the record says so. The lead accepted 0016 afterwards. |
| 25 Configurable tools | The preamble names no source. Remaining fixed values each state a reason (inventory and 0023). |

**Decision gates for the lead.**

- [0023](../../decisions/0023-hard-coding-review.md): retire `fec_import`, ceilings as host configuration, and where FEC dataset specs live.
- ~~Accepting [0016](../../decisions/0016-retire-external-sact-services.md)~~: accepted by the lead on 2026-12-23, with a note that a future service could be a local daemon with a component as its routine.

**Not verified.**

- The SEC path with a model that keeps argument types straight. qwen3.5:9b sent the CIK as a string in run 26, and the schema refused it each time.
- A real Sact service. The receipt came from a stand-in that speaks the protocol, against `moto` rather than MinIO.
- The desktop against a state with service receipts.
- The live server on port 4810, which is not deployed (no live-state changes).
