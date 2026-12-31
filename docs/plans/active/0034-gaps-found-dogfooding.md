# 0034 — Gaps found dogfooding

- Status: **active.** Directed by the lead, 2026-12-30.
- Owner: development agent, with the lead reviewing.
- Decision: [ADR 0034](../../decisions/0034-gaps-found-dogfooding.md) (Accepted). Documents: [ADR 0028](../../decisions/0028-retained-document-retrieval.md) (Accepted) and [plan 0008](0008-unstructured-retrieval.md).

## Slices

The lead moved documents and search up on 2026-12-30. The order is the agent's proposal; slice numbers follow it.

| # | Slice | Status |
|---|---|---|
| 1 | Token counts from a real 16K run, then a visible truncation failure (D4b) | Counts built, not yet run on a real model. |
| 2 | Thread search over retained text ([plan 0008](0008-unstructured-retrieval.md) slice 3), with coverage shown beside the answer (D2) | Search built, not yet run on a real model; its result reports what it covered. The desktop display (D2) is not started. |
| 3 | OCR (plan 0008 slice 4), then citations end to end through Wallace (slice 5) | Not started |
| 4 | Objective pinning and result shortening (D4c); fewer tools per turn (D4d) if the counts call for it. Earlier if document text overflows the window | Not started |
| 5 | View errors and a filterable `table` view with connection views (D3) | Not started |
| 6 | Operator approval of a whole dataset (D1b), the full-publication benchmark, then the unattended budget (D1c) | Not started |

D5 (16K default) is built. Scope, invariants and alternatives are in the ADR. Each slice is demonstrated on a real model with run IDs recorded here.

## Not verified

A real-model run with token counts; 16K on the GPU under load.
