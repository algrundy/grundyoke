# 0034 — Gaps found dogfooding: whole datasets, answers, views and context within a run

- Status: **Accepted** by the lead on 2026-12-30. Active work: [plan 0034](../plans/active/0034-gaps-found-dogfooding.md).
- Date: 2026-12-29
- Decided by: the human lead, 2026-12-30. The lead asked for one record covering these gaps, with the decisions called out.
- Subsystems: `policies/`, `serve`, `cpm`, `sact::view`, `wallace`, `ui/desktop`, launch scripts
- Invariants: 01, 02, 08, 09, 12, 13, 14, 16, 25
- Builds on: [0018](0018-thread-centric-analytics.md) (**the context decision between runs**), [0005](0038-datasets-queries-and-results.md), [0009](0038-datasets-queries-and-results.md), [0015](0015-temperament.md), [0019](0019-pinned-links-as-query-sources.md), [plan 0006](../plans/backlog/0006-full-cycle-donor-ranking.md). Related: Proposed [0027](0027-step-transitions-evidence-authorization-stop.md)

## Context

Thread 10, run 36 (`qwen3:32b-16k`, 2026-12-29) asked for the top 2024 donor, who they gave to, and a view of both.

| Attempts | What happened |
|---|---|
| 199, 201, 202 | Table definition rejected twice, then validated. |
| 203 | Published 100,000 rows: a prefix, not the cycle. |
| 204 | The top-donor query left out `CMTE_ID`, so the recipient was never asked for. It also summed rows with `MEMO_CD = 'X'` (not excluded in the SQL). |
| 205, 206 | `view_save` failed: `result_id` for `result`, then a sentence where one column name belongs. |
| 207 | A bar chart of one row. |

- **Whole datasets.** Policy refuses `full` publication unless the server was started with `--allow-full-import` (`policies/local-datasets.star`, `local-fec.star`). Smackstation's unit does not pass it. A sample is capped at 100,000 rows (`MAX_SAMPLE_ROWS`). No full 2024 publication has been measured.
- **Context between runs** is decided and built (0018). **Context within one run** is not: 0018 §2 leaves it open. On 2026-12-29 a captured first request was estimated at about 8,200 tokens (characters / 4: instructions 1,100, 21 tool schemas 7,000) against an 8,192 window, before any result. Ollama truncates without telling Grundyoke. Its journal shows truncation on 13 and 23 December; truncation in the failing runs of 29 December was not confirmed. One run on 16K behaved much better, which is a single observation.
- **Temperament** (0015) adds operator style text to the same window.
- **Desktop.** The prompt suggestions in `WallacePane.svelte` name FEC links and a 1980 cycle, which cuts against 0030. The lead reports other quirks, not yet listed.

## Decisions needed

Choices are the lead's, 2026-12-30. Built so far: D4's recording and D5.

### D1. Who can authorize a whole-dataset publication?

| Option | For | Against |
|---|---|---|
| a. Start `serve` with `--allow-full-import` | No code. Use a systemd drop-in, which `install-serve.sh` does not overwrite. | Standing permission for every run, including ones Wallace starts on his own. |
| b. Operator approves each request in the desktop, shown the size | Authority stays with the person for each import (13). | New contract and UI. |
| c. A configured row or byte budget | Unattended work within limits. | Needs size estimates that do not exist yet. |

**Recommended:** a, temporarily and with someone watching, to get plan 0006's benchmark. Then b.
**Choice:** b and c. As operator, the lead authorizes whole datasets. A policy in the autonomous profile sets the limit Wallace works within while unattended. Later, the lead should be able to grant a single exception to the budget remotely, recorded and marked in diagnostics as a measure of what Wallace finds useful ([0033](0033-review-inbox-and-operator-alerts.md)).

Open before building, noted by the agent: the approval has to be an operator action, because words in a prompt or in source data reach the model and cannot authorize anything (13); nothing today marks a run as unattended; and both b and c need a size estimate before download.

### D2. What may an answer drawn from a sample claim?

Saved views already print the coverage note. Wallace's prose depends on him repeating it.

- a. Leave it to the preamble.
- b. The desktop prints coverage under each answer from the run's receipts.
- c. Refuse rankings and totals over a prefix (plan 0006's open question).

**Recommended:** b. It does not rely on the model, and keeps samples useful.
**Choice:** b.

### D3. Do views need more than `bar` and `connections`?

- a. Keep two kinds. Improve the tool description and errors (`result_id`, one column per role).
- b. a, plus a `table` kind for records with several columns, such as a donor with city, state and ZIP.
- c. A general chart specification.

**Recommended:** b. c is a large contract with nothing yet asking for it.
**Choice:** b, with a capable table: it can be filtered, and connection views can be made from it. Build it so that c is easier later. c is wanted for an investigation view, but not now.

### D4. What happens when one run outgrows the window?

- a. Only raise the window.
- b. Record token counts per turn and fail the run visibly when it would truncate (16).
- c. Restate the objective on every turn and shorten old tool results, with the full result still readable by ID (02, 08).
- d. Offer fewer tools per turn. The hook that restricts to one tool already exists.
- e. Model-written summaries. Not deterministic, and 0018 deferred them.

**Recommended:** b first, because today we guess. Then c, then d if the counts show schemas dominate. Notes (`note_write`) stay the place for what Wallace chooses to keep; CPM decides what is dropped, so replays stay exact.
**Choice:** the recommendation: b, then c, then d if the counts show schemas dominate. e is not chosen. b is built in two halves: the lead directed the recording half on 2026-12-30, while this record is still Proposed. The failing half waits for real counts, which have to show where a prompt is cut.

As built, `wallace` reads each model reply on the transport, under the agent loop, and CPM appends it to `model_turns` (turn, input tokens, output tokens, the server's finishing word). The loop's turn-finished hook was rejected: it does not fire for a turn holding a refused call, and a failed run returns no totals. A reply that cannot be recorded ends the run. The count is what the server evaluated, so after truncation it describes the cut prompt, not the one sent.

### D5. Default model tag and window

`qwen3:32b-8k` is named in the unit file and `scripts/smackstation.py`. **Recommended:** move to `qwen3:32b-16k` once `ollama ps` shows it entirely on the GPU. Not yet recorded.
**Choice:** move to `qwen3:32b-16k`. Built: the unit file, launcher, desktop and `serve` defaults. Existing threads keep the model in their profile.

### D6. Which desktop quirks are in scope?

Known: source-specific prompt suggestions. Fixes that keep contracts need no further record.
**Choice:** none for now. Reported and left as they are: **New thread** does not work from Diagnostics, and **Open run N** in Views lands on a new thread.

### D7. Search before or after this?

**Recommended:** after D1, D2 and D4, following [0029](archive/0029-stabilize-existing-workflows.md). More sources will test these paths harder. [0028](0028-retained-document-retrieval.md) keeps the search design.
**Choice:** after D1, D2 and D4, together with unstructured data ([plan 0008](../plans/active/0008-unstructured-retrieval.md), 0028). ADR housekeeping follows: the records are growing, and several no longer apply or were never worked on.

## Slices

Order proposed by the agent from the choices above.

1. Token counts per turn (**built**), then a visible truncation failure (D4b).
2. Coverage beside answers (D2), and view errors and the `table` kind (D3).
3. Per-request approval (D1b), then the full-publication benchmark: time, disk, peak memory, query time against the timeout.
4. The unattended budget (D1c).
5. Objective pinning and result shortening (D4c), and fewer tools per turn (D4d) if the counts call for it.
6. Search over tables and documents (D7), with [0028](0028-retained-document-retrieval.md): thread-local text search, then OCR, then citations end to end through Wallace ([plan 0008](../plans/active/0008-unstructured-retrieval.md), slices 3–5).

Each is demonstrated on a real model with run IDs recorded.

## Alternatives

- **One record per gap.** The lead asked for one. They share a demonstration.
- **Raise `MAX_SAMPLE_ROWS`.** Still a sample, only harder to notice.
- **Amend 0018.** It is Accepted; this records what it left open instead of rewriting it.

## Consequences

Longer imports occupy the single run slot. Full 2024 data may need query limits revisited. D3b and D4 change contracts and need their invariant checks added to [the map](../invariant-checks.md). If 0027 is accepted, its stop states should cover a run stopped for context.
