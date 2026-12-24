# Roadmap

Implementation sequencing: what comes next and what it depends on. This is a proposal kept current by agents; **the human lead sets priorities**. Decisions live in [../decisions/](../decisions/README.md), and the work itself in [../plans/](../plans/README.md). Update this file when a plan starts, finishes, or changes order.

Last updated 2026-12-24.

## Awaiting the lead's review

| Item | What is needed |
|---|---|
| [0024](../decisions/0024-smackstation-service-and-wake.md) ([plan 0022](../plans/completed/0022-smackstation-service-and-wake.md)) | Review the systemd user unit, the sleep inhibitor during runs, and Wake-on-LAN. They are deployed on Smackstation and verified. Optionally enable lingering (`sudo loginctl enable-linger smackman`) so `serve` starts without a login session. |
| [0021](../decisions/0021-documentation-structure-and-completion-evidence.md) | Review the docs structure and agent checks; confirm the implementation statuses in the decision index. |
| [0023](../decisions/0023-hard-coding-review.md) ([plan 0019](../plans/active/0019-gemini-handoff.md#task-4-inventory)) | Approve retiring `fec_import` (tables kept readable), ceilings as host configuration with today's defaults, and where FEC dataset specs live: (a) compiled data (recommended), (b) operator file, or (c) inferred from the FEC catalog. |
| Wallace corrupting counts on aggregated results ([plan 0010](../plans/active/0010-wallace-investigation-views.md)) | Choose: a stronger model, the source result's SQL in query responses, or a deterministic check before `view_save` (needs its own record under 0020). Run 19 showed qwen3:32b-8k does it too. |

## Next, in proposed order

**Next session (2026-12-24): [documents — retrieve, OCR, extract and search](../plans/active/0008-unstructured-retrieval.md).** The lead chose to expand capability. Start with slice 0, a Proposed record for the text format, derivation links, search index and where OCR runs, and stop for review. Then build in order: `artifact_read`, a PDF text-layer component, search, OCR (measure inside a component first), and Wallace end to end.

[Context, reruns, notes and temperament](../plans/active/0018-context-notes-temperament.md) include a [real-model handoff and replay](../plans/active/0018-context-notes-temperament.md#thread-context-acceptance) under accepted decision 0018. The [fixture experiment](../experiments/E-0001-temperament.md) tests selection only. Decision 0015 is accepted. Labeled outcomes and real model validation remain open.

- [Claude, 3 then 7](../plans/active/0020-claude-handoff.md): catalog isolation (3) is verified and is on branch `isolation`. Capability sources (7): [0022](../decisions/0022-capability-sources-component-only.md) accepted 2026-12-23. The [local source slice](../plans/completed/0021-capability-sources.md#verification) is verified on `capability-sources` and can publish the documents plan’s PDF extractor. Remote transport, revocation and key rotation remain deferred.
- [4 then 5](../plans/active/0019-gemini-handoff.md), handed from Gemini to Claude on 2026-12-23 and worked on branch `isolation`: the 0020 hard-coding review (4) is inventoried. The preamble no longer names a source, and the remaining changes are Proposed in [0023](../decisions/0023-hard-coding-review.md). The external service path is removed (5) and [verified](../plans/active/0019-gemini-handoff.md#task-5-evidence).

## Backlog

[0003 FEC INDIV through Vact](../plans/backlog/0003-fec-indiv-through-vact.md), [0006 full-cycle donor ranking](../plans/backlog/0006-full-cycle-donor-ranking.md).

Closed 2026-12-24 at the lead's direction: [0002 reuse Vact and Sact](../plans/completed/0002-reuse-vact-and-sact.md) (slice 4 withdrawn under 0016), [0004 FEC committee history](../plans/completed/0004-fec-committee-history.md) (its modern-cycle benchmark moves to 0006), [0007 query and run inspection](../plans/completed/0007-query-and-run-inspection.md) (extended by 0009 and 0019), [0009 saved results and query executors](../plans/completed/0009-saved-results-and-query-executors.md) (views built in 0010/0016; linked sources in 0019; isolation in 0018/0020), and [0014 remote Wallace execution](../plans/completed/0014-remote-wallace.md) (extended for threads under 0018; its systemd and wake items done under [0024](../decisions/0024-smackstation-service-and-wake.md)). Also [0017 thread controls](../plans/completed/0017-thread-controls.md) and [0022 Smackstation service and wake](../plans/completed/0022-smackstation-service-and-wake.md).

## Invariant gaps

See the [check map](../invariant-checks.md). Explicit intentions (03) remain open. Human revision (11) now covers notes, with finding revision still pending.
