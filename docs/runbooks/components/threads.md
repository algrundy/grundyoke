# Threads and prompt runs

Decision [0018](../../decisions/0018-thread-centric-analytics.md), slices 1–5 ([viewer](../../plans/completed/0016-thread-viewer.md), [isolation](../../plans/completed/0020-claude-handoff.md)). Work item [0015](../../plans/active/0015-threads.md).

A **prompt run** is one prompt given to Wallace and the run that answers it. A **thread** is a circuit of prompt runs: an investigation that orders its runs over time. Each Wallace run belongs to a thread. A thread can be labeled, and its profile, which today holds the model, can change between runs. Every run records the model it actually ran on.

A thread carries bounded history and notes across prompt runs ([plan 0018](../../plans/active/0018-context-notes-temperament.md)). Wallace discovers only its own thread's saved work (see "Isolation" below).

## Continue, correct and replay

Use a disposable state for this example. Substitute the returned thread and run IDs.

```sh
grundyoke --state "$STATE" thread new --model qwen3:32b-8k --temperament profiles/neutral.toml
grundyoke --state "$STATE" wallace --thread 1 -- 'Which revisions are available?'
grundyoke --state "$STATE" thread note 1 --run 1 -- 'Recheck coverage before comparing totals.'
grundyoke --state "$STATE" wallace --thread 1 -- 'Which are partial?'
grundyoke --state "$STATE" thread change 1 --budgets '{"full":4000,"reduced":1500,"notes":1500}'
grundyoke --state "$STATE" wallace --rerun 2 --model qwen3:32b-8k
grundyoke --state "$STATE" inspect 3
```

CPM calls `memory::capture` inside prompt admission. The additive `prompt_inputs` table freezes the JSON with a SHA-256 digest. Its tiers contain current notes, newest complete prompts with answers or failures, then prompts with status and IDs. The defaults above count serialized characters per tier. The pointer `older_before` is an exclusive run cursor. Use run_list then run_inspect. The envelope, current prompt and model tokens are outside those budgets.

Compare `run.input.leaving` (a forecast using the known prompt before the answer exists), `evicted` (actual tier changes since the last fresh admission) and `notes_written` (committed note IDs). A large answer can exceed the forecast. Under pressure the first tool offered is note_write. Missing the required handoff fails the run. Inspect the source before retrying. Increase the budget if a note cannot fit.

Every note Wallace writes cites a run of the same thread; when it omits one, the note cites the run that wrote it. Use `thread note 1 --supersedes 1 -- 'Correction'` to replace an active note. Entries remain in `thread_notes` with author and lineage. The operator report shows the newest 100 per list. Wallace can page via note_read. Replay preserves the original notebook cutoff plus its own writes. New writes join the shared thread notebook. Live tools and answers can change. Old runs without a snapshot cannot be replayed. Only the operator can change a profile. Restore neutral TOML to disable sampling. Preserve the inputs and notes for historical inspection.

## Using it

### CLI

```bash
gy=target/debug/grundyoke

# A prompt without a thread starts one; its profile is the given model.
$gy wallace --model qwen3.5:9b -- "Which recipient committees appear in saved result 1?"
#   Grundyoke run 17
#   Grundyoke thread 1 (new), model qwen3.5:9b

# Later prompts join the thread and run on its profile.
$gy wallace --thread 1 -- "Show the recipient committee names for saved result 1."

# A model given with --thread is an override for that run only, recorded as such.
$gy wallace --thread 1 --model qwen3:32b-8k -- "..."

# Human thread operations (take the writer lock briefly).
$gy thread new --model qwen3.5:9b --title "FEC committee labels" --label fec --label labels
$gy thread change 1 --add-label model-compare --remove-label labels --model qwen3:32b-8k --title "..."

# Read-only views (no writer lock; work during a run).
$gy thread list [--label fec] [--before N] [--limit N]
$gy thread show 1 [--run-offset N] [--run-limit N]
$gy runs --thread 1
$gy observe thread_inspect '{"thread": 1}'
```

### `grundyoke serve`

| Route | Effect |
|---|---|
| `POST /runs` `{"objective", "thread"?, "model"?}` | Without `thread`, starts a thread whose profile is `model` or the server's `--model`. With `thread`, joins it; a `model` is then a recorded override. Unknown thread: `404`. |
| `POST /threads` `{"title"?, "labels"?, "model"?}` | Creates a thread (`201`). `model` defaults to the server's `--model`. |
| `POST /threads/{id}/events` `{"title"?, "add_labels"?, "remove_labels"?, "model"?}` | Appends the changes together (`200`). Refused with `400` if the change is empty or already true (for example, an existing label), and with `409 busy` while a run is active. |
| `GET /threads?label=&before=&limit=` | Threads, newest first, with current state, run count, first prompt, and latest run. Also the count of unthreaded runs. |
| `GET /threads/{id}?run_offset=&run_limit=` | The thread's current state, history, prompt runs in order, and analytics. |
| `GET /runs?thread=` | `run_list` filtered by thread. |

Each run record (`GET /runs/{id}`, `grundyoke inspect`, `run_inspect`) gains `thread_id`, `model`, `model_override`, `profile_sha256`, and `preamble_sha256`. They are `null` on runs recorded before threads and on operator runs (`grundyoke call`, `grundyoke mcp`).

### Desktop

Open a run’s receipt and expand **What Wallace received**. Each entry shows the earlier prompt and whether its reply or failure was carried. Notes show their author and cited run. A rerun identifies its original run. Expand **Recorded input and temperament** to compare the context digest, tier changes and handoff notices. This is the recorded history supplied at admission. Tool responses observed later in the run are in its attempts.

A window starts with no selection. Before the first local writer, an existing empty state directory lists zero threads without creating a database. Choose a thread to restore its conversation and continue on its profile, or choose New thread. Use **Edit thread & model** in Runs to append a new title, labels or model through the same event path as `thread change`. The directory sorts all ID pages by last activity. The runs column filters by status, model or tool. See [desktop](../desktop.md).

### Summary snapshots

`grundyoke thread save-view 1 --chart status` accepts `status`, `model` or `tool` and an optional `--title`. CPM adds the UTC timestamp. `POST /threads/1/views` accepts the same chart and optional title in JSON. `GET /views?thread=1` filters by the saving run.

`cpm::views::thread_save_view` holds the writer lock. It reads the same analytics as inspection before admitting the human run, checks the evidence policy and writes label and frequency pairs through `cruntime::analytical::write_counts`. It commits the artifact record, result, view receipt and successful run together. Empty charts, more than 40 categories or invalid titles fail visibly in the run. A crash leaves unfinished work for recovery. Later charts include earlier save runs. A snapshot can be queried but has no dataset revision for a link.

Back up the state before the first writer. `results::migrate` rebuilds the result table inside startup's transaction, copies IDs and lineage, restores the triggers and checks foreign keys. Restore the backup to go back to an older writer. Removing the save routes and command leaves existing views readable.

## Isolation

Decision 0018 §4, slice 4. A Wallace run discovers the saved work of its own thread and the state's shared data, and nothing else:

| Tool | Inside a Wallace thread | Operator (`grundyoke call`, `grundyoke mcp`, `observe`, `serve`, desktop) |
|---|---|---|
| `dataset_catalog {}` | Published revisions and links (shared), plus the results and saved queries made by runs of this thread. The response carries `scope.thread_id`. `offset` pages through the thread's own entries. | Everything, including unthreaded work from before threads. |
| `dataset_catalog {result}`, `result_page`, `dataset_query {result}`, `view_save {result}` | Any result by explicit ID, under normal policy (§4: "used only when its ID is given explicitly"). Using it does not make it listed. | Any result. |
| `view_catalog` | Lists and opens only views saved by runs of this thread. `thread` may only name this thread. Another thread's view ID answers "no saved view N", as a missing one does. | Lists every view, or one thread's views with `thread` (the desktop's grouping). |
| `query_save {attempt}` | Only attempts of this thread's runs. | Any completed `dataset_query` attempt. |
| `dataset_query {saved_query}` | The latest version of the name saved in this thread. | The latest version saved anywhere. |
| `run_list`, `run_inspect`, `note_*` | Already scoped to the thread (slices 1 and 3). | Unchanged. |

Saved work belongs to the thread of the run whose attempt saved it. A human summary view (`thread save-view`) belongs to the thread it summarizes, because its human run is recorded in that thread. Unthreaded work is listed to no thread. Wallace can still read it by ID.

The scope is derived inside CPM from the calling run's `runs.thread_id` (`cpm::threads::discovery_scope`), never from a tool argument. The filter (`cpm::threads::made_in`) is in the SQL `WHERE` clause, before `ORDER BY`, `LIMIT` and `OFFSET`, so a page is never short or padded by another thread's entries. A Wallace run with no thread is refused rather than shown everything. The observer path passes no scope.

What isolation does not hide:

- IDs are global sequences. A gap between a thread's own result, view or attempt IDs shows that other work exists, but not what it is.
- Saved-query versions are numbered per name across the state (`UNIQUE(name, version)`). A thread that saves `counts` as version 3 can infer two earlier saves of that name elsewhere. Per-thread numbering would change the table, so it needs its own decision.
- A result's detail shows its lineage (`source.result`), which may name a result of another thread. That is part of the explicitly requested result's provenance (invariant 15).

## How it works

| Part | File | Role |
|---|---|---|
| Types | `crates/sact/src/thread.rs` | `Profile` (unknown fields refused), the argument types, bounds, and title and label checks. |
| State | `crates/cpm/src/schema.sql` | `threads`, append-only `thread_events` (`title`, `label_added`, `label_removed`, `profile`), content-addressed `profiles` and `preambles`, and the new nullable `runs` columns. |
| Migration | `cpm::threads::migrate`, run by every writer at startup | Adds the `runs` columns to older states, the `runs_by_thread` index, and a trigger that refuses changes to a run's thread or admission record. Read-only views of an unmigrated state report every run as unthreaded. |
| Admission | `cpm::threads::admit` through `Coordinator::begin_prompt` | In one transaction: resolves the thread's current profile (or creates a thread on the given model), applies an override, stores the preamble by digest, and inserts the run. `grundyoke wallace` then runs Wallace on the recorded model. |
| Human changes | `cpm::thread_new`, `cpm::thread_change` | Take the state's writer lock like `cpm::recover`. `serve` holds its run slot during the change, so a change and a run never race for the lock. |
| Views | `cpm::thread_list`, `cpm::thread_inspect` | Read-only. They compute the analytics in SQL, so every surface reports the same numbers. |
| Isolation | `cpm::threads::discovery_scope`, `made_in`; applied in `results::catalog`, `results::save_query`, `SavedQuery::latest`, `views::catalog` | Scopes Wallace's discovery to its thread. Tests: `thread_isolation.rs`. |
| CLI | `crates/grundyoke/src/main.rs` | `wallace --thread/--model`, `thread new / change / list / show / save-view`, `runs --thread`. The worker prints `Grundyoke run N`, then `Grundyoke thread T (new|continued), model M[ (override)]`. |
| HTTP | `crates/grundyoke/src/serve.rs` | The routes above. |
| Desktop | `ui/desktop/electron/grundyoke.cjs`, `remote.cjs`, `src/WallacePane.svelte` | Keep the window's thread, pass it on later questions, and show it. |

A thread's current title, labels, and profile are its latest events of each kind. A label is current when its latest event added it. The `thread_events` table has no update or delete; triggers refuse both. Profiles are stored by the SHA-256 of their canonical JSON (sorted keys), so the same model is the same profile in every thread.

### Analytics (`thread_inspect`)

Computed over every run of the thread, not only the returned page:

- runs, by status and by model ("unrecorded" for runs without one);
- first and last run start, and recorded run time over finished runs;
- attempts, by tool and status, and recorded tool time over attempts with both a start and a finish;
- saved results and views made by the thread's runs;
- every profile the thread has had, with when it took effect.

Each count can be followed to its records. `run_list` with the thread and a status lists those runs, and `run_inspect` lists a run's attempts. Each run on the timeline also lists its saved results and views.

## Failure modes

- **A change while a run is active.** `serve` answers `409 busy`. The CLI fails with "another Grundyoke process is using this state directory". Nothing is written.
- **A change that changes nothing.** This covers an existing label, removing a missing label, the same title, or the same profile. It is refused with a message, and nothing is written.
- **Unknown thread.** `serve` answers `404`. The CLI fails with "no thread N".
- **A new thread without a model.** The worker refuses it, and `serve` always supplies its default.
- **A profile field this build does not know** is refused rather than ignored.
- **An older state opened read-only before any writer migrated it** lists no threads and reports every run as unthreaded.

## Changing or removing it

- New profile fields, such as 0015's temperament and 0018's context budgets, go into `sact::Profile`. A new field changes the digest, so the same model with different settings is a different profile.
- New thread event kinds need the `CHECK` in `schema.sql` widened and a reader in `threads.rs`. Changing a `CHECK` on an existing table needs a table rebuild, so add kinds with that in mind.
- To remove isolation, make `discovery_scope` return `None`. Every catalog is then global again, and no state changes.
- To remove threads, drop the routes, the CLI commands, and the `begin_prompt` call (`begin` still exists). The columns and tables can stay, because they are nullable and unused.
