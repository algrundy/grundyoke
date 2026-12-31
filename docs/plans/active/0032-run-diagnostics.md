# 0032 — Run diagnostics: inspect, count and export what Wallace did

- Status: Accepted by the lead on 2026-12-27. Accepted is not Verified.
- Implementation: slices 1 and 2 and the gap fixes (decision 8) and slices 3 to 6 built on branch `diagnostic`, not yet Verified (see below).
- Owner: development agent
- Date: 2026-12-27
- Decided by: the lead. The lead asked for a diagnostic dashboard to inspect, export and keep statistics on runs. A development agent wrote the details.
- Subsystems: `cpm` (read-only queries), `grundyoke` CLI and `serve`, `ui/desktop`
- Invariants: 08, 09, 10, 12, 14, 15, 16, 20, 21, 25, 26
- Builds on: [0007](../../decisions/0039-desktop-and-remote-execution.md), [0009](../../decisions/0038-datasets-queries-and-results.md), [0014](../../decisions/0039-desktop-and-remote-execution.md), [0018](../../decisions/0018-thread-centric-analytics.md)

## Context

The side panel lists attempts with arguments cut off. Comparing attempts, or runs, means reading them one by one.

One FEC Committee Master session showed several different problems that look alike in that list:

- arguments the tool does not accept (`dataset` to `fec_profile`, `table` to `fec_propose_table`);
- a wrong type (a number where a boolean belongs);
- proposals with a missing or unaccepted `sha256`, including a value no download in the log returned;
- notes refused for a citation outside the thread, or for no cited run;
- a proposal call marked `completed` although the proposal was rejected.

Policy allowed most of these calls. "Failed" alone does not say what went wrong, and "completed" does not say the work succeeded.

## Decision

1. **A diagnostics view in the desktop** (Electron), read-only, over records CPM holds. CPM stays the source of truth. No new store.
   - The starting design is the lead's Vux "Snoop" mock: run cards, a status banner, a timeline and a detail panel. It is expected to change once used.
   - Lanes are attempts within a run, grouped by run for a thread. Each attempt is one bar. CPM records no phases within an attempt, so none are drawn.
   - Lines join a recorded output value (hash, artifact digest) to the attempt that uses it. A value with no recorded source is flagged for review. The flag is not a finding of fabrication.
   - **Copy for review:** one file for selected attempts or a run, with whole arguments and results, errors, model, policy decisions and the documentation returned to Wallace.
2. **Call status and outcome are shown separately.** Status says whether the tool ran. Outcome says what it decided, such as a definition accepted or rejected.
3. **Each unsuccessful attempt gets a class**, derived by code from recorded fields: invalid arguments, policy denial, check rejection, runtime error, or unclassified. The original error is always shown beside it. No model assigns classes.
4. **Full detail on demand.** Arguments, result and error are shown whole, with copy. Lists may shorten text and must say that they did.
5. **Three levels: thread, run, attempt.** The view groups by thread; a thread opens into runs, and a run into attempts. Every attempt links back to its run and thread.
   - **Tool summary.** Selecting a tool shows its successes, failures by class and policy violations (denials and refused writes), and lists the calls behind each count. Each call opens in its run and thread.
   - **Across threads.** The same summary spans all threads, and each call keeps its context: thread, run, objective, model and profile.
   - **Filters and counts** by thread, run, model, tool, class and date. Every rate shows its numerator and denominator (26).
   - **Search** over objectives, arguments, results and errors.
6. **Export** of the filtered attempts as JSON Lines, one attempt per line, with run, thread, model and artifact digests. The export records its filter and row count. Nothing is silently capped.
7. **The same from the CLI** (10).

8. **Gaps are closed before the next slices** (lead, 2026-12-29), so counts across threads are not built on misfiled records.
   - **Refused calls are recorded.** A tool name that does not exist or was not offered is a `denied` attempt, whether CPM or the model runtime refused it. Nothing runs either way.
   - **Failed checks** that return as errors are `check_rejection` with outcome `rejected`. A request outside the run's thread is a denial.
   - **`component_failure`** is its own class. The record names the component, version, artifact digest, source, kind of failure, error, and a remedy. The remedy is fixed text per kind, written in code. A remedy suggested by Wallace would be shown as his and is not built.
   - **Times** are stored in UTC and shown in the viewer's zone with the zone named. Exports stay UTC. Component calls show queued, executing and committing times.

## Slices

Each slice is usable and checked before the next starts (21).

1. **One thread.** Runs, then attempts on the timeline, with status, outcome, class and the detail panel. JSON Lines export from the desktop and CLI. Proven by reopening the Committee Master session and finding each problem listed above.
2. **Tool summary** within a thread, with links to each call.
3. **Across threads.**
4. **Copy for review.**
5. **Lineage lines** and unsourced-value flags.
6. **Search.**

### Timing

`attempts.started_at` and `finished_at` use `CURRENT_TIMESTAMP`, which has one-second resolution. Short attempts would show as zero length or overlapping. New rows need millisecond times. Old rows stay as recorded: order them by attempt ID and mark their durations as approximate.

## Alternatives

- **Widen the side panel.** Cheap, and fixes truncation only. No comparison, counting or export.
- **Export only, analyse in a notebook.** Less to build, but the operator path stays outside the application (17).
- **OpenTelemetry as the basis.** It supplies instrumentation and transport; storage and the view would still be needed. Pipelines may sample or drop data, and a missing attempt is not acceptable here (16). An exporter from receipts to traces is a deferred follow-on, taken up when something needs to consume it.
- **A separate analytics database.** A second record of the same events, without a demonstrated need (20, 22).
- **Let Wallace classify and summarise failures.** Puts the subject of the diagnosis in charge of it (07, 14).

## Consequences

- Failures can be counted and compared across models.
- Classes depend on errors being distinguishable. Where CPM records only text, the first slice may need a structured error field, which is a schema change to agree before building. Older rows stay `unclassified`.
- Threads are isolated (18). Cross-thread counts and search are for the operator only and must not become readable by Wallace.
- Exports can contain source data and prompts. They are written only where the operator chooses.

## Resolved

**Outcome is a structured field recorded for every attempt** (lead, 2026-12-27; to be revisited once used). Older attempts stay `unclassified`.

## Implementation

- **Recording.** `attempts` gains `outcome`, `failure_class`, `started_ms` and `finished_ms`. Two SQLite triggers fill them on every path that settles an attempt, including cancel and recovery (`crates/cpm/src/diagnostics.rs`). A tool reports a failed check with `result.status = "rejected"`, and refused arguments with `error_kind = "invalid_arguments"` in its output.
- **Outcome values:** `accepted`, `rejected`, `denied`, `error`. `accepted` means the call completed and reported no rejection, not that its work was right.
- **Reading.** `diagnostics_thread`, `diagnostics_attempt` and `diagnostics_export` in CPM. They are not capabilities, so Wallace cannot call them.
- **Surfaces.** `grundyoke diagnostics thread|attempt|export`; `GET /threads/{id}/diagnostics`, `/threads/{id}/diagnostics/export`, `/attempts/{id}`; the desktop's Diagnostics button.
- **Export.** The first line records the filter and row count; each later line is one whole attempt.

- **Gap fixes (2026-12-29).** `wallace` reports calls its runtime refuses through a hook; `Coordinator::refuse` records them. The run continues: Wallace gets two tries at a tool name, then is told to carry on without it and say so (lead, 2026-12-29). The 40-turn limit bounds a model that keeps calling. A refused call also suppresses the other calls in the same model turn. The classification trigger is now dropped and recreated at migration, so a state made by an earlier build gets the current rules.

### Slices 3 to 6 (2026-12-29)

- **Across threads.** `diagnostics_report` takes scope filters (thread, model, date, search) and counts what remains, beside the total recorded. `serve` has `GET /diagnostics`, `/diagnostics/export` and `POST /diagnostics/review`; the per-thread diagnostics routes are gone, so desktop and server must match. CLI: `diagnostics report`.
- **Copy for review.** One Markdown document: ticked calls or a run, whole, with lineage, policy sources, run results, and any `fec_documentation` call of those runs. CLI: `diagnostics review`.
- **Lineage.** For Wallace's calls, each SHA-256 or digest argument is traced to an earlier completed call of the same thread, the prompt, the admitted context, or the artifact registry. A call that echoes its own argument does not source it. Lines are drawn within a run.
- **Search.** Case-insensitive substring over objective, tool, decision, arguments and output, in CPM.

## Known gaps

- Only whole 64-digit hex values are traced. A shortened or malformed hash is not flagged.
- A registry match means the artifact exists, not that the run was shown it.
- Report, attempt detail and search read every recorded attempt each time. Fine at today's size; it will need indexing or paging as records grow.

- A lookup of something that does not exist, such as an unknown revision, result, field or dialect, still reads `runtime_error`.
- A call that arrives after its run has ended records no attempt.
- Built-in tools have no queue, so they record start and finish only.
- Rows recorded before a fix keep the class they were given.

## Verification

In a development agent's Linux workspace (Rust 1.100.1, DuckDB 1.5.3), 2026-12-27:

- `cargo test -p cpm -p grundyoke --locked` passed; clippy on `cpm`, `grundyoke` and `sact` reported nothing; `check-crate-edges.py` passed.
- `npm run build` and `npm test` (33 tests) passed in `ui/desktop`.
- A stand-in model endpoint drove `grundyoke wallace` for two runs of one thread: 10 attempts, 6 `invalid_arguments`, 4 `accepted`, all with millisecond times. CLI and `serve` returned them; `serve` refused a request without its token.
- The view was rendered in headless Chromium from those records, with the desktop bridge replaced by a stub.

After the gap fixes, 2026-12-29, same kind of workspace:

- `cargo test --workspace --locked` passed; clippy on `cpm`, `grundyoke` and `wallace` with all targets reported nothing.
- `npm run build` and `npm test` (33 tests) passed in `ui/desktop`.
- A stand-in model drove one run that recorded an accepted call, two `invalid_arguments`, a thread-scope denial, and a `denied` attempt for the invented tool `shell_exec`. A second run called `shell_exec` three times: three `denied` attempts, then a valid call, and the run completed.
- `component_failure`, component phases and `check_rejection` from an error are covered by unit test only.

After slices 3 to 6, 2026-12-29, same kind of workspace:

- `cargo test --workspace --locked` passed; `cargo clippy --workspace --all-targets` reported nothing; `check-crate-edges.py` passed.
- `npm run build` and `npm test` (34 tests) passed in `ui/desktop`.
- A stand-in model drove two runs in two threads. CLI and `serve` returned the cross-thread report, search, unsourced filter, export and review; `serve` refused a request without its token.
- The view was rendered in headless Chromium from that report with a stub bridge and one added lineage link; no page errors.

## Not verified

- A real failing component.

- The view inside Electron, local or remote, including the save dialog and clipboard.
- Migration of the real Smackstation state, and the Committee Master session that slice 1 names as its proof.
- A build or tests on macOS or Smackstation, and tests of crates other than `cpm` and `grundyoke`.
- `denied` and `rejected` through a live run (covered by unit test only).

## Token counts per turn (2026-12-30)

The recording half of [decision 0034](../../decisions/0034-gaps-found-dogfooding.md) D4b, directed by the lead. `wallace::meter` reads each model reply on the transport; CPM appends it to `model_turns`; the report carries `turns` for each run, the export header carries `model_turns`, the review lists them, and the view prints one line under each run.

Verified in an agent workspace on Linux:

- `cargo test --workspace` passed against DuckDB 1.5.3; `cargo clippy --workspace --all-targets` reported nothing; `check-crate-edges.py` and `check-doc-links.py` passed.
- `npm run build` and `npm test` (34 tests) passed in `ui/desktop`.
- A stand-in model drove `grundyoke wallace`. Run 1 called the invented tool `shell_exec`, then `dataset_catalog`, then answered: three turns recorded, including the refused one. A second run on a fresh state looped to the 40-turn limit and failed with all 40 turns recorded.
- The view was rendered in headless Chromium from the first run's report with a stub bridge; no page errors.

Not verified: a real model, so whether Ollama reports these counts and what they are on Smackstation; the view inside Electron; macOS; migration of the real Smackstation state. A run with no tool calls shows its counts in the thread view, not under All threads, which hides such runs.

`cargo fmt --all --check` still reports `capability-sdk/src/lib.rs` and `cruntime/src/vact/host.rs`, which this change does not touch.
