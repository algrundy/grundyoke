# 0018 — Threads: prompt runs, rolling context, a notepad, and isolation

- Status **Accepted** by the human lead on 2026-12-23. Follow the selected design for rolling context, reruns, thread-local notes and catalog isolation.
- Date 2026-12-23 (first draft); revised five times on 2026-12-23
- Decided by the human lead
- Direction from the human lead, 2026-12-23:
  - **First review.** Runs belong to threads, and a thread can have many runs. Analytics are grouped by thread, with a timeline of its runs. Threads can be labeled, and a thread's profile, including Wallace's personality, can change within the thread.
  - **Second review.**
    - Threads carry context.
    - Only humans change threads for now. Wallace threads are a future possibility.
    - Threads are isolated and should be thought of as experiments, so simulations can run many of them.
    - Context carried into other threads is a future possibility.
  - **Third review.**
    - A run stays tied to its prompt, as it is today, and keeps prompt-level auditing. A thread is a circuit of many prompt runs. It holds their context and maps them over time, in isolation.
    - Each run records its model.
    - The context should roll, and Wallace should note what is about to fall out of it.
    - Wallace gets a notepad.
    - Reruns get the same context.
    - Context over the whole corpus is too early to design.
  - **Fourth review.**
    - A rerun's notes stay in the thread's one notepad, with their lineage annotated.
    - Threads and run records are the priority. Reruns, the notepad, and isolation can come later.
  - **Fifth review (2026-12-23, lead-directed).** Implement the desktop viewer ahead of slices 2–4, with threads left, conversation center and runs and analytics right. Group views by the thread of their saving attempt's run, including Unthreaded. Keep profile controls for later.
    - A human can save one summary chart through `thread save-view` or `POST /threads/{id}/views`. Hold the run slot (409 while busy) and writer lock. Record a human run and one deterministic `view_save` attempt including failures. Use CPM's thread analytics immediately before the save run so the chart excludes itself.
    - Store the counts as immutable Parquet with a `query_results` source thread and snapshot time. Title the bar view “as of” that UTC time. Rebuild the SQLite table transactionally with exactly one revision, result or thread source, retaining IDs, foreign keys and append-only triggers. Stop for review if the rebuild cannot preserve them.
    - Reject live recomputation on open because it would change the evidence behind a receipt (09, 12, 15, 16). See [plan 0016](../plans/completed/0016-thread-viewer.md) for checks.
- The design below was written by a development agent to that direction.
- Builds on invariants [01–03](../../INVARIANTS.md) (continuity and context outside the model), [0014](0039-desktop-and-remote-execution.md) (remote runs), [0015](0015-temperament.md) (temperament, Accepted), and [0020](../plans/completed/0020-transient-data-configurable-tools.md) (configuration rather than constants).

## Context

A run today is one prompt. Its record holds the prompt (`objective`), the actor, the attempts, the answer, and timestamps. Nothing records which runs belong to the same investigation, and each run starts a fresh model context. A follow-up question works only if the user retypes the IDs it depends on. The desktop groups the runs opened in one window and loses that grouping when the window closes ([desktop](../runbooks/desktop.md), "Analytics").

Work item [0010](../plans/active/0010-wallace-investigation-views.md) made dozens of runs and shows four gaps:

- **Nothing records the model.** Runs do not record which model ran them. The 17 Wallace runs were comparable only because the operator kept notes.
- **The exact model input is not recorded.** The objective is stored, but not the preamble version or anything else the model was given.
- **Investigations are not isolated.** On one state copy, Wallace reused a saved result that a different investigation had made as a workaround (0010, runs 35 and 37). Later comparisons needed a fresh copy of the state for every investigation.
- **Wallace has nowhere to keep working notes.** It cannot record what it has learned, what it has ruled out, or what is still open, so that a later prompt can continue from there. Invariants 01–03 require that state to live outside the model.

## Proposed decision

### 1. A prompt run is the audited unit; a thread is a circuit of prompt runs

- A **prompt run** is one prompt submitted to Wallace and the one run that answers it, as runs are today. It is the unit of audit. It records:
  - the prompt, verbatim;
  - the profile it was admitted under and the resolved model;
  - the preamble digest and the digest of the thread context it received (section 2), so the model's full input can be rebuilt exactly;
  - every attempt, the answer or the failure, and the timestamps.
- A **thread** is a circuit of prompt runs: a durable, isolated investigation that orders its runs over time and holds their shared context. It has an ID, a title, labels, a current profile, a notepad (section 3), and its prompt runs in order.
- Prompting happens in a thread. A prompt run's thread is set when it is submitted and never changes, and runs are never moved between threads (invariant 12).
- Every new Wallace prompt run belongs to a thread. `grundyoke wallace` without `--thread` creates a thread of one run. The desktop's conversation is a thread.
- Runs recorded before this change are not in a thread. Neither are operator tool calls (`grundyoke call`, `run-fec.py`). They remain reachable by ID under **Unthreaded**.
- A **rerun** is a new prompt run of the same prompt in the same thread. It names the run it repeats (`rerun_of`) and receives exactly that run's recorded context, including the notepad as it was then. The profile, and so the model, may differ. This makes a rerun a controlled comparison.
- Attempts, receipts, saved results, and views stay anchored to their prompt runs. A thread reaches them through its runs.

### 2. The thread's context rolls, and what is leaving is flagged

When a prompt run is admitted, CPM assembles the thread context deterministically (invariant 07). It is laid out in this order:

1. **The notepad**, which is always present (section 3).
2. **Earlier prompt runs, newest first, in full.** Each has its prompt, its answer or recorded failure (invariant 16), and the IDs its attempts committed: revisions, links, results, and views. The IDs are read through each tool's contract, as `run_inspect` does.
3. **Older prompt runs, reduced.** Each keeps only its prompt, status, and committed IDs.
4. **A pointer to anything older.** It gives the run IDs and says that `run_inspect` can read them, so nothing becomes unreachable (invariant 02).

The **budget** for each tier is part of the profile. It is measured in characters until token counts are captured. Data rows are never carried; data moves by ID (invariant 08).

**About to fall out.** At admission, CPM also computes which runs and notes will leave their tier when the next prompt run is admitted. They are marked in the context as "leaving full context after this run." The preamble tells Wallace to note on the notepad anything from them that the thread still needs before it gives its answer. CPM decides what leaves, deterministically. Wallace decides what is worth keeping.

**Record.** The receipt records:

- the context digest;
- each earlier run's tier;
- what was marked as leaving;
- the notes written in that run.

Whether Wallace keeps what matters then becomes a measured behavior, comparable across models and temperaments.

This rolls context **across** prompt runs in a thread. A single prompt run that overflows its own model context is a separate gap. Handling it needs token capture and is not covered here.

### 3. Wallace's notepad

- **Scope.** Each thread has one notepad. It is isolated like the thread itself (section 4).
- **Entries.** An entry is short text plus the IDs it refers to. Entries are appended and never edited. To revise or consolidate, Wallace writes a new entry that supersedes earlier ones (invariant 12). The notepad's current state is its unsuperseded entries. Its history is kept.
- **Writing.** Wallace writes entries through a new tool, `note_write`, recorded as an attempt like any other (invariant 09). Its policy effect is `write_notes`, permitted only within the run's own thread. The notepad is carried in every prompt run's context. `note_read` returns superseded entries and history on request.
- **Inference, not evidence.** Notes are labeled as Wallace's notes in the context and in the desktop and are never presented as evidence (invariant 14). A note cites evidence by ID.
- **Human notes.** Humans can read the notepad, add their own entries (author recorded), and supersede Wallace's entries (invariants 10, 11, 13). A human entry is carried like any other, which gives the human a way to steer the thread.
- **Over budget.** When the current notes exceed their budget, the newest are carried. The rest are marked as leaving, as in section 2, so Wallace can consolidate them.
- **Reruns.** A rerun receives the notepad as it was for the original run. Notes the rerun writes go into the thread's one notepad, decided by the lead. Every entry records its lineage, so a reader can tell which run produced a note and under which profile:
  - the prompt run that wrote it;
  - the run it reran, if any;
  - that run's model and profile digest.

### 4. Threads are isolated

- **Context.** Context and notes never cross threads.
- **Saved work.** Each saved result and view is attributed to its thread through its prompt run. In a thread, Wallace's `dataset_catalog` lists:
  - published revisions and links, which are the state's shared data;
  - saved results and views made in this thread.

  Another thread's result is used only when its ID is given explicitly. The operator's catalog, which is not in a thread, still lists everything.
- **Concurrency.** A state directory still has one writer, so the threads in one state run one at a time. Running many threads at once for simulations needs its own decision: either a state copy per experiment or a change to the writer lock.
- **Permissions.** Thread membership grants no permissions.

### 5. Changes to a thread are appended, never overwritten

- **Event log.** Title, label, and profile changes are thread events: who made the change, when, and the new value. A thread's current state is read from its latest events. Its history shows what was true when each prompt run started (invariants 12 and 15).
- **Labels.** Labels are free-text tags chosen by the human, with no fixed vocabulary (invariant 25).
- **Who can change a thread.** Only humans create threads and change their titles, labels, and profiles (invariant 13). Wallace works in a thread and writes to its notepad, but it cannot change the thread itself.

### 6. A profile is the configuration a prompt run is admitted under

- **What a profile is.** A profile is a small declarative document, stored with its SHA-256 digest, like a policy. It holds the model tag and the context budgets. Fields from other decisions join it once those are accepted, starting with [0015](0015-temperament.md)'s temperament digest and style block. A profile cannot widen permissions, skip a guard, or change a policy.
- **Changing a thread's profile.** A thread has a current profile. Changing it affects later prompt runs and appears on the thread's timeline. In experiment terms, a profile is an arm.
- **What each run records.** Each prompt run records its profile digest and the resolved model. A per-run override, used for one-off comparisons, is recorded as an override.
- **The default.** A default profile replaces today's `--model` default (invariant 25). Runs from before this change show their profile as unrecorded.

### 7. CPM owns threads and computes their analytics

- **Tables.** CPM owns the thread, event, profile, and note tables. `runs` gains nullable columns, migrated the same way as `query_results.source_link`:
  - `thread_id`;
  - `rerun_of`;
  - `profile_sha256` and the resolved model;
  - `preamble_sha256`;
  - `context_digest`.
- **`thread_inspect`** (read-only) returns:
  - the thread's prompt runs as a timeline, in recorded start order;
  - for each run, its prompt, model, status, elapsed time, context tiers, notes written, and the saved results and views it produced;
  - analytics: runs by status, attempts by tool and status, recorded tool time, profile changes on the timeline, and notes over time.

  Every number links to its records.
- **`thread_list`** (read-only) filters by label, by the status of the latest run, or by time. `run_list` gains a `thread` filter.
- **One source of numbers.** Analytics are computed in CPM, not in the renderer, so the desktop, the CLI, and the read-only MCP observer report the same numbers from the same records.

### 8. Surfaces

| Surface | Change |
|---|---|
| CLI | `grundyoke thread new / change / list / show` (slice 1; `note` comes with the notepad). `grundyoke wallace --thread N`, and `--rerun RUN` with reruns. |
| `serve` | `GET /threads` and `POST /threads`. `GET /threads/{id}` returns the timeline, notepad, and analytics. `POST /threads/{id}/events` changes the title, labels, or profile. `POST /threads/{id}/notes` adds a human note. `POST /runs` takes `thread` and `rerun_of`. |
| Wallace tools | `note_write` and `note_read`, restricted to the run's own thread. |
| Read-only observer | `thread_list` and `thread_inspect` through `grundyoke observe` and `serve` (slice 1). They are not MCP tools yet, so Wallace cannot list other threads before isolation is designed. |
| Desktop | A thread list beside the conversation. Opening a thread restores its prompt runs as a conversation and shows its notepad. **Analytics** shows the selected thread. A control changes the thread's profile, starting with its model. |

### 9. Future directions (not decided here)

- **Wallace threads.** Threads that Wallace can create, branch, or work with itself. They need their own decision on authority (invariant 13).
- **Context across threads**, including context over the whole corpus. One example is importing another thread's notes or references explicitly. Any design must preserve the isolation in section 4.
- **Concurrent threads** for simulations (section 4).
- **Model-written summaries** of runs that are leaving context, recorded as their own evidence.
- **Overflow within a single prompt run**, once token usage is captured.

## Alternatives

- **Thread → prompt → run (first draft).** A prompt entity separate from its run. The lead's model is one prompt, one run, with reruns as new runs, so the extra layer is not needed. `rerun_of` links a rerun to its original.
- **Threads without context.** Rejected by the lead: a thread is an investigation, and its prompts build on each other.
- **A fixed window that silently drops runs.** Wallace would lose information without knowing it. Flagging what is leaving lets Wallace keep what matters, and the receipt shows whether it did.
- **Context assembled by the model** through history tools or summaries. That is non-deterministic, hard to rebuild exactly, and different for each model. With deterministic assembly, reruns stay comparable. Model summaries remain a future option.
- **Editable notes.** Simpler, but a note's history and its author would be lost (invariant 12).
- **Notes as saved results or as policy-free free text in answers.** Answers are already carried in context, but they are written for the human, so Wallace cannot keep working state in them without the human reading it as findings. A separate notepad keeps Wallace's working state apart from its findings (invariant 14).
- **A shared catalog across threads.** This is today's behavior, and it let one experiment's intermediate results leak into another.
- **A separate state per thread.** It gives the strongest isolation, but duplicates published data. It remains an option for running simulations concurrently.

## Consequences

- **Comparable runs.** Prompt runs become comparable by model, profile, and context, as [0015](0015-temperament.md)'s experiments and later simulations need.
- **Follow-ups.** A follow-up no longer needs repeated IDs, because the context and the notepad carry them.
- **Changed Wallace behavior.** Wallace gains two tools and a preamble obligation: note what is leaving context. How well a model meets the obligation is measured, not assumed.
- **Thread-dependent catalog.** `dataset_catalog` behavior depends on the calling run's thread.
- **Desktop and serve.** The desktop's window-scoped analytics (`RunAnalytics.svelte`, `TimelinePane.svelte`) move onto `thread_inspect`. `serve`, `remote.cjs`, `grundyoke.cjs`, and their tests gain thread and note operations.
- **Personality.** Personality settings wait for 0015. Until it is accepted, a profile sets the model and the context budgets.
- **Build order.** This is large enough to build in slices, each verified on its own. The lead directed slice 1 first.
  1. **Threads and prompt-run records** (directed 2026-12-23):
     - threads and thread events, with title, labels, and profile;
     - profiles that hold the model;
     - runs recording their thread, profile, model, and preamble digest;
     - read-only `thread_list` and `thread_inspect`, with the timeline and analytics computed in CPM;
     - `run_list` filtered by thread;
     - the CLI and `serve` thread operations;
     - a desktop window that keeps its prompts in one thread.
     Implemented and verified on 2026-12-23: [work item 0015](../plans/active/0015-threads.md), [runbook](../runbooks/components/threads.md).
  2. Rolling context and reruns.
  3. The notepad and leaving notices.
  4. Isolation of the catalog.
  5. The desktop's thread list, thread analytics, and profile controls.

## First durable proof

On the Mac, through `serve`:

1. Create a thread "FEC committee labels" and label it `fec` and `labels`.
2. Ask for the recipient committees in result 1. Then ask, without repeating any ID, for the same graph with names. The second run's recorded context should hold the first run's answer and IDs.
3. Lower the thread's context budget so that the first run is marked as leaving. Check whether Wallace notes it, and that the receipt records both the marking and any note.
4. Change the thread's profile to a second model and rerun the second prompt. The rerun's context digest should equal the original's, and its receipt should name the new model.
5. In a second thread, ask the same question. That thread's catalog and notepad should show nothing from the first thread.
6. Close and reopen the client.

The first thread should then show its prompt runs in time order with each run's model, the profile change, its notepad and that notepad's history, and analytics that match the receipts. An older run should still open by ID under **Unthreaded**.

## Sixth review (2026-12-23, lead-directed)

The lead directed slices 2 and 3 and accepted [0015](0015-temperament.md) as written. Store exact serialized context with its digest in an immutable per-run record. Replay requires that record, uses its original objective and context in the original thread, and records today's profile, model and grants independently. Pre-snapshot runs cannot be replayed exactly. Treat context as quoted history. Budget the serialized tiers in characters. Forecast pressure using the known prompt and the previous full tier, mark uncertainty about the next answer and record actual evictions. A missed required handoff is a visible failure. Append notes with same-thread citations and author lineage. Only human operations change profiles. The CLI and HTTP expose the same operations.

Use versioned TOML for human temperament files. Keep the default neutral. The application composition root connects preference to Wallace, keeping policy enforcement in CPM, without a new dependency from Wallace to CPM. Leave experiments and unsupported behavioral traits explicit. See [plan 0018](../plans/active/0018-context-notes-temperament.md).

## Slice 4: catalog isolation (directed 2026-12-23 through plan 0020)

The lead directed slice 4 in the [Claude assignment](../plans/completed/0020-claude-handoff.md). A development agent implemented it as section 4 reads, without changing the explicit-ID rule. The accepted implementation follows these rules.

- **Ownership.** Saved work belongs to the thread of the run whose attempt saved it. A human summary view therefore belongs to the thread it summarizes.
- **Results by explicit ID** stay usable across threads under normal policy, as section 4 says. That covers `dataset_catalog {result}`, `result_page`, `dataset_query {result}`, and `view_save` over such a result.
- **Views are not opened across threads.** Section 4 grants the exception to results only, so `view_catalog {view}` from another thread answers as if the view were missing.
- **Saved queries are saved work of their thread.** Section 4 lists only revisions and links as shared. A thread lists its own saved queries, resolves a name to its own latest version, and saves only its own attempts. The last rule matches the existing `run_inspect` scope.
- **What remains visible.** Global ID sequences and per-name saved-query versions show that other work exists, but not its content. Numbering versions per thread would change `saved_queries` and needs its own record.

A blanket ban on explicit cross-thread IDs would amend section 4 and needs a new record. See the [threads runbook](../runbooks/components/threads.md#isolation).

## Acceptance

The lead wants follow-ups to build on earlier prompts and wants to inspect how that context influences the model. CPM selects and records the history at admission. Wallace uses that history and can write its own working notes in the same thread. The desktop receipt exposes the material the model received. See the [verification record](../plans/active/0018-context-notes-temperament.md#thread-context-acceptance).
