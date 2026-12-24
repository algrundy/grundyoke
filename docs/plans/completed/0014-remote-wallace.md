# 0014 — Remote Wallace execution (Mac Electron client, Smackstation runtime)

- **Owner:** development agent (Gemini), for the human lead
- **Status:** **completed 2026-12-24** (closed at the lead's direction; originally implemented and verified 2026-12-22 on `remote-wallace`, then hardened in the repair pass and bounded-download/shutdown follow-up below). Later extended on `grundyoke serve` and the remote Electron transport under accepted [decision 0018](../../decisions/0018-thread-centric-analytics.md) for threads and prompt runs ([plan 0015](../active/0015-threads.md#verification)), the thread viewer and saved summary views ([plan 0016](0016-thread-viewer.md#verification)), desktop thread/model controls and `run-smackstation.py` ([plan 0017](../completed/0017-thread-controls.md#verification)), and context snapshots, reruns, and notes ([plan 0018](../active/0018-context-notes-temperament.md#thread-context-acceptance)). Several items under [Unverified / limitations](#unverified--limitations) were met later: remote Electron Views over a saved FEC DuckDB/Parquet view in [plan 0010](../active/0010-wallace-investigation-views.md#verification) (`run 11`, `result 1`, `view 69`) and [plan 0016](0016-thread-viewer.md#verification), live mid-run planned drain via `tmux` Ctrl+C in the [Repair pass](#repair-pass-2026-12-22-foreground-ctrlc-and-blocked-settlement) below, local-mode Electron GUI launch in [plan 0017](../completed/0017-thread-controls.md#verification) and [plan 0018](../active/0018-context-notes-temperament.md#thread-context-acceptance), and full Smackstation verification of the updated `serve` suite in [plan 0018](../active/0018-context-notes-temperament.md#smackstation-verification). The capability registry follow-up moved to accepted [decision 0022](../../decisions/0022-capability-sources-component-only.md) ([plan 0021](0021-capability-sources.md#verification)). Deferred operational items (`systemd`, GitLab deployment, Wake-on-LAN, concurrent recorded runs) and remaining remote-runtime limits live in [decision 0014](../../decisions/0014-remote-wallace-execution.md#consequences) and the [remote runbook](../../runbooks/remote.md#architecture-control-flow-and-failure-modes).
- **Decision record:** [decision 0014](../../decisions/0014-remote-wallace-execution.md) (Proposed).
- **Runbook:** [Remote Wallace execution](../../runbooks/remote.md).

## Objective

Enable running the Electron desktop on a MacBook while Smackstation (`192.168.0.73`, Fedora, RTX 4090) hosts Wallace, Ollama, and the Grundyoke runtime (`grundyoke serve`). Submitting an objective returns a durable CPM run ID; closing the Mac app mid-run detaches subscriptions without cancelling the server-owned run; reopening the app lists server runs, reconnects to an active run or reopens a completed answer and receipt; a second client can observe the active run while a second submission receives a clear busy response; and explicit cancellation settles before admitting the next run.

## Scope

- **In scope:**
  - `cpm::recover`, `cpm::try_inspect`, and `cpm::lookup_artifact` helpers sharing existing CPM initialization, partial-file cleanup, `interrupted` recovery, and read-only inspection paths.
  - `grundyoke serve` subcommand using Axum on loopback (`127.0.0.1:4810` default; non-loopback refused) with private `0600` bearer token authentication (constant-time comparison).
  - HTTP/SSE endpoints: `GET /health`, `POST /runs`, `GET /runs`, `GET /runs/{id}`, `GET /runs/{id}/events`, `POST /runs/{id}/cancel`, `GET /artifacts/{digest}`, `GET /views`, `GET /views/{id}`.
  - Process-supervised execution of `grundyoke wallace` (`<state>/server.lock` on server; `<state>/writer.lock` held exclusively by the active child; `SIGTERM` + grace escalation to `SIGKILL` + `cpm::recover` settlement before releasing writer slot; `SIGTERM`/`SIGINT` drain on planned shutdown; private stdin-EOF watchdog exiting `137` without recording `cancelled` on unexpected server crash so next startup recovers `interrupted`).
  - Electron remote transport (`ui/desktop/electron/remote.cjs`) behind the narrow sandboxed preload bridge (adding `listRuns`), keeping local mode intact, releasing subscriptions without cancelling on window close, displaying server runs and tool receipt/evidence references in Activity, and `./run-grundyoke.py --remote URL --token-file PATH` (also unsetting inherited `ELECTRON_RUN_AS_NODE`).
  - Proposed ADR `0014`, runbook `docs/runbooks/remote.md`, and `ARCHITECTURE.md` / `docs/runbooks/desktop.md` updates.
- **Out of scope:**
  - `systemd` installation.
  - GitLab deployment / pushing to GitLab.
  - Wake-on-LAN.
  - Capability registry (decision `0013`).
  - Concurrent recorded runs.

## Affected crates, contracts, and documents

- `Cargo.toml`, `Cargo.lock` (added `axum = "0.8"`, `futures-util`, `rand`, `subtle`, and `tokio` `net`+`process` features).
- `crates/cpm/src/local.rs`, `crates/cpm/src/components.rs`, `crates/cpm/src/lib.rs`.
- `crates/grundyoke/Cargo.toml`, `crates/grundyoke/src/main.rs`, `crates/grundyoke/src/serve.rs`, `crates/grundyoke/tests/serve.rs`.
- `ui/desktop/electron/remote.cjs`, `ui/desktop/electron/grundyoke.cjs`, `ui/desktop/electron/main.cjs`, `ui/desktop/electron/preload.cjs`, `ui/desktop/src/WallacePane.svelte`, `ui/desktop/tests/remote.test.cjs`.
- `run-grundyoke.py`.
- `docs/decisions/0014-remote-wallace-execution.md`, `docs/decisions/README.md`, `docs/runbooks/remote.md`, `docs/runbooks/desktop.md`, `ARCHITECTURE.md`.

## Verification (2026-12-22, MacBook + Smackstation Fedora 45 / RTX 4090)

### Automated tests

- **Rust (`cpm` + `grundyoke`):** Passed on both macOS and Smackstation (Fedora 45):
  - 9 `cpm` unit tests.
  - 1 `grundyoke::serve` unit test (`stubborn_cancel_keeps_slot_occupied_until_sigkill_and_recovery`, proving writer-slot retention during grace period, `SIGKILL` escalation, `interrupted` recovery, and `.tmp*` partial file cleanup).
  - 6 black-box `grundyoke serve` integration tests (`crates/grundyoke/tests/serve.rs`) against the compiled `grundyoke` binary and a local OpenAI Responses API mock:
    - `lifecycle_auth_busy_multi_observer_disconnect_and_reconnect`
    - `explicit_cancellation_settles_and_admits_next_run`
    - `planned_shutdown_drains_active_run`
    - `unexpected_crash_recovers_interrupted_run_on_restart`
    - `artifacts_endpoint_serves_only_recorded_digests`
    - `refuses_non_loopback_bind_and_loose_token_permissions`
- **Desktop (`cd ui/desktop && npm run build && npm test`):** Vite bundle built cleanly; all 14/14 tests passed (all 9 existing local-mode tests + 5 remote-mode and receipt evidence tests).

### Live Mac-to-Smackstation verification

- Isolated state directory on Smackstation: `~/.local/state/grundyoke/remote-verify` (registered `virgil.csv-to-json@0.2.0`, `grundy:capability@1.0.0`, input CSV `blake3:decd180d5b6ad807aebaee4465d9c48c4203e9ef2641fbbd77e32a428064e06c`).
- Server: `grundyoke --state ~/.local/state/grundyoke/remote-verify serve --bind 127.0.0.1:4810 --model qwen3.5:9b` (Ollama `qwen3.5:9b` on RTX 4090).
- Tunnel: `ssh -N -o ExitOnForwardFailure=yes -L 127.0.0.1:4810:127.0.0.1:4810 smackman@192.168.0.73`.
- Client: Mac Electron app launched via `./run-grundyoke.py --remote http://127.0.0.1:4810 --token-file ...`.
- Verified checks:
  - Unauthenticated `GET /health` returned `401`; authenticated `GET /health` returned `200`; `GET /artifacts/<unrecorded>` returned `404`; `GET /artifacts/<input>` returned exact CSV bytes.
  - Sandbox verified in renderer (`require` and `process` undefined, narrow `window.grundyoke` bridge, no token exposed).
  - **Run 1 (`completed`):** Submitted real CSV-to-JSON objective from Mac Electron; observed live (`running`) via second SSE client; competing `POST /runs` returned `409 busy` (`active_run_id: 1`); closed Mac Electron cleanly (`exit 0`) while Run 1 was still running; second observer confirmed Run 1 finished on Smackstation; reopened Mac Electron, saw `Run 1 completed` in **Server runs**, opened its answer and Activity receipt (`virgil_csv-to-json` attempt `#1`, `virgil.csv-to-json@0.2.0`, `grundy:capability@1.0.0`, output digest `blake3:06cd4767a23b463c8452cce6b792c08bf89de74493066ba7b2ac2ab19d4c3f9c`, 2 records, 61 B, 17,870 fuel), and fetched the verified JSON bytes via `GET /artifacts/{digest}` (`[{"amount":"10","name":"alice"},{"amount":"20","name":"bob"}]`).
  - **Run 2 (`cancelled`):** Submitted multi-step objective from Mac Electron; observed live via second SSE client; competing `POST /runs` returned `409 busy` (`active_run_id: 2`); clicked explicit **Cancel** in Electron; recorded `cancelled by the operator (SIGTERM)` in CPM and delivered `terminal` event to both Electron and second observer.
  - **Run 3 (`completed`):** Submitted `dataset_catalog` check from Electron immediately after Run 2 settled; admitted cleanly on first try, attempt `#2` (`dataset_catalog`, `completed`).
  - Graceful `SIGTERM` shutdown of `grundyoke serve` on Smackstation exited `0` with all three runs intact.

### Repair pass (2026-12-22): foreground Ctrl+C and blocked settlement

- **Foreground Ctrl+C cancelled the run.** The worker shared the server's process group, so a terminal's SIGINT reached both. The server drained and exited 0 while the worker recorded `cancelled`. The worker now runs in its own process group (`process_group(0)`). Regression: `foreground_interrupt_drains_without_cancelling_the_worker` sends SIGINT to the server's process group mid-run and checks CPM records `completed`.
- **Blocked settlement released the slot.** With another SQLite connection holding a write transaction, `cpm::recover` failed (SQLITE_BUSY, immediately), the slot went idle, and SSE emitted `terminal` with status `running`. Settlement now retries with a delay doubling from 250 ms to 5 s, publishing `recovery_error` (health, `409 busy`, SSE). SSE emits `terminal` only for a terminal status. Regression: `blocked_cancellation_settlement_keeps_admission_busy_until_recorded`.
- **Both regressions failed before the fix and pass after it**, on Smackstation: 8/8 `cargo test --locked -p grundyoke --test serve`, the `serve` unit test, `cargo clippy -p grundyoke --all-targets` clean, and desktop `npm test` 14/14 on the Mac.
- **Live check on Smackstation:** ran the runbook's `tmux` recipe with scratch state on port 4811, submitted a real `qwen3.5:9b` run, and sent `tmux send-keys C-c` mid-run. The worker had its own process group, the server reported `draining`, the run recorded `completed`, and the server exited 0.
- `docs/runbooks/remote.md` now gives explicit build and launch commands and a `tmux` recipe instead of sourcing `headless-smoke.env`.

### Follow-up: bounded downloads and shutdown settlement

- HTTP artifact lookup enforces a 64 MiB cap against the recorded size before opening the file. The route returns `413 artifact_too_large`.
- The drain deadline triggers cancellation. The server stays in draining mode until the supervisor settles the run, including while an external writer holds `writer.lock`.
- The HTTP regression covers an oversized recorded artifact with no backing file. The shutdown regression holds the writer lock past the former exit deadline, releases it, and checks the terminal report and server exit.
- [Workflow overview](../../runbooks/workflow-overview.md) describes the day-to-day client and runtime path.
- The Rust workspace suite (75 tests) and desktop suite (14 tests) passed on the Mac. This follow-up has not been run on Smackstation.

## Unverified / limitations

- Live **Views pane** (`GET /views` and `GET /views/{id}`) in remote Electron against a saved DuckDB/Parquet view was not exercised live (the isolated state directory used the verified CSV capability rather than publishing an FEC DuckDB revision and chart). The endpoints delegate directly to the already-tested `cpm::observe` (`view_catalog` / `result_page`) paths.
- Live **unexpected crash (`SIGKILL`)** and **mid-run planned shutdown drain** were verified in automated integration tests against the real `grundyoke` binary on both macOS and Smackstation (Fedora 45), rather than manually killing the GPU server mid-Ollama-inference.
- Live **reopening Electron while a run is still in progress** (auto-attach to `active_run_id` mid-run) was verified in `ui/desktop/tests/remote.test.cjs` (and `Run 1` was closed mid-run and reopened after completion live).
- Local Electron GUI launch (`./run-grundyoke.py` without `--remote`) was not launched interactively against a local Ollama on the Mac (local mode's unit tests in `ui/desktop/tests/grundyoke.test.cjs` all pass).

## Next

- Human review of [decision 0014](../../decisions/0014-remote-wallace-execution.md).
- Follow-ups left out of scope: `systemd` service setup on Smackstation, GitLab deployment, Wake-on-LAN, and capability registry (decision 0013).
