# 0034 — Gaps found dogfooding

- Status: **active.** Directed by the lead, 2026-12-30.
- Owner: development agent, with the lead reviewing.
- Decision: [ADR 0034](../../decisions/0034-gaps-found-dogfooding.md) (Accepted). Documents: [ADR 0028](../../decisions/0028-retained-document-retrieval.md) (Accepted) and [plan 0008](0008-unstructured-retrieval.md).

## Slices

The lead moved documents and search up on 2026-12-30. The order is the agent's proposal; slice numbers follow it.

| # | Slice | Status |
|---|---|---|
| 1 | Token counts from a real 16K run, then a visible truncation failure (D4b) | Counts recorded on a real model (run 43, below). The visible truncation failure is built (below), not yet run on Smackstation. |
| 2 | Thread search over retained text ([plan 0008](0008-unstructured-retrieval.md) slice 3), with coverage shown beside the answer (D2) | Search run on a real model (run 43, attempt 218); its result reports what it covered. The desktop display (D2) is [built](#coverage-under-answers-d2), not yet seen on real runs. |
| 3 | OCR (plan 0008 slice 4), then citations end to end through Wallace (slice 5) | Not started |
| 4 | Objective pinning and result shortening (D4c); fewer tools per turn (D4d) if the counts call for it. Earlier if document text overflows the window | Not started |
| 5 | View errors and a filterable `table` view with connection views (D3) | Not started |
| 6 | Operator approval of a whole dataset (D1b), the full-publication benchmark, then the unattended budget (D1c) | Not started |

D5 (16K default) is built. Scope, invariants and alternatives are in the ADR. Each slice is demonstrated on a real model with run IDs recorded here.

## Coverage under answers (D2)

Built 2026-12-31, desktop only: `ui/desktop/electron/coverage.cjs` reads the tool outputs already in the run report. No contract or Rust change.

It covers this run only. An answer that repeats figures from an earlier run of the thread shows "This run read no rows or document text", not that run's coverage. Carrying coverage forward needs the thread's context receipt and is not built.

Checked in a Linux cloud build: 41 desktop tests, the Vite build, and the built page in headless Chrome with made-up receipts. Not checked: Electron, or a real run.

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

## Not verified

The truncation failure on Smackstation, including its Ollama version. Whether 16K stays on the GPU under load.
