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
| Wallace corrupting counts on aggregated results ([plan 0010](../plans/active/0010-wallace-investigation-views.md)) | Choose: a stronger model, the source result's SQL in query responses, or a deterministic check before `view_save` (needs its own record under 0020). Run 19 showed qwen3:32b-8k does it too. |

## Next, in proposed order

Keep each item independently reviewable. For slice 2, first verify deterministic context assembly and exact replay with the recorded profile and preamble. Exercise same-thread follow-ups, an unrelated thread, failures and budget exhaustion before adding notes. For slice 3, distinguish a leaving notice from a successfully recorded note. For slice 4, test both catalog lists and explicit IDs against 0018 §4. Keep temperament implementation and experimental evaluation separate.

1. **0018 slice 2: rolling context and reruns.** Depends on slice 1. Makes threads carry their history and gives controlled model comparisons.
2. **0018 slice 3: the notepad and leaving notices.** Depends on slice 2.
3. **0018 slice 4: catalog isolation.** Can follow slice 1 directly if experiments need it sooner.
4. **0020 follow-up review** of existing hard-coding (preamble FEC sentences, `fec_import`, `max_rows` defaults, prefix-default publication, `sact::query` constants, `sact::Dataset` variants).
5. **0016: remove the external Sact service path.**
6. **0015 temperament**, after 0018's profiles exist and `preference` is reachable by Wallace (0010). Implementation and experimental validation are separate milestones.
7. **0013 capability registry** (design only so far).

## Backlog

[0003 FEC INDIV through Vact](../plans/backlog/0003-fec-indiv-through-vact.md), [0006 full-cycle donor ranking](../plans/backlog/0006-full-cycle-donor-ranking.md), [0008 unstructured retrieval](../plans/backlog/0008-unstructured-retrieval.md).

## Invariant gaps

From [../invariant-checks.md](../invariant-checks.md): 03 (intentions are explicit) and 11 (humans revise Wallace's work) have no checks because the features do not exist yet. 0018 slices 2–3 address parts of both.
