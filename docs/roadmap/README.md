# Roadmap

Implementation sequencing: what comes next and what it depends on. This is a proposal kept current by agents; **the human lead sets priorities**. Decisions live in [../decisions/](../decisions/README.md), and the work itself in [../plans/](../plans/README.md). Update this file when a plan starts, finishes, or changes order.

Last updated 2026-12-23.

## Awaiting the lead's review

| Item | What is needed |
|---|---|
| [Desktop controls and model default](../plans/active/0017-thread-controls.md) | Tested locally. Verify a successful 32B request on Smackstation when reachable. |
| [Desktop viewer](../plans/completed/0016-thread-viewer.md#verification) | Verified on Smackstation 4810. Review the Fifth review amendment and branch `thread-viewer`. |
| [0018](../decisions/0018-thread-centric-analytics.md) slice 1 ([plan 0015](../plans/active/0015-threads.md)) | Review the implementation; accept 0018 or change it. |
| [0021](../decisions/0021-documentation-structure-and-completion-evidence.md) | Review the docs structure and agent checks; confirm the implementation statuses in the decision index. |
| [0018](../decisions/0018-thread-centric-analytics.md#slice-4-catalog-isolation-directed-2026-12-23-through-plan-0020) slice 4 ([plan 0020](../plans/active/0020-claude-handoff.md#task-3-evidence)) | Confirm the readings: views are not opened across threads, saved queries are thread work, and the version-number leak is accepted or gets a record. |
| [0022](../decisions/0022-capability-sources-component-only.md) | Review the signed index format, adoption of manual IDs, sync as recorded runs, and the first slice's scope before implementation. |
| Wallace corrupting counts on aggregated results ([plan 0010](../plans/active/0010-wallace-investigation-views.md)) | Choose: a stronger model, the source result's SQL in query responses, or a deterministic check before `view_save` (needs its own record under 0020). Run 19 showed qwen3:32b-8k does it too. |

## Next, in proposed order

[Context, reruns, notes and temperament](../plans/active/0018-context-notes-temperament.md) have local evidence. Run the handoff and model-comparison trials on an isolated state when Smackstation returns. The [fixture experiment](../experiments/E-0001-temperament.md) tests selection only. Decision 0015 is accepted. Labeled outcomes and real model validation remain open.

- [Claude, 3 then 7](../plans/active/0020-claude-handoff.md): catalog isolation (3) is verified on branch `claude-catalog-registry`. Capability sources (7) has its design review written as Proposed [0022](../decisions/0022-capability-sources-component-only.md). Its first slice waits for that review and for Gemini's 0016 removal of the shared registration code.
- [Gemini, 4 then 5](../plans/active/0019-gemini-handoff.md) covers 0020 hard-coding review followed by 0016 service removal. Coordinate shared registration changes before registry work.

## Backlog

[0003 FEC INDIV through Vact](../plans/backlog/0003-fec-indiv-through-vact.md), [0006 full-cycle donor ranking](../plans/backlog/0006-full-cycle-donor-ranking.md), [0008 unstructured retrieval](../plans/backlog/0008-unstructured-retrieval.md).

## Invariant gaps

See the [check map](../invariant-checks.md). Explicit intentions (03) remain open. Human revision (11) now covers notes, with finding revision still pending.
