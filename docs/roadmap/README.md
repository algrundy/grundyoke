# Roadmap

Implementation sequencing: what comes next and what it depends on. This is a proposal kept current by agents; **the human lead sets priorities**. Decisions live in [../decisions/](../decisions/README.md), and the work itself in [../plans/](../plans/README.md). Update this file when a plan starts, finishes, or changes order.

Last updated 2026-12-27.

Feature work is paused at the lead's direction, except the two plans below. [0029](../decisions/0029-stabilize-existing-workflows.md) lists the evidence for resuming the rest.

## Active: source capabilities out, schemas in

Accepted 2026-12-27.

1. [Plan 0024](../plans/active/0024-source-capabilities-leave.md), decision [0030](../decisions/0030-source-capabilities-leave-grundyoke.md): code that names a source moves to `grundy-barn`. The cleanup fixes and the removal of `fec_import` are built. **Next: the shape of the contract additions, for the lead's review**, then SEC.
2. [Plan 0025](../plans/active/0025-wallace-defines-schemas.md), decision [0031](../decisions/0031-wallace-defines-schemas.md), a stretch goal: Wallace defines schemas for data nobody prepared. **Next: review items for rejected proposals**, which needs nothing from plan 0024. The rest follows 0024's generic publication step.

## Awaiting the lead's review

| Item | What is needed |
|---|---|
| [0029](../decisions/0029-stabilize-existing-workflows.md) | Accept or change the record as a whole. §1–4 are built through plan 0024. Its follow-up findings (long built-ins under the CPM lock, cold component compilation) are open. |
| [0021](../decisions/0021-documentation-structure-and-completion-evidence.md) | Review the docs structure and agent checks; confirm the implementation statuses in the decision index. |
| [0023](../decisions/0023-hard-coding-review.md) §2 | Approve ceilings as host configuration with today's defaults. §1 is built and §3 is replaced, both through [0030](../decisions/0030-source-capabilities-leave-grundyoke.md). |
| [0028](../decisions/0028-retained-document-retrieval.md) ([plan 0008](../plans/active/0008-unstructured-retrieval.md)) | Review the later slices for search, OCR, and desktop citations. The reader and signed extraction are verified locally. |
| Wallace corrupting counts on aggregated results ([plan 0010](../plans/active/0010-wallace-investigation-views.md)) | Choose: a stronger model, the source result's SQL in query responses, or a deterministic check before `view_save` (needs its own record under 0020). Run 19 showed qwen3:32b-8k does it too. |

Proposed 2026-12-29 and waiting on choices: [0034](../decisions/0034-gaps-found-dogfooding.md) (dogfooding gaps, the next stabilization work), [0035](../decisions/0035-running-on-other-hosts.md) (other hosts and cloud) and [0036](../decisions/0036-contributor-setup-and-what-work-needs.md) (contributor setup).

## Paused feature work

**[Documents — retrieve, OCR, extract and search](../plans/active/0008-unstructured-retrieval.md).** `artifact_read` and signed extraction of retained webpages and PDF text layers are [verified locally](../plans/active/0008-unstructured-retrieval.md#verification). Thread-local search, OCR, and the desktop citation workflow under [0028](../decisions/0028-retained-document-retrieval.md) are paused.

[Context, reruns, notes and temperament](../plans/active/0018-context-notes-temperament.md) include a [real-model handoff and replay](../plans/active/0018-context-notes-temperament.md#thread-context-acceptance) under accepted decision 0018. The [fixture experiment](../experiments/E-0001-temperament.md) tests selection only. Decision 0015 is accepted. Labeled outcomes and real model validation remain open.

- [Claude, 3 then 7](../plans/completed/0020-claude-handoff.md): catalog isolation (3) is verified and is on branch `isolation`. Capability sources (7): [0022](../decisions/0022-capability-sources-component-only.md) accepted 2026-12-23. The [local source slice](../plans/completed/0021-capability-sources.md#verification) is verified on `capability-sources` and can publish the documents plan’s PDF extractor. Remote transport, revocation and key rotation remain deferred.
- [4 then 5](../plans/completed/0019-gemini-handoff.md), handed from Gemini to Claude on 2026-12-23 and worked on branch `isolation`: the 0020 hard-coding review (4) is inventoried. The preamble no longer names a source, and the remaining changes are Proposed in [0023](../decisions/0023-hard-coding-review.md). The external service path is removed (5) and [verified](../plans/completed/0019-gemini-handoff.md#task-5-evidence).

## Backlog

[0006 full-cycle donor ranking](../plans/backlog/0006-full-cycle-donor-ranking.md).

[Plan 0023, Smackstation power policy](../plans/backlog/0023-smackstation-power-policy.md) is in the backlog with two live checks left: a run that outlasts the 30-minute threshold, and which port did the wake. [0025](../decisions/0025-smackstation-power-policy.md) was accepted 2026-12-24 as an opt-in setup for a local Linux box, with no scheduled wake.

Closed 2026-12-27: [0003 FEC INDIV through Vact](../plans/completed/0003-fec-indiv-through-vact.md), replaced by plan 0024.

Closed 2026-12-24 at the lead's direction: [0002 reuse Vact and Sact](../plans/completed/0002-reuse-vact-and-sact.md) (slice 4 withdrawn under 0016), [0004 FEC committee history](../plans/completed/0004-fec-committee-history.md) (its modern-cycle benchmark moves to 0006), [0007 query and run inspection](../plans/completed/0007-query-and-run-inspection.md) (extended by 0009 and 0019), [0009 saved results and query executors](../plans/completed/0009-saved-results-and-query-executors.md) (views built in 0010/0016; linked sources in 0019; isolation in 0018/0020), and [0014 remote Wallace execution](../plans/completed/0014-remote-wallace.md) (extended for threads under 0018; its systemd and wake items done under [0024](../decisions/0024-smackstation-service-and-wake.md)). Also [0017 thread controls](../plans/completed/0017-thread-controls.md) and [0022 Smackstation service and wake](../plans/completed/0022-smackstation-service-and-wake.md).

## Invariant gaps

See the [check map](../invariant-checks.md). Explicit intentions (03) remain open. Human revision (11) now covers notes, with finding revision still pending.
