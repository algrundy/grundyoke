# 0014 — Remote Wallace execution (Mac Electron client, Smackstation runtime)

- **Owner:** development agent (Gemini), for the human lead
- **Status:** in progress on branch `remote-wallace` (branched from `capability-contract` at `0c5647d`).
- **Decision record:** [decision 0014](../../docs/decisions/0014-remote-wallace-execution.md) (proposed, to be written with implementation).

## Objective

Enable running the Electron desktop on a MacBook while Smackstation (`192.168.0.73`, Fedora, RTX 4090) hosts Wallace, Ollama, and the Grundyoke runtime (`grundyoke serve`). Submitting an objective returns a durable CPM run ID; closing the Mac app mid-run detaches subscriptions without cancelling the server-owned run; reopening the app lists server runs, reconnects to an active run or reopens a completed answer and receipt; a second client can observe the active run while a second submission receives a clear busy response; and explicit cancellation settles before admitting the next run.

## Scope

- **In scope:**
  - `cpm::recover` / shared state-directory recovery helper (reusing existing `Coordinator::open` initialization, partial-file cleanup, and `interrupted` recovery without spinning up a Wasmtime engine).
  - `grundyoke serve` subcommand using Axum, bound exclusively to loopback (`127.0.0.1` / `::1`) and reached remotely over SSH port forwarding.
  - Private bearer-token authentication (`0600` token file on server and Electron main process; never passed in CLI argv or exposed to the Electron renderer).
  - HTTP/SSE lifecycle endpoints:
    - `GET /health`
    - `POST /runs`
    - `GET /runs`
    - `GET /runs/{id}`
    - `GET /runs/{id}/events` (SSE delivering committed CPM snapshots on connect/reconnect and progress until terminal)
    - `POST /runs/{id}/cancel`
    - `GET /artifacts/{digest}` (strictly verified recorded artifacts via `cpm::read_artifact`)
    - `GET /views` and `GET /views/{id}` (read-only saved-view observer endpoints so the desktop Views pane works in remote mode)
  - Process-supervised execution of the existing `grundyoke wallace` CLI path:
    - Server holds `<state>/server.lock` (one server per state directory); the supervised child alone holds `<state>/writer.lock` during a run.
    - Explicit cancellation sends `SIGTERM` to the child (preserving existing `cpm::cancel` semantics), escalates to `SIGKILL` after grace period, keeps the active writer slot occupied until the child is reaped and `cpm::recover` settles state/partial files.
    - Planned shutdown (`SIGTERM`/`SIGINT` to `grundyoke serve`) stops accepting new runs (`503`) and drains the active run before exiting.
    - Unexpected server crash closes the child's private stdin watchdog pipe so the child exits immediately without recording `cancelled`, allowing the next startup's `cpm::recover` to mark the run `interrupted` through existing recovery semantics.
  - Electron remote transport in `ui/desktop/electron/remote.cjs` behind the existing narrow preload bridge (plus `listRuns`), keeping local mode fully functional, releasing subscriptions without cancelling on window close in remote mode, listing server runs on reopen, and surfacing component/tool receipt evidence references in the Activity panel.
  - `run-grundyoke.py --remote URL --token-file PATH` support without requiring a local Rust build in remote mode.
  - Rust and desktop automated tests plus live Mac-to-Smackstation verification in an isolated state directory.
  - Proposed ADR `0014`, runbook `docs/remote.md`, and documentation updates.
- **Out of scope:**
  - `systemd` service installation.
  - GitLab deployment / pushing to GitLab.
  - Wake-on-LAN.
  - Capability registry (decision `0013`).
  - Concurrent recorded runs (remains one active recorded run + multiple read-only observers per decision `0008`).
  - Public/non-loopback HTTP exposure or TLS termination (SSH port forwarding provides transport encryption and host authentication).

## Affected crates, contracts, and documents

- `Cargo.toml`, `Cargo.lock` (add `axum`, `tokio` `net`+`process` features, `rand` / `subtle` / `futures-util` already in lockfile).
- `crates/cpm/src/local.rs`, `crates/cpm/src/lib.rs` (extract shared `recover` helper used by `Coordinator::open` and `grundyoke serve`; preserve writer-lock and recovery semantics).
- `crates/grundyoke/Cargo.toml`, `crates/grundyoke/src/main.rs`, `crates/grundyoke/src/serve.rs` (new module for `grundyoke serve`, plus internal `--abort-on-stdin-eof` watchdog on `wallace`).
- `crates/grundyoke/tests/` (end-to-end HTTP/SSE/cancel/busy/recovery/artifact integration tests).
- `ui/desktop/electron/remote.cjs` (new), `ui/desktop/electron/grundyoke.cjs`, `ui/desktop/electron/main.cjs`, `ui/desktop/electron/preload.cjs`, `ui/desktop/src/WallacePane.svelte`, `ui/desktop/tests/`.
- `run-grundyoke.py`.
- `docs/decisions/0014-remote-wallace-execution.md`, `docs/decisions/README.md`, `docs/remote.md`, `docs/desktop.md`, `ARCHITECTURE.md`.

## Progress

- Checked both Mac and Smackstation checkouts: both clean on `capability-contract` at `0c5647d`.
- Created branch `remote-wallace` on Mac.
- Next: implement `cpm::recover` and `grundyoke serve`.
