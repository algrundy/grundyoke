# Roadmap

Implementation sequencing: what comes next and what it depends on. This is a proposal kept current by agents; **the human lead sets priorities**. Decisions live in [../decisions/](../decisions/README.md), and the work itself in [../plans/](../plans/README.md). Update this file when a plan starts, finishes, or changes order.

Last updated 2026-12-23.

## Awaiting the lead's review

| Item | What is needed |
|---|---|
| [0018](../decisions/0018-thread-centric-analytics.md) slice 1 ([plan 0015](../plans/active/0015-threads.md)) | Review the implementation; accept 0018 or change it. |
| [0021](../decisions/0021-documentation-structure-and-completion-evidence.md) | Review the docs structure and agent checks; confirm the implementation statuses in the decision index. |
| Wallace corrupting counts on aggregated results ([plan 0010](../plans/active/0010-wallace-investigation-views.md)) | Choose: a stronger model, the source result's SQL in query responses, or a deterministic check before `view_save` (needs its own record under 0020). Run 19 showed qwen3:32b-8k does it too. |

## Next, in proposed order

1. **0018 slice 5, first part: the desktop thread viewer** ([plan 0016](../plans/active/0016-thread-viewer.md)). Moved ahead by the lead on 2026-12-23: threads on the left, views grouped by thread, thread summaries saved as views, runs on the right. Profile controls stay for later. Needs a 0018 amendment for summaries as views first.
2. **0018 slice 2: rolling context and reruns.** Depends on slice 1. Makes threads carry their history and gives controlled model comparisons.
3. **0018 slice 3: the notepad and leaving notices.** Depends on slice 2.
4. **0018 slice 4: catalog isolation.** Can follow slice 1 directly if experiments need it sooner.
5. **0018 slice 5, rest: profile controls, labels and renaming in the desktop.**
6. **0020 follow-up review** of existing hard-coding (preamble FEC sentences, `fec_import`, `max_rows` defaults, prefix-default publication, `sact::query` constants, `sact::Dataset` variants).
7. **0016: remove the external Sact service path.**
8. **0015 temperament**, after 0018's profiles exist and `preference` is reachable by Wallace (0010). Implementation and experimental validation are separate milestones.
9. **0013 capability registry** (design only so far).

## Backlog

[0003 FEC INDIV through Vact](../plans/backlog/0003-fec-indiv-through-vact.md), [0006 full-cycle donor ranking](../plans/backlog/0006-full-cycle-donor-ranking.md), [0008 unstructured retrieval](../plans/backlog/0008-unstructured-retrieval.md).

## Invariant gaps

From [../invariant-checks.md](../invariant-checks.md): 03 (intentions are explicit) and 11 (humans revise Wallace's work) have no checks because the features do not exist yet. 0018 slices 2–3 address parts of both.
