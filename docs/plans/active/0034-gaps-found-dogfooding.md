# 0034 — Gaps found dogfooding

- Status: **active.** Directed by the lead, 2026-12-30.
- Owner: development agent, with the lead reviewing.
- Decision: [ADR 0034](../../decisions/0034-gaps-found-dogfooding.md) (Accepted). Documents: [ADR 0028](../../decisions/0028-retained-document-retrieval.md) (Accepted) and [plan 0008](0008-unstructured-retrieval.md).

## Slices

The lead moved documents and search up on 2026-12-30. The order is the agent's proposal; slice numbers follow it.

| # | Slice | Status |
|---|---|---|
| 1 | Token counts from a real 16K run, then a visible truncation failure (D4b) | Counts recorded on a real model (run 43, below). The visible truncation failure is not built. |
| 2 | Thread search over retained text ([plan 0008](0008-unstructured-retrieval.md) slice 3), with coverage shown beside the answer (D2) | Search run on a real model (run 43, attempt 218); its result reports what it covered. The desktop display (D2) is not started. |
| 3 | OCR (plan 0008 slice 4), then citations end to end through Wallace (slice 5) | Not started |
| 4 | Objective pinning and result shortening (D4c); fewer tools per turn (D4d) if the counts call for it. Earlier if document text overflows the window | Not started |
| 5 | View errors and a filterable `table` view with connection views (D3) | Not started |
| 6 | Operator approval of a whole dataset (D1b), the full-publication benchmark, then the unattended budget (D1c) | Not started |

D5 (16K default) is built. Scope, invariants and alternatives are in the ADR. Each slice is demonstrated on a real model with run IDs recorded here.

## Real-model measurements

2026-12-30, Smackstation, `qwen3:32b-16k`, run 43 (thread 13), extracting and searching a 66-page filing. Tokens per model turn:

| Turn | 1 | 2 | 3 | 4 | 5 | 6 |
|---|---|---|---|---|---|---|
| Input | 6,713 | 7,694 | 8,084 | 8,487 | 8,941 | 12,351 |
| Output | 308 | 353 | 366 | 414 | 808 | 785 |

About 6.7K of 16K is used before any work. One search result of 10 hits added about 3.4K, leaving about 4K at turn 6. This bears on D4c and D4d; search now returns fewer, merged hits.

## Not verified

Whether 16K stays on the GPU under load.
