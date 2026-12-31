# 0017 — Thread controls and default model

Owner Codex, reviewer human lead. **Completed 2026-12-24.** The live Smackstation check was finished by Claude Code on the [0024 deployment](0022-smackstation-service-and-wake.md). The lead requested the 32B-8K default and the remaining desktop controls. This first chunk uses the existing profile, thread events and writer slot of [0018](../../decisions/0018-thread-centric-analytics.md), [0007](../../decisions/0039-desktop-and-remote-execution.md) and [0014](../../decisions/0039-desktop-and-remote-execution.md). No new permissions, storage or service. Follow [0020](0020-transient-data-configurable-tools.md) by retaining explicit model overrides.

## Checks

- 09, 12 and 15 — compare profile history and receipts before and after editing. Run the existing thread event and admission tests.
- 10, 13 and 16 — validate fixed IPC arguments, exercise both bridges, preserve busy refusal and recorded failures.
- 17 and 25 — exercise the launcher, narrow window and model overrides, record any unavailable runtime. Run both fitness scripts, Cargo checks and desktop tests. See the [map](../../invariant-checks.md).

## Progress

The live host refused routing over SSH. Verify in an isolated Mac state first. Context, notes, isolation and the broader roadmap remain separate chunks.

Both Smackstation launcher copies now request qwen3:32b-8k for new threads even when the server was started on 9B. The repo copy retains the Documents launcher's explicit --model and opt-in --pull behavior. Local desktop, run-fec and serve defaults also use the requested model. Existing threads keep their profile until the human changes it.

ThreadSettings uses the existing CLI and HTTP thread events. See [desktop](../../runbooks/desktop.md) and [remote](../../runbooks/remote.md). No schema migration or server restart is required for these client controls.

## Verification

- Mac — the downloaded DuckDB library now links using LIBRARY_PATH. Workspace tests passed (88), including thread admission, immutable history, fresh-directory reads and 409 refusal. Workspace check and Clippy with tests passed. Desktop build and all 20 tests passed. The launcher test checks default and override with SSH and the GUI launch mocked. Both fitness scripts passed.
- Real local Electron in isolated state `/tmp/gy-thread-controls.C5okUK` — thread 1, run 1 recorded qwen3:32b-8k. Edited name to Local verification, added scratch and profile test, changed to qwen3.5:9b. Events 2–5 appeared in CLI history. Run 2 used 9B and run 1 retained 32B. Both recorded failed HTTP requests to the unavailable local Ollama endpoint. Electron zoom narrowed the available layout and both Threads and Runs toggles exposed the right records. Restored zoom and quit. A first-launch database error found during this walk was fixed and retested through the CLI and regression test.
- Real remote bridge to a temporary Mac serve instance with a 9B default on 49571, isolated state `/tmp/gy-remote-check.oyxM6A` — thread 1 run 1 recorded 32B and failed at the offline model. Events 2–6 renamed, added and removed a label and switched models twice. Stopped the temporary server.
- Not verified — Smackstation SSH returned “No route to host”. No remote changes, successful inference, live competing save or backup restore. Next verify the installed tag and actual context size, start a fresh thread with the Documents launcher, inspect the model and answer, then verify a profile edit there. The prior deployment and backup remain documented in [0016](../completed/0016-thread-viewer.md).
- Smackstation, 2026-12-24 (closes the item above). Live 4810 on `b6ccb5f` under the systemd unit, state `remote-verify`, reached through the launcher's API over SSH. Run 24 started thread 4 with `qwen3:32b-8k` (profile `4c5d02c7…`), completed in 32 s, and answered with the two published revisions after one failed `dataset_catalog` attempt with a bad argument that it retried. A human event set title, label and model `qwen3.5:9b` (events 5–7, profile `492cc525…`). Run 25 joined thread 4 and ran on `qwen3.5:9b` without an override, while run 24 kept 32B. A change sent during run 25 got `409`. The launcher itself woke the suspended box and opened the desktop. 9B's answer wrongly said the thread runs on 32B, though the record is correct. That is a model accuracy issue, likely from carried context, and not a profile fault. A live competing save and a backup restore were not exercised.
