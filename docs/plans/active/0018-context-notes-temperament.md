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
