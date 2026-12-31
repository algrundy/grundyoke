# 0034 — Gaps found dogfooding

- Status: **active.** Directed by the lead, 2026-12-30.
- Owner: development agent, with the lead reviewing.
- Decision: [ADR 0034](../../decisions/0034-gaps-found-dogfooding.md) (Accepted). Documents: [ADR 0028](../../decisions/0028-retained-document-retrieval.md) (Accepted) and [plan 0008](0008-unstructured-retrieval.md).

## Slices

The lead moved documents and search up on 2026-12-30. On 2026-12-31 the lead moved OCR and citations out of this plan, to be done with [plan 0008](0008-unstructured-retrieval.md) (its slices 4 and 5).

| # | Slice | Status |
|---|---|---|
| 1 | Token counts from a real 16K run, then a visible truncation failure (D4b) | Counts recorded on a real model (run 43, below). The truncation failure is built (below), not yet run on Smackstation. |
| 2 | Thread search over retained text ([plan 0008](0008-unstructured-retrieval.md) slice 3), with coverage shown beside the answer (D2) | Search run on a real model (run 43, attempt 218). The desktop display is [built](#coverage-under-answers-d2), not yet seen on real runs. |
| 3 | OCR and citations | Moved to [plan 0008](0008-unstructured-retrieval.md), slices 4–5. |
| 4 | Objective pinning and result shortening (D4c); fewer tools per turn (D4d) if the counts call for it | [D4c built](#long-runs-d4c). D4d not built. |
| 5 | View errors and a filterable `table` view with connection views (D3) | [Built](#table-views-d3). |
| 6 | Operator approval of a whole dataset (D1b), the full-publication benchmark, then the unattended budget (D1c) | [Approval and budget built](#whole-datasets-d1). Benchmark not run. |

D5 (16K default) is built. Scope, invariants and alternatives are in the ADR. Each slice is to be demonstrated on a real model with run IDs recorded here; slices 4–6 have not been.

## Coverage under answers (D2)

Built 2026-12-31, desktop only: `ui/desktop/electron/coverage.cjs` reads the tool outputs already in the run report. No contract or Rust change.

It covers this run only. An answer that repeats figures from an earlier run of the thread shows "This run read no rows or document text", not that run's coverage. Carrying coverage forward needs the thread's context receipt and is not built.

Checked in a Linux cloud build: 41 desktop tests, the Vite build, and the built page in headless Chrome with made-up receipts. Not checked: Electron, or a real run.

## Table views (D3)

Built 2026-12-31. `view_save` takes `kind: "table"` with 1 to 1,000 rows and an optional `columns` list. Errors name the result's columns. The desktop filters (text or a comparison such as `> 100`), sorts, and draws connections from the filtered rows (at most 200). That graph is not saved as a view; saving it, and a general chart spec, are not built.

## Whole datasets (D1)

Built 2026-12-31. The rule is in [`policies/local-imports.star`](../../../policies/local-imports.star).

- A publication with `full: true` that the run is not allowed to make records one **import request** for that exact definition, dataset, cycle, archive and normalizer. Asking again adds none.
- The operator approves or refuses it in the desktop or with `grundyoke imports approve N` / `refuse N`. Decisions are kept as a log and the latest wins. After approval Wallace is asked to try again; nothing resumes on its own.
- `wallace --unattended` with `--unattended-import-mib N` publishes without asking when the archive member is at most N MiB. The default is 0, which allows none. No scheduler or server route starts unattended runs yet.
- The ADR puts the benchmark before the budget. The budget is built but stays off until the benchmark is run and the lead picks a number.

## Long runs (D4c)

Built 2026-12-31 in `wallace` and `cpm`.

- The preamble restates the run's request (first 1,000 characters).
- When the last reply's tokens plus an estimate of the next prompt pass 3/5 of the window, earlier results over 1,500 characters are sent shortened: IDs, counts and coverage stay, long lists and strings are cut. The newest result is always sent whole once.
- `run_inspect` with `attempt` reads one recorded output whole, 4,000 characters at a time. CPM records each cut in `context_cuts`.
- It runs only when the window is known, which means Ollama.

D4d (fewer tools per turn) is not built: run 43 does not show clearly enough that tool schemas dominate.

## Checked 2026-12-31

In a Linux cloud build: the workspace tests, the desktop tests and build, and a `wallace` run against a stand-in model server with a 4,000-token window. There a whole import was refused, approved with `grundyoke imports`, and published on the next run, and `context_cuts` recorded results cut from about 1,760 to 1,000 characters. The table view and approval card were screenshotted from the built page with a stubbed bridge. Not checked: a real model, Electron, the server routes, or Smackstation.

## Real-model measurements

2026-12-30, Smackstation, `qwen3:32b-16k`, run 43 (thread 13), extracting and searching a 66-page filing. Tokens per model turn:

| Turn | 1 | 2 | 3 | 4 | 5 | 6 |
|---|---|---|---|---|---|---|
| Input | 6,713 | 7,694 | 8,084 | 8,487 | 8,941 | 12,351 |
| Output | 308 | 353 | 366 | 414 | 808 | 785 |

About 6.7K of 16K is used before any work. One search result of 10 hits added about 3.4K, leaving about 4K at turn 6. This bears on D4c and D4d; search now returns fewer, merged hits.

## The truncation failure (D4b)

Built 2026-12-30 in `wallace`. A count taken after truncation describes the cut prompt, so it does not try to detect a cut; it prevents one:

- Each request sends `truncation: disabled`. Ollama 0.40.16 and newer then refuses an oversized prompt, and the run fails saying what to do.
- Older Ollama ignores the field and drops the oldest messages, so a run against it fails before its first model call.
- A reply whose input plus output reaches the model's `num_ctx` ends the run, after its counts are recorded. Ollama can otherwise shift old tokens out while writing.

The version and `num_ctx` come from Ollama's `/api/version` and `/api/show` at `OPENAI_BASE_URL`. Another server, or a model tag that sets no `num_ctx`, gets only the first protection.

Checked in a Linux cloud build against a stand-in server: a normal reply, a full window, a refusal and an old version. The refusal by a real Ollama was read in its source (commit `e968efb6`), not observed.

## Note loop on the real model

2026-12-31, Smackstation, run 47 (thread 15), "who is the current CEO of C.H. Robinson". Four `sec_company_concept` calls failed, then 11 of the next 12 calls were `note_write` failures. Wallace alternated between citing nothing and citing the attempt ID from its last error, because it is never told its own run ID. Input grew from 7.4K to 16.1K tokens over 17 turns, and the last reply went past a 16K window.

Fixed: a note that cites nothing now cites the current run, and the refusal for a wrong ID says what to pass. Still open:

- Nothing stops a run that keeps making a call CPM refuses. The two-try limit covers only calls the runtime refuses before CPM.
- D4c shortens tool results only. Here the growth was the model's own turns, about 550 tokens each.

## Not verified

The truncation failure on Smackstation. The D1b full-publication benchmark (time, disk, peak memory, query time). Whether 16K stays on the GPU under load.
