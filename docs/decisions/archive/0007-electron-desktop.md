# 0007 — Electron live desktop and recorded cancellation

- Status: Proposed. The move from Godot to Electron was directed by the human lead on 2026-12-12. The process boundary, IPC surface, and cancellation record below are the agent's proposal.
- Date: 2026-12-12
- Work item: [0005 — Electron live desktop](../../plans/completed/0005-electron-desktop.md)
- Runbook: [Live Grundyoke desktop](../../runbooks/desktop.md)

## Context

The live desktop was a Godot controller layered over the separate Codui scene. It started `grundyoke wallace` per question and read `grundyoke inspect` afterwards. It showed little while a run was in progress. Closing the window killed the child process, which left the run `running` in CPM until the next writer marked it `interrupted`. The human lead asked to move the desktop to Electron, reusing Vux's Wallace pane, Markdown rendering, window and preload patterns, and palette. The new desktop shows that Wallace is working, which tool is active, allows cancellation, and reopens recorded results.

## Decision

1. **The desktop lives in `ui/desktop/`** as an Electron app with a Svelte renderer built by Vite. `./run-grundyoke.py` builds Grundyoke and the renderer, then opens it on the chosen state directory (default `.grundyoke`).
2. **Grundyoke's CLI stays the only interface.** The main process runs `grundyoke wallace` per question and owns the child. It reads the run ID from Grundyoke's `Grundyoke run N` stderr line. It polls the read-only `grundyoke inspect N --summary` once a second for the attempt CPM records as `running` or `queued`. When the child exits, it reads the full `grundyoke inspect N`, and the answer and receipt shown come from that record. The desktop never opens CPM's database.
3. **The renderer is sandboxed.** It has context isolation, no Node integration, and a content security policy. It is served from a `grundyoke://app/` protocol that resolves only files inside the built bundle. Navigation, new windows, and permission requests are denied. The preload exposes `status`, `ask`, `cancel`, `openRun`, `openLink` (http and https only), and a progress subscription. The main process checks every call's sender and validates questions and run IDs.
4. **Cancellation is recorded by Grundyoke.** `grundyoke wallace` and `grundyoke call` listen for SIGTERM and SIGINT before the run begins. On a stop request, Grundyoke records the run and its unfinished attempts as `cancelled` with the reason, through its own SQLite connection, and exits with 143 or 130. Work an attempt has not committed is rolled back by SQLite. An attempt that commits before the exit keeps its own status. The desktop sends SIGTERM and escalates to SIGKILL after 10 seconds. A killed run stays `running` until the next writer marks it `interrupted`, and the desktop says so.
5. **Partial files are removed by the next writer.** `Coordinator::open` deletes `.tmp*` files in `archives/` and `artifacts/.incoming/` after taking the writer lock. A cancelled download leaves no partial archive behind.

## Alternatives considered

- **Keep Godot.** This was not chosen: the human lead directed the move.
- **Embed CPM or speak MCP from Electron.** This would give the desktop a second writer or a parallel client of CPM's state. The CLI already provides run creation, the run ID, and a read-only inspection that works while the writer is busy.
- **Stream progress events from Grundyoke's stderr.** This is cheaper than polling, but it adds a second, unrecorded progress channel. Polling `inspect` shows exactly what CPM has committed. Revisit it if the one-second spawn becomes a cost.
- **Mark cancellation from Electron.** The renderer and main process have no write path to CPM, and they should not. Grundyoke owns the record.

## Consequences

- Each question remains its own run and model context. Follow-ups must name earlier IDs.
- A stop during a publication behaves like a crash between the DuckDB and SQLite commits. See [0006](0006-duckdb-dataset-storage.md).
- The desktop needs Node.js and npm. npm 12 does not run dependency install scripts, so the launcher runs Electron's installer when the binary is missing.
- Vux and Grundyoke now hold separate copies of the pane, Markdown renderer, and palette. A shared package would be needed if both keep evolving.
