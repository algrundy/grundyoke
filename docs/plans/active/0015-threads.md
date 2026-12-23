# 0015 — Threads and prompt runs (decision 0018, slice 1)

- **Owner:** development agent (Claude Code), for the human lead.
- **Status:** slice 1 implemented and verified on branch `threads`, branched from `committee-labels` at `3887559`. Nothing on this branch is committed. Awaiting the lead's review.
- **Decision record:** [0018](../../decisions/0018-thread-centric-analytics.md). The record is Proposed. The lead directed implementation of slice 1 on 2026-12-23: "The priority is just laying the ground work with threads and run records."
- **Runbook:** [Threads and prompt runs](../../runbooks/components/threads.md).

## Objective

Every Wallace run becomes a prompt run of a thread. Each run records its thread, the profile it was admitted under, the model it ran on, and the digest of Wallace's preamble. Threads have labels, a title, and a profile that can change between runs, and every change is appended, never overwritten. A thread can be listed and inspected as a timeline of its runs, with analytics computed in CPM. The CLI, `serve`, and the desktop use threads. A desktop window keeps its questions in one thread.

## Scope

| Area | Change |
|---|---|
| `sact` | `thread` module: `Profile` (unknown fields refused), thread argument types, bounds, and title and label checks. `RunListArgs.thread`. |
| `cpm` | Schema: `threads`, append-only `thread_events`, `profiles`, `preambles`, and new `runs` columns, migrated on older states. `threads.rs`: admission (`Coordinator::begin_prompt`), `thread_new` and `thread_change` (writer), `thread_list` and `thread_inspect` (read-only, with analytics). `run_list`, `run_inspect`, and `inspect` report thread, model, override, and digests. `observe` serves `thread_list` and `thread_inspect`. |
| `wallace` | `PREAMBLE` is public, so its digest can be recorded. Its text is unchanged. |
| `grundyoke` | `wallace --thread / --model` (model optional with a thread), `thread new / change / list / show`, and `runs --thread`. `serve`: `POST /runs {thread}`, `GET` and `POST /threads`, `GET /threads/{id}`, `POST /threads/{id}/events`, `GET /runs?thread=`. Thread changes take the run slot. |
| Desktop | Both bridges keep the window's thread and pass it on later questions. The header shows the thread, and receipts show the model. |
| Docs | The runbook, [desktop](../../runbooks/desktop.md), [remote](../../runbooks/remote.md), ARCHITECTURE, and the 0018 surfaces table. |

**Out of scope, as later slices of 0018:**

- carrying context and rolling context;
- reruns (`rerun_of`);
- Wallace's notepad;
- catalog isolation;
- the desktop thread list, thread analytics, and profile controls;
- MCP tools for threads.

## Verification

### Automated

- **Workspace tests (Smackstation, `~/grundycraft/grundyoke-threads`):** all pass.
  - `cpm`: 13 tests, including 4 new thread tests: admission and joining, overrides, run and event immutability, labels and profiles from the latest events, and an unmigrated state.
  - `sact`: 7 tests, including 2 new.
  - `serve` integration: 10 tests, including the new `threads_hold_prompt_runs_and_change_only_between_runs`. Against a mock model, it covers a run starting a thread, `409` during a run, `404` for an unknown thread, appended changes, a repeated label refused, a profile change taking effect, a recorded override, the timeline order, analytics, and the label and thread filters.
- **`cargo clippy --workspace --all-targets -D warnings`:** clean (Mac).
- **Desktop `npm test`:** 16/16, including 2 new tests: a local window joins its thread on the second question without `--model`, and a remote window sends `thread` on its second question.

### Through `serve` with real models

On `~/.local/state/grundyoke/threads-verify`, a copy of the live `remote-verify` state taken on 2026-12-23. The live server on 4810 and the test server on 4811 were not touched. The driver was `threads_verify.py`, run against `http://127.0.0.1:4812`. Log: `~/grundycraft/logs/threads-verify.log`. **Result: 14/14 checks passed.**

| Step | Result |
|---|---|
| Unmigrated copy, read-only | `thread list` reports no threads and every run unthreaded. `runs` shows `thread_id: null`. |
| `POST /threads` | Thread 1, "FEC committee labels", `fec` and `labels`, profile `{"model":"qwen3.5:9b"}` (`492cc525…`). |
| Run 17 in thread 1 | Recorded `thread_id 1`, `model qwen3.5:9b`, preamble `d8d5f952…`. Completed in 26 s with 5 attempts. |
| `POST /threads/1/events` during run 17 | `409 busy` naming run 17. Nothing written. |
| Run 18 in thread 1 | qwen3.5:9b. Completed in 13 s with 3 attempts. |
| Profile change to `qwen3:32b-8k` and label `model-compare` | Events 5 and 6, profile `4c5d02c7…`. |
| Run 19 in thread 1 | Ran on `qwen3:32b-8k`, not an override. Completed in 52 s with 2 attempts. |
| Run 20 with no thread | Started thread 2 on the default profile. |
| `GET /threads/1` | Runs 17, 18, 19 in order. `runs_by_model` is `{qwen3.5:9b: 2, qwen3:32b-8k: 1}`. 10 attempts: `dataset_catalog` 2 completed; `dataset_query` 4 completed and 4 failed. Both profiles appear with their times, and the history has 6 events. |
| Filters | `GET /runs?thread=1` returns 17–19. `GET /threads?label=fec` returns thread 1 only. |
| Older run 16 | Opens by ID with `thread_id` and `model` null. 16 unthreaded runs are counted. |
| Server restarted, then read from the Mac through an SSH tunnel | Both threads, their labels, profiles, and latest runs are intact. Paging (`run_offset 1`, `run_limit 2`) works. Run 19 reports its thread, model, and digests. An unknown thread returns `404`. |
| State checks | The stored preamble hashes to the recorded `d8d5f952…` (4,623 characters). Changing run 17's thread is refused by the trigger. |

### Not verified

- **The Electron window.** The desktop's bridges and tests are verified, but nobody has looked at the thread chip or the receipt line in a real window. To check:

  ```bash
  ./run-grundyoke.py --remote http://127.0.0.1:4812 --token-file <scratchpad>/threads.token
  ```

  This uses the tunnel to 4812. Ask two questions and check that both show the same thread.
- **Local desktop mode** against a real `grundyoke wallace`. It is covered only by the fake-CLI tests.

## Findings

- **The model is now visible per run.** Run 19 on `qwen3:32b-8k` recounted the already-aggregated rows of result 1: its counts were 4, 3, and 1 instead of 1,798 and the rest. This is the failure 0010 recorded for qwen3.5:9b. The thread now shows which model produced each answer, without notes kept outside the system.
- **Recorded time is coarse.** `runs.started_at` and `attempts` timestamps use SQLite `CURRENT_TIMESTAMP`, which has second precision. In thread 1, ten attempts sum to 1.0 s of recorded tool time. Finer timing would need a change to those columns' defaults. It is not part of this slice.
- **Thread changes wait for runs.** They need the writer lock, so `serve` refuses them during a run. Relabeling during a run would need either thread events outside the writer lock or a short writer handoff. That belongs with the concurrency question in 0018 §4.

## Next

The lead to review slice 1, accept 0018 or change it, and choose the next slice. The proposed order is slice 2: rolling context and reruns.

Test resources still running:

- **`threads-serve` server.** tmux window `grundyoke:threads-serve` on Smackstation, port 4812, state `threads-verify`. Stop it with Ctrl-C in that window.
- **Mac tunnel to 4812.** Stop it by killing the `ssh -L 4812` process.
- **Separate checkout.** `~/grundycraft/grundyoke-threads`, a tar sync with its build cache reflinked from `grundyoke-labels`.
