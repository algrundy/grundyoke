# 0018 — Context, notes and temperament

Lead-directed on 2026-12-23. Owner Codex. Decisions 0018, 0015 (accepted by the lead), 0010, 0014, 0007 and 0020. Keep catalog isolation and registry work separate from external service removal and hard-coding review.

## Checks

- 01, 02, 07, 08, 12, 15 — CPM tests for deterministic bounded assembly, exact snapshot reuse, immutable notes, same-thread references and reconstructed inputs.
- 09, 10, 13, 14, 16 — policy, CLI and serve tests for actor scope, note history, warnings, busy refusal and failed outcomes.
- 17, 21, 22, 25 — UI and CLI demonstrations, profile validation, workspace tests, desktop tests and both fitness scripts. See [map](../../invariant-checks.md).

## Progress

CPM now captures immutable bounded history, enforces note scope and preserves replay inputs. CLI, HTTP, local and remote desktop bridges expose replay, human corrections and profile changes. The renderer shows notes, warnings and receipts. See [threads](../../runbooks/components/threads.md) and [preference](../../runbooks/components/preference.md). Decision 0015 is accepted. Its initial parameters and selection are implemented. Validation remains separate.

## Verification

On this Mac with DuckDB in target/debug/deps and DUCKDB_DOWNLOAD_LIB=1, workspace check and Clippy with tests passed. Cargo test --workspace passed 91 tests including documentation tests, CPM replay, scope and pressure, policy, contracts and the HTTP server suite. Desktop npm test passed 22 tests and npm run build passed.

- `python3 scripts/check-thread-memory.py` used real CLI and CPM calls, temporary state and a scripted model. Thread 1 runs 1 and 2 carried history. After human note 1, replay 3 switched model tags with identical input and context digest effc98756cf0fa6315d125007e21ae4fa1d6b04eeb5315114f93292df1df9248. Thread 2 run 4 excluded thread 1 history. Thread 1 run 5 marked run 3 and committed Wallace note 2. Run 6 deliberately failed for missing the handoff.
- Thread 2 runs 7 and 8 tested two deference settings. See [E-0001](../../experiments/E-0001-temperament.md). No views created in these trials.
- Separate, automated real Electron window on the Mac with a temporary state and scripted endpoint. Opened thread 1 with runs 1 and 2, submitted a human note, clicked Rerun #2 and confirmed run 3 replayed the original request. Checked page width at 850 pixels. This did not check every small-screen interaction.
- Smackstation SSH returned “No route to host”. No new deployment, remote window or live 32B inference verified. The earlier 4810 deployment evidence belongs to [plan 0016](../completed/0016-thread-viewer.md). The forecast cannot know future answer sizes. Real handoff quality, labeled metrics, grundy-sim writer changes and transfer remain open.

Separate assignments go to [Gemini](0019-gemini-handoff.md) and [Claude](0020-claude-handoff.md).

Both fitness scripts passed on the Mac. The edge check covered 12 crates, and the link check covered 468 relative links.

## Thread context acceptance

The lead accepted decision 0018, including its thread-local notepad and deterministic history selection. All five slices are present. For the other slices see [thread records](0015-threads.md#verification), [viewer and summary snapshots](../completed/0016-thread-viewer.md#verification), [profile controls](0017-thread-controls.md#verification) and [catalog isolation](0020-claude-handoff.md#task-3-evidence).

The desktop receipt now has **What Wallace received**. Open an earlier prompt to read the reply or failure carried into the run. A reduced entry contains the prompt, status and references. The same receipt shows the notes available at admission, any handoff and the original run ID for a replay. The raw receipt remains available for inspection.

CPM now budgets the incoming prompt’s reduced entry when even its minimum full entry would exceed the full tier. The earlier forecast missed reduced runs that this entry would displace. The regression test `reduced_only_history_forecasts_the_next_prompt` exercises the zero-full-budget case. Forecasts still depend on answer length, which is unknown until the run finishes.

### Verification

From the Mac, the operator API connected over SSH to an isolated Smackstation server using a copy of the pre-threads FEC demonstration state. Receipts are in `/home/smackman/grundycraft/scratch/thread-proof.MeEjlx/state`. The real-model trial used the previously verified backend at 4958e35. The forecast regression and desktop checks used the updated branch.

| Thread and run | What the receipt shows |
|---|---|
| 1, run 17 | On `qwen3:32b-8k`, saved result 2 and connections view 120. |
| 1, run 18 | The follow-up supplied no IDs. Its full history included run 17, the answer and the view reference. Wallace published revision 3 to look up committee names. This run did not save a named graph. |
| 1, run 19 | With a zero full-history budget, runs 18 and 17 appeared in reduced history. CPM marked run 18 as leaving full history. Attempt 136 wrote thread note 1, citing run 18. |
| 1, run 20 | After a profile change to `qwen3.5:9b`, replayed run 18. The two context digests matched (`3fe0f55cea6f479ad8bc93560ababa9e686800f4814c309ec89f0d2c55934e61`). The snapshot predated note 1. After several failed attempts, the replay saved view 161 over result 3. |
| 2, run 21 | Started with empty history. The completed catalog and note reads returned no thread-owned results, views or notes. |

Reopened the stored trial in a real remote-mode Electron window on the Mac. Opened thread 1 and its note, expanded replay 20’s receipt and confirmed run 18 as its origin, run 17 as carried history and view 120 as a reference. Opened legacy run 11 under Unthreaded. A separate local-mode Electron trial added a note, replayed a prompt, inspected its earlier input and checked the layout at 850 pixels.

Mac checks passed: 99 Rust tests including doctests, workspace check and Clippy with all targets, 22 desktop tests, production renderer build, thread-memory smoke test and both repository fitness scripts. The trial demonstrates how the models used recorded context. FEC counts, committee-name accuracy and relative model quality were not independently evaluated. The scope here was branch verification in disposable state.

### Remaining Smackstation verification for Claude

Use the existing checkout `/home/smackman/grundycraft/scratch/thread-context-final.IwDq11`. The first locked workspace suite stopped in `unexpected_crash_recovers_interrupted_run_on_restart` with “grundyoke serve exited prematurely” at crates/grundyoke/tests/serve.rs:214. Nine other serve tests passed. This test passed on the Mac. The Linux log does not identify the server's startup error. The build and smoke commands after the suite were chained and did not run.

1. Export `DUCKDB_DOWNLOAD_LIB=1` and `LD_LIBRARY_PATH="$PWD/target/debug/deps${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}"`. Inspect tests.log and run `cargo test --locked -p grundyoke --test serve unexpected_crash_recovers_interrupted_run_on_restart -- --nocapture`. If it fails, capture the child server's stderr and diagnose its exit. If a code change is needed, make it on the shared local branch and copy it to the scratch checkout. Preserve the crash-recovery assertions.
2. Run `cargo test --locked --workspace`, `cargo build --locked -p grundyoke` and `python3 scripts/check-thread-memory.py` there. Record individual outcomes, including whether the initial failure reproduced.
3. Add the Linux results here. If code changed, repeat the affected checks and both fitness scripts. Keep the work on the local branch for review. The user requested a handoff before completing this verification.

The accepted 0018 decision, the moved 0020 decision, the real-model trial and the Electron window checks above are already recorded. The still-open research questions for temperament belong to 0015.
