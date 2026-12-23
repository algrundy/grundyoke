# 0016 — Thread viewer in the desktop (decision 0018, slice 5)

- **Owner:** Codex (development agent). **Reviewer:** the human lead.
- **Status:** Implemented and verified on 2026-12-23. The lead directed this slice on 2026-12-23, ahead of slices 2–4.
- **Decision record:** [0018](../../decisions/0018-thread-centric-analytics.md), "Surfaces" (Desktop row) and "Build order", item 5. One part of this plan, thread summaries as views, was added in the Fifth review of 0018. See [Step 1](#step-1--amend-0018-before-writing-code).
- **Builds on:** [0015](../active/0015-threads.md) (slice 1: threads and prompt-run records, merged to `main` at `4a738ec`), and the views of [0010](../active/0010-wallace-investigation-views.md).

## Objective

Make threads something a person can see and move between in the desktop. The lead's direction:

> threads listed on the left, views should be grouped by thread, thread summations should be able to be made into views, runs should still stay on the right.

The layout should feel familiar to anyone who has used the Claude or ChatGPT desktop apps:
- a sidebar of conversations on the left;
- the conversation in the middle;
- details on the right.

Aim for intuitive over clever.

```
┌──────────────┬───────────────────────────────┬──────────────────┐
│ + New thread │  Wallace / qwen3.5:9b  Thr 4  │ Thread 4         │
│              │                               │ 3 runs · 2 models│
│ ● Thread 4   │  you: which committees …      │ ┌ Summary ─────┐ │
│   committees │  wallace: … (run 21) ↗        │ │ status  ▇▇▇▁ │ │
│ ○ Thread 3   │                               │ │ model   ▇▇▁  │ │
│   PAC donors │  you: now only 2024 …         │ │ tools   ▇▇▇▇ │ │
│ ○ Thread 2   │  wallace: … (run 22) ↗        │ │ [Save as view]│ │
│ …            │                               │ └──────────────┘ │
│ ──────────── │                               │ Runs             │
│ Unthreaded   │ ┌───────────────────────────┐ │  22 ✓ 0:41  …    │
│ (16 runs)    │ │ Ask Wallace …       Send ↑│ │  21 ✓ 1:12  …    │
└──────────────┴─┴───────────────────────────┴─┴──────────────────┘
     Threads          Conversation (center)      Runs (right)
```

**Views** stays a header button, as it is today. It opens the views list grouped by thread in place of the conversation.

## Required reading (AGENTS.md "Navigating the repository")

1. [INVARIANTS.md](../../../INVARIANTS.md), and [invariant-checks.md](../../invariant-checks.md) rows 02, 09, 12, 14, 15, 16, 25.
2. [0018](../../decisions/0018-thread-centric-analytics.md) in full, and the [decision index](../../decisions/README.md), including **Rejected and removed**.
3. [0015-threads.md](../active/0015-threads.md) (what slice 1 built) and the threads runbook, [runbooks/components/threads.md](../../runbooks/components/threads.md).
4. [runbooks/desktop.md](../../runbooks/desktop.md) and [runbooks/remote.md](../../runbooks/remote.md).

## The happy path (what the lead will do to test it)

1. **Open the desktop** with `run-smackstation.py`, which connects to `serve` on port 4810 on Smackstation.
   - The left sidebar lists threads, newest activity first.
   - Each entry shows the thread's title, or its first prompt clipped when it has no title, plus its label chips, run count, and last activity.
   - The 16 older runs that predate threads appear under **Unthreaded** at the bottom.
2. **Start a thread.** Click **New thread**, or just type a question.
   - The first question creates the thread. It appears at the top of the sidebar, selected, and the header chip shows its ID.
3. **Ask a follow-up.** The second question becomes a prompt run of the same thread. The right rail now shows both runs in order, with the thread summary above them.
4. **Switch threads.** Click an older thread in the sidebar.
   - The center restores its prompt runs as a conversation: each prompt, then its answer or recorded failure, with **Open receipt** and its views, all read from the run records.
   - The right rail switches to that thread's runs and summary. The next question continues that thread.
   - Until slice 2 lands, the composer says plainly that Wallace does not yet read earlier prompts in the thread. Context is not carried yet, and the UI must not suggest otherwise (invariants 14 and 16).
5. **Filter runs.** Click a status, model, or tool in the summary to filter the runs below it, as **Analytics** does today. Click again to clear.
6. **Open Views.** The list is grouped under thread headings.
   - The selected thread is expanded first. Other threads are collapsed with their view counts.
   - Views saved before threads sit under **Unthreaded**.
   - Opening a view works as it does today.
7. **Save a summary as a view.** In the right rail, click **Save as view** on the thread summary, choose one chart (runs by status, runs by model, or attempts by tool), and confirm the suggested title, e.g. "Thread 4 — attempts by tool, as of 2026-12-23 20:14 UTC".
   - The view appears in **Views** under that thread and opens as a bar chart.
   - The save also appears in the runs rail as a human run, e.g. "Saved thread summary as view 131", with its receipt.
   - While a Wallace run is active, the button is disabled and the server refuses the save with 409, as it refuses thread changes.
8. **Restart and reopen.** Quit the desktop and reopen it. The threads, their conversations, the views grouped by thread, and the summary view are all still there.

Labels, renaming, and profile or model controls are **not** in this slice. Show labels read-only.

## Step 1 — amend 0018 before writing code

Most of this plan is already 0018's slice 5. Two parts are new and must be recorded in 0018 first, as a dated "Fifth review" entry that names the lead's direction (decision 0017, AGENTS.md "Decisions first"):

1. **Views grouped by thread.** A view already belongs to the run whose `view_save` attempt made it, and the run belongs to a thread (0018, "Saved work"). Grouping derives the thread through that run. No new state is needed.

2. **Thread summaries as views.** This changes what a view can be made from. Today a view is the receipt of a `view_save` attempt over a saved result (`query_results`) that came from a revision or an earlier result. Record this design (recommended):
   - The desktop's **Save as view** starts a **human prompt run** (`Actor::Human`) in that thread, with one deterministic attempt:
     - CPM computes the chosen thread summary, from the same code as `thread_inspect` (0018, "One source of numbers");
     - it writes the summary as a saved result: a Parquet artifact plus a `query_results` row whose source is the thread, together with the time the summary was taken;
     - it saves a bar view over that result.
   - The view is a **snapshot as of a time**, not a live query. That fits views being receipts over immutable results (invariants 12 and 15). Reopening the view later shows the numbers as they were. The title says "as of".
   - It runs under the run slot. It is refused with 409 while a run is active, and it is recorded, including its failures (invariants 9 and 16).
   - **Schema snag:** `query_results` has `CHECK ((source_revision IS NULL) <> (source_result IS NULL))`, and SQLite cannot change a CHECK constraint in place. Adding a `source_thread` column means rebuilding the table for existing states, which has append-only triggers and foreign keys. If that rebuild is not clean, **stop and report the alternatives to the lead** instead of inventing a parallel table. One alternative is a separate `thread_snapshots` source table that `views` can reference.
   - Add the rejected alternative: a "live" view kind that recomputes on open. It was rejected because views are receipts over immutable results.

Update the [decision index](../../decisions/README.md) row for 0018: implementation **Partial**, and the summary mentions the desktop slice.

## Step 2 — build

Keep the existing boundaries: CPM owns the numbers, `serve` and the CLI expose them, and the renderer only draws (0018 "Surfaces").

| Area | Change |
|---|---|
| CPM (`crates/cpm/src/threads.rs`, `views.rs`, `results.rs`) | `thread_list`: add each thread's first prompt (clipped) and last activity, and an `unthreaded` entry. The view catalog takes an optional `thread` filter and returns each view's `thread_id`. Add the summary-snapshot operation from Step 1, with tests. |
| sact (`crates/sact/src/thread.rs`, `view.rs`) | Arguments for the snapshot operation (deny unknown fields, as the other args do). `ViewCatalogArgs.thread`. |
| serve (`crates/grundyoke/src/serve.rs`) | `GET /views?thread=N`. `POST /threads/{id}/views` for the snapshot, under the run slot (reuse `change_under_slot`). Add a serve test for the 409 while busy. |
| CLI (`crates/grundyoke/src/main.rs`) | A matching `grundyoke thread save-view THREAD --chart status|model|tool [--title …]`, so the operation is not desktop-only (invariant 10). |
| Electron bridges (`electron/grundyoke.cjs`, `remote.cjs`, `preload.cjs`, `main.cjs`) | `listThreads`, `openThread`, `selectThread` (the window's current thread becomes the chosen one, so the next `ask` passes it), `listViews(before, thread)`, `saveThreadView`. Both local and remote bridges. Validate the arguments in main, as the existing IPC calls do. |
| Renderer (`ui/desktop/src/`) | A new `ThreadsSidebar.svelte` (left). `WallacePane.svelte` becomes the three-column layout. Move `TimelinePane` and `RunAnalytics` onto `thread_inspect` data (0018 "Consequences": they stop being window-scoped). `ViewsPane.svelte` groups by thread. Reuse the existing palette in `app.css`; no new UI dependencies. The window must still work at narrow widths: the sidebars collapse to toggles. |
| Tests | `ui/desktop/tests/`: the fake CLI and remote tests cover the list, select, continue, views-by-thread, and save-view paths. CPM and serve tests are listed above. |
| Docs | [desktop.md](../../runbooks/desktop.md) ("Using it", "How it works", the renderer table), [threads.md](../../runbooks/components/threads.md), [remote.md](../../runbooks/remote.md) (new routes), ARCHITECTURE's status table, [roadmap](../../roadmap/README.md), and this plan's verification record. |

## Step 3 — verify

- On the Mac: `cargo check --workspace --tests`, `cargo clippy --workspace --tests`, `cd ui/desktop && npm test`, `python3 scripts/check-crate-edges.py`, and `python3 scripts/check-doc-links.py`. The Mac cannot link DuckDB, so `cargo test` runs on Smackstation (below).
- On Smackstation: `cargo test --workspace` (needs `DUCKDB_DOWNLOAD_LIB=1` and `LD_LIBRARY_PATH=$PWD/target/debug/deps`).
- Walk the happy path above in the real window, and record the thread, run, and view IDs it produced in this plan (plans/README.md, "Completion requires evidence").

## Step 4 — post it to Smackstation for testing

Smackstation (`smackman@192.168.0.73`) has no GitLab credentials. Code goes over SSH from the Mac. The lead tests against the live `serve` on port 4810, which `~/Documents/ChatGPT/grundyoke/run-smackstation.py` connects to. That launcher starts a server **only if nothing is already listening on 4810**, so a running old server keeps serving old code until you restart it.

1. **Commit on a branch** (e.g. `thread-viewer`). Do not push to GitLab or merge unless the lead asks.
2. **Push to the Smackstation checkout:**
   ```sh
   git push smackman@192.168.0.73:grundycraft/grundyoke thread-viewer:refs/heads/incoming
   ```
3. **On Smackstation, move the checkout to the branch.** Stash local edits; don't discard them.
   ```sh
   cd ~/grundycraft/grundyoke
   git stash push -m "before thread-viewer deploy" || true
   git reset --hard incoming
   DUCKDB_DOWNLOAD_LIB=1 cargo build -p grundyoke
   LD_LIBRARY_PATH=$PWD/target/debug/deps DUCKDB_DOWNLOAD_LIB=1 cargo test --workspace
   ```
4. **Back up the live state**, since a schema migration is one-way. On btrfs this costs almost nothing:
   ```sh
   cp -a --reflink=auto ~/.local/state/grundyoke/remote-verify \
     ~/.local/state/grundyoke/remote-verify.backup-pre-thread-viewer-$(date +%Y%m%d)
   ```
5. **Restart the live server** the same way the launcher starts it. Keep the session name, state, port, model and environment exactly as shown. The token in `serve.token` is reused.
   - First check that no run is active: `curl` `/health` must show `"busy":false`.
   ```sh
   pid=$(ss -ltnp | grep ':4810 ' | grep -oE 'pid=[0-9]+' | cut -d= -f2)
   kill -TERM "$pid"; while kill -0 "$pid" 2>/dev/null; do sleep 0.5; done
   tmux kill-session -t =grundyoke-remote 2>/dev/null || true
   tmux new-session -d -s grundyoke-remote -c "$PWD" '
     export LD_LIBRARY_PATH="$PWD/target/debug/deps"
     export OPENAI_BASE_URL=http://127.0.0.1:11434/v1 OPENAI_API_KEY=ollama
     exec ./target/debug/grundyoke --state "$HOME/.local/state/grundyoke/remote-verify" \
       serve --bind 127.0.0.1:4810 --model qwen3.5:9b'
   ```
   - Leave the test servers on ports 4811 and 4812 alone. They run from other checkouts.
6. **On the Mac, check out the same branch** in `~/grundycraft/grundyoke`. The desktop UI is built from the Mac checkout, not from Smackstation. Then run:
   ```sh
   python3 ~/Documents/ChatGPT/grundyoke/run-smackstation.py
   ```
   Walk the happy path and record the IDs.
7. **Tell the lead** the branch is live on 4810, the backup's path, and what was and was not verified.

## Invariants touched

| Invariant | How this slice keeps it | Check |
|---|---|---|
| 02 Reconstruct working context | Opening a thread rebuilds its conversation from run records alone | New renderer/bridge tests; `threads_hold_prompt_runs_and_change_only_between_runs` |
| 09 Observable work | The summary save is a recorded run and attempt | New CPM and serve tests |
| 12 Revision without destroying history | Snapshots are new results and views; nothing is updated in place | Existing append-only triggers; add a test if the table is rebuilt |
| 14 Evidence vs. inference | The composer states that earlier prompts are not yet in context; snapshot views say "as of" | Review |
| 15 Traceable findings | A summary view links to its run, its thread, and its result | New CPM test |
| 16 Visible failures | Failed and interrupted runs show as such in the restored conversation and the runs rail; a refused save shows its 409 reason | New serve and desktop tests |
| 25 Configurable, not hard-coded | Summary charts come from `thread_inspect` fields, not renderer-side constants | Review |

## Out of scope

- Labels and renaming in the UI (labels are read-only), profile or model controls, the notepad, reruns, and rolling context: later slices of 0018.
- Cross-thread views or comparisons.
- Deleting threads or views.

## Progress

- 2026-12-23 — Amended Proposed 0018 before implementation under the lead's direction. This slice extends decisions 0007, 0009 and 0014. The desktop reads CPM counts and full run receipts. It follows the ID cursors before ordering threads by activity. The server appends the actual UTC capture time to the confirmed title.
- Rehearsed the table rebuild against an in-memory copy of remote-verify. The writer transaction renames the old self-referencing table, recreates the schema and triggers, copies explicit columns, drops the old table and checks foreign keys. No parallel store. The first regression fixture omitted a dataset trigger column. Replaced it with the full schema and reran the suite.
- Deployed branch `thread-viewer` via Smackstation's `incoming` ref at `b9eea92`. No local edits to stash there. Checked idle before the backup and again before TERM. Backup on Smackstation at `/home/smackman/.local/state/grundyoke/remote-verify.backup-pre-thread-viewer-20261223`. Compared the SQLite file and token before restart. Reused the token, state, model, environment, tmux session and 4810 binding from Step 4. Left 4811 and 4812 alone. No GitLab push or merge.

## Verification

### Checks on 2026-12-23

- Mac checkout — `cargo check --workspace --tests`, `cargo clippy --workspace --tests`, `npm run build` and `npm test` in ui/desktop (19 passed), `python3 scripts/check-crate-edges.py` and `python3 scripts/check-doc-links.py` passed. The fake CLI and HTTP tests exercise selection, continuation, filtering and save requests. The renderer helper test covers paging, grouping and failure restoration (02, 16).
- Smackstation checkout — Step 4 build and `cargo test --workspace` passed (87 tests). `migration_preserves_result_chain_and_triggers` checks lineage and immutability (12). `summary_snapshot_has_lineage_and_excludes_itself` checks recorded failure, source, filtering and immutable rows after a second save (09, 15, 16). `snapshot_arguments_are_closed` checks strict input. `threads_hold_prompt_runs_and_change_only_between_runs` checks HTTP 409 for a concurrent save. See the [invariant map](../../invariant-checks.md).
- CLI on isolated Smackstation state `/tmp/tmp.hewjPHSVoD` — thread 1, run 1 recorded the empty tool chart failure. Run 2 saved a model chart with a custom title as view 2, result 1. The filtered observer returned it.

### Live Electron through run-smackstation.py, remote-verify on 4810

| Thread | Runs | Evidence |
|---|---|---|
| 1 | 17, 18, 21, 22 | Run 17 called dataset_catalog (attempt 119). Save was disabled while active. Run 18 joined it. Switched back from thread 2, restored both receipts, filtered down to run 17 by tool and cleared the filter. Run 21 continued thread 1. Human run 22 saved attempts by tool as view 121, result 3, at 20:43:15 UTC. Opened receipt 22 with its one view_save attempt. |
| 2 | 19, 20 | New thread started with run 19. Human run 20 saved runs by status as view 120, result 2, at 20:42:20 UTC. |
| Unthreaded | 16 older runs | Opened the group and the pre-migration connection graph, view 69 from run 11 over result 1. |

Quit and relaunched Electron. Thread 1 appeared first with four runs, ahead of thread 2 with two. Reopened thread 1 and saw all four receipts. Model filtering showed three Wallace runs and completed status included the human run. Views expanded thread 1 first with thread 2 and Unthreaded collapsed, each with one view. Reopening 121 showed dataset_catalog × 1 while the current summary also included view_save. The composer disclosed the missing context and the chart showed its capture time (14). Counts and category names come from CPM analytics (25). Live `GET /views?thread=1` returned only 121. Health was idle, integrity_check returned ok and foreign_key_check returned no rows.

### Not verified

No real local-mode Electron run on the Mac, manual narrow-window check, live failed or interrupted Wallace run, live competing POST or backup restore. Busy refusal and failure handling have automated coverage. Rolling context, profile controls, renaming and isolation remain out of scope.
