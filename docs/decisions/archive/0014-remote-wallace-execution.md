# 0014 — Remote Wallace execution (`grundyoke serve` and remote Electron transport)

- Status: Proposed
- Date: 2026-12-22
- Decided by: pending
- Work item: [0014 — Remote Wallace execution](../../plans/completed/0014-remote-wallace.md)
- Runbook: [Remote Wallace execution](../../runbooks/remote.md)
- Extends: [0007](0007-electron-desktop.md) (Electron desktop lifetime in remote mode), [0008](0008-dataset-queries-and-capability-contracts.md) (read-only observer path), [0009](0009-saved-results-and-query-executors.md) (saved results and observer views)

## Context

Decision [0007](0007-electron-desktop.md) placed the Electron desktop and the `grundyoke` runtime on the same machine, spawning `grundyoke wallace` as a child of the Electron main process. That model ties run lifetime to the desktop window: closing the window cancels the child, and inference plus dataset storage must run locally on the laptop.

The target daily workflow separates the thin desktop client (MacBook) from the GPU workstation hosting Ollama, Wallace, SQLite operational receipts, DuckDB datasets, and content-addressed artifacts (Smackstation, Fedora, RTX 4090). The operator must be able to:

1. Submit an objective from the Mac Electron app and immediately capture a durable CPM run ID.
2. Close the Mac app mid-run while Wallace continues working on the workstation, and reopen the app later to reattach to the live run or inspect the completed answer, tool receipt, and evidence references.
3. Observe the active run concurrently from a second client while any competing submission receives a clear busy response.
4. Explicitly cancel an active run through CPM without risking leaked background work or premature writer-slot reuse, while planned server shutdown drains active work and unexpected server crashes surface as `interrupted`.

Forces:

- **Invariants 01, 09, 12, 15, 16:** Durable CPM records remain the single source of truth; reconnects read persisted state; crashes must be visible as interruptions with earlier committed work preserved.
- **Invariants 10, 13:** Authorized humans can observe and explicitly stop work; client disconnect and operator cancellation are distinct actions.
- **Decisions 0004, 0006, 0008, 0009, 0012:** Keep SQLite, DuckDB, and artifacts on the workstation; preserve crate and capability boundaries; retain one active recorded run alongside multiple read-only observers.
- **Invariant 20 (justified complexity):** Avoid adding TLS infrastructure, a multi-writer scheduler, or a new service process separate from `grundyoke`.

## Decision

### 1. Add `grundyoke serve` on loopback, reached via SSH port forwarding

- `grundyoke serve` is a subcommand of the existing `grundyoke` binary using Axum (`crates/grundyoke/src/serve.rs`).
- It binds **only** to loopback addresses (`127.0.0.1` or `::1`, default `127.0.0.1:4810`; non-loopback bind addresses are refused at startup). Port `4810` avoids browser/WHATWG Fetch restricted ports (such as `4190`).
- Remote clients reach the listener over SSH local port forwarding (`ssh -N -L 127.0.0.1:4810:127.0.0.1:4810 ...`), which provides transport encryption and host/user key authentication without exposing a public HTTP listener.
- **Private bearer authentication:** Every endpoint requires `Authorization: Bearer <token>`, compared in constant time (`subtle::ConstantTimeEq`) against a 256-bit random hex token stored in a `0600` file (default `<state>/serve.token`, created automatically on first launch if absent; existing files with group/world permissions are refused). Tokens are never accepted on the command line or logged. On the Mac, the token lives only in a `0600` file read by Electron's main process and is never exposed to the sandboxed renderer.

### 2. HTTP and SSE API reusing existing CPM formats and 0008's read-only observer

| Endpoint | Behavior and CPM backing |
|---|---|
| `GET /health` | Reports server readiness, draining state, default model, full-import grant, and active run slot (`busy`, `active_run_id`, `active_state`, `recovery_error`). `recovery_error` is non-null while settlement of an exited worker's run is being retried (§3). |
| `POST /runs` | Validates `objective` (and optional `model`), admits one active run, waits until CPM durably records the run (`Grundyoke run N` verified via read-only `cpm::try_inspect`), and returns `201 Created` with `run_id` and initial snapshot. Returns `409 Conflict` (`code: "busy"`, with `active_run_id`, `active_state`, `recovery_error`) when the runtime is occupied, or `503 Service Unavailable` (`code: "draining"`) during planned shutdown. |
| `GET /runs` | Read-only `cpm::run_list` (`status`, `actor`, `before`, `limit`). |
| `GET /runs/{id}` | Read-only `cpm::try_inspect` (same JSON format as `grundyoke inspect`; optional `?summary=true`). Returns `404` when absent. |
| `GET /runs/{id}/events` | SSE stream delivering committed CPM state only. Immediately sends `event: snapshot` from SQLite on connect/reconnect; emits `event: progress` when committed attempts change, `event: cancelling` when operator cancel is in flight, `event: recovery_error` when settlement is blocked and being retried, and `event: terminal` (with the full persisted report) once CPM records a terminal status, then closes. A stream never sends `terminal` for a run whose committed status is still `running`; if the server stops first, the stream closes and the client reconnects. If the run is already terminal on reconnect, immediately emits `snapshot` + `terminal` and closes. |
| `POST /runs/{id}/cancel` | Explicit operator cancellation for the active supervised run (`202 Accepted`). Returns `404` for unknown runs and `409` (`already_ended` or `not_owned`) otherwise. |
| `GET /artifacts/{digest}` | Read-only `cpm::lookup_artifact`: validates `<algorithm>:<hex>`, checks CPM's `artifacts` table, and refuses a recorded length over 64 MiB with `413 artifact_too_large` before opening or allocating for the file. Otherwise it verifies the digest and length and serves `application/octet-stream` with `nosniff` and `attachment`. A missing record returns `404`, and a malformed digest returns `400`. Larger artifacts remain accessible through `grundyoke artifact get` on the host. |
| `GET /views`, `GET /views/{id}` | Read-only `cpm::observe` (`view_catalog` and `result_page` with digest check) so the desktop's Views pane works remotely without a writer lock. |

All observation routes open SQLite read-only in WAL mode and never take `writer.lock` (reusing decision 0008's observer path). Multiple SSE observers for the active run share a single `tokio::sync::watch` channel fed by one 250 ms read-only watcher task, so additional observers add no SQLite polling load.

### 3. Process-supervised execution, writer-lock ownership, cancellation, and recovery

Tracing the in-process execution paths in `cpm` and `cruntime` showed that dropping a Tokio future does **not** terminate blocking tool work running on `tokio::task::spawn_blocking` threads:

- `Coordinator::call` holds `Coordinator::db` (`Mutex<Connection>`) for the entire synchronous tool execution, including `fec_download` (up to 30-minute blocking `reqwest` transfer), `fec_publish_table` (large DuckDB staging and commit), `fec_import`, `fec_documentation`, `fec_search`, `sec_company_concept`, and `table_link`/`table_join`.
- `Coordinator::query_dataset` executes DuckDB on a blocking thread with an independent watchdog thread (up to 120 seconds).
- `VactHost::compiled` runs Wasmtime compilation on a blocking thread, and `complete` commits outputs on a blocking thread.

Rather than duplicating cancellation plumbing across every blocking tool or risking a leaked blocking thread mutating SQLite/DuckDB after the writer slot is freed, **`grundyoke serve` supervises the existing `grundyoke wallace` CLI executable as a child process**:

- **Lock ownership:**
  - `grundyoke serve` holds `<state>/server.lock` for its lifetime so at most one server manages a state directory.
  - At startup, `grundyoke serve` runs `cpm::recover(&state)` (extracted from `Coordinator::open`), briefly acquiring `<state>/writer.lock` to initialize SQLite, remove partial `.tmp*` files, and mark any orphaned `running`/`queued` rows `interrupted`, then releasing `writer.lock`.
  - During an active run, **only the supervised `grundyoke wallace` child holds `<state>/writer.lock`**. Between runs, an operator on the workstation can still run CLI commands such as `grundyoke register` or `grundyoke artifact add`; if an external CLI writer holds `writer.lock` when `POST /runs` arrives, the spawned child fails before recording a run and the server returns `409 Conflict` (`active_state: "external_writer"`).
- **Process group:** On Unix the server spawns each worker as the leader of its own process group (`process_group(0)`). A terminal's `Ctrl+C` reaches the server's foreground process group and starts a drain. The worker belongs to its own group. The worker receives signals only from the server, addressed to its PID: `SIGTERM` for cancellation and `SIGKILL` for escalation. If the server dies, the closed stdin pipe stops the worker.
- **Client disconnect:** Closing an SSE stream or quitting remote Electron only closes the HTTP connection on the server. The supervised child continues running and committing to CPM.
- **Explicit cancellation and settlement:**
  - `POST /runs/{id}/cancel` marks the server slot `cancelling` and sends `SIGTERM` to the child.
  - The child's existing signal handler records the run and unfinished attempts as `cancelled` via `cpm::cancel` and exits (`143`), letting the OS terminate all blocking threads immediately and letting SQLite roll back any uncommitted transaction while preserving all previously committed attempts.
  - If the child does not exit within `--cancel-grace-seconds` (default 10 s), the supervisor escalates to `SIGKILL`.
  - **The server's active writer slot remains occupied until `child.wait()` reaps the process AND CPM records a terminal status for the run.** After a cancel, a forced kill, or a worker that exits with the run still `running`, the server runs `cpm::recover(&state)`. That cleans partial `.tmp*` files, keeps `cancelled` if the worker recorded it, and otherwise marks the run and its unfinished attempts `interrupted`.
  - **Blocked settlement is retried, not skipped.** Recovery can fail: another SQLite connection may hold the write transaction (SQLite reports busy), or an operator CLI may hold `writer.lock`. The server then logs the error and publishes it as `recovery_error` in `GET /health`, in `409 busy` responses, and as an SSE `recovery_error` event. It retries after 250 ms, doubling the delay to at most 5 s, until the run is terminal. Admission stays busy throughout, so no new worker starts beside an unsettled record, and no `terminal` frame is sent for a run that is still `running`.
  - The server releases the slot to `Idle` immediately before sending the final `event: terminal` SSE frame, so a subsequent `POST /runs` submitted upon seeing `terminal` is cleanly admitted.
- **Planned shutdown (drain):** On `SIGTERM` or `SIGINT`, the server reports draining and rejects new submissions with `503`. The worker can finish during `--shutdown-drain-seconds` (default 300 s). If that deadline expires or a second signal arrives, the server requests cancellation as soon as it has a worker to cancel. It keeps HTTP observation and recovery retries available until CPM records a terminal status and the slot is idle. A lock that blocks recovery therefore delays shutdown until the lock clears. A forced stop is handled by startup recovery.
- **Unexpected server crash:** `grundyoke serve` spawns the child with a private stdin pipe held open until `child.wait()` returns and passes an internal `--abort-on-stdin-eof` flag. If `grundyoke serve` dies abruptly (`SIGKILL`, panic, OOM) or the host reboots, the kernel closes the pipe; a dedicated watchdog thread in the child detects EOF and exits (`137`) immediately **without** calling `cpm::cancel`. On restart, `grundyoke serve`'s startup `cpm::recover` marks the orphaned run and unfinished attempts `interrupted` through the existing recovery semantics.

### 4. Electron remote mode (lifetime change from 0007)

- Local mode (`ui/desktop/electron/grundyoke.cjs`) remains intact and is still the default of `./run-grundyoke.py`.
- Remote mode (`ui/desktop/electron/remote.cjs`) is selected when `GRUNDYOKE_DESKTOP_REMOTE_URL` is set (via `./run-grundyoke.py --remote URL --token-file PATH`, which skips compiling Rust locally).
- **Lifetime change from 0007:** In local mode, `before-quit` cancels the local child before exiting. In remote mode, run lifetime belongs to `grundyoke serve`; closing the window or quitting Electron calls `shutdown()` which destroys client SSE/HTTP handles **without** sending `POST /runs/{id}/cancel`.
- **Sandboxed bridge:** All remote HTTP/SSE calls and bearer tokens remain inside the Electron main process. The preload bridge adds only one read-only IPC call (`listRuns(before)`), validated by `fromWindow`.
- **Reconnect and receipt inspection:** Opening the app calls `GET /health` (auto-attaching SSE if a server run is currently active) and `GET /runs` to populate the **Server runs** list. Opening any run loads its persisted answer and tool receipts (including component release/ABI, input/output artifact digests, fuel, and dataset/query evidence) in the Activity panel.

## Alternatives considered

- **Execute Wallace in-process inside `grundyoke serve`:** Avoids per-run Wasmtime recompilation (~100–500 ms), but dropping a Tokio future leaves blocking `fec_download`, `fec_publish_table`, and DuckDB `dataset_query` threads running with `Coordinator::db` or DuckDB locks held, and would hold `writer.lock` continuously (blocking local CLI registration commands). Revisit only if per-run component startup latency becomes a measured bottleneck.
- **Expose `grundyoke serve` on LAN (`0.0.0.0`) with self-signed TLS:** Adds certificate distribution and network attack surface without solving a problem that existing key-only SSH port forwarding does not already solve.
- **Push raw stderr/LLM tokens over SSE instead of committed CPM snapshots:** Would introduce an unrecorded progress channel (rejected in 0007) and diverge on reconnect. Streaming committed SQLite snapshots keeps live progress and reopened receipts identical.
- **Exit once the drain deadline expires:** A blocked recovery could leave a run marked `running` after a clean shutdown. The deadline now triggers cancellation while settlement stays visible and continues retrying.
- **Allow multiple concurrent recorded runs:** Remains deferred per decision 0008 because startup recovery marks every `running` run interrupted and assumes one writer at a time.

## Consequences

- **Easier:** Working from a laptop Electron app while GPU inference, DuckDB datasets, and artifacts remain on a workstation; closing/reopening the app mid-run; observing live runs from multiple clients; keeping operator CLI commands usable when the server is idle.
- **Harder / trade-offs:** Each run spawns a fresh `grundyoke wallace` process, so Wasmtime's in-memory compiled component cache is not shared across runs (negligible next to LLM inference latency today). Active SSE progress has up to ~250 ms polling granularity against committed SQLite WAL rows.
- **Security boundary:** Anyone who can read the `0600` bearer token and reach the forwarded loopback port has full authority granted to that `grundyoke serve` instance (including `--allow-full-import` if enabled at server launch). Clients cannot enable `--allow-full-import` per request.
- **Follow-up (explicitly out of scope here):**
  - `systemd` user/system unit installation for Smackstation.
  - GitLab deployment / release automation.
  - Wake-on-LAN for Smackstation.
  - Capability registry (decision [0013](0013-capability-registry.md)).
  - Concurrent recorded runs (per-run liveness).
