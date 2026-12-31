# 0005 — Electron live desktop

- Status **completed** 2026-12-12. Owner: development agent (Claude Code), on instruction from the human lead.
- Replaces the Godot live controller described in the earlier [desktop runbook](../../runbooks/desktop.md). Related: [0004](0004-fec-committee-history.md) provides the saved FEC links the desktop is verified against.

## Objective

`./run-codiak.py` opens an Electron desktop on the existing `.codiak` state. A person asks Wallace a question, sees that Wallace is working and which tool is active, can cancel, and can reopen the recorded result by run ID. CPM remains the authoritative run history.

## Scope

In scope:

- An Electron app in `ui/desktop/`. It reuses the Vux Wallace pane layout and composer, its Markdown rendering, its sandboxed window and preload patterns, and its dark palette.
- The main process owns the `codiak wallace` child process. The renderer is sandboxed and reaches Codiak only through three operations (ask, cancel, open a run) and a link opener.
- A working indicator with three animated dots, an elapsed timer, the run ID once Codiak reports it, and the active tool attempt read from CPM. Reduced-motion settings get a static status.
- Recording cancellation in CPM. `codiak wallace` and `codiak call` record SIGTERM or SIGINT as run status `cancelled`. The run's unfinished attempts are recorded as `cancelled` too, instead of staying `running` until the next writer marks them `interrupted`.
- Removing the Godot controller (`ui/desktop/live.gd`, `live.tscn`) and the `--codui` launcher path. Updating the desktop runbook and architecture references.

Out of scope:

- Continuing a model conversation across questions. Each question is its own run.
- A run list command, packaging, or installers.
- The full-cycle donor ranking. That is tracked in [backlog 0006](../backlog/0006-full-cycle-donor-ranking.md).

## Affected crates, contracts, and documents

- `crates/codiak`: signal handling for model and tool runs.
- `crates/cpm`: `cpm::cancel` records a cancelled run through its own connection.
- New: `ui/desktop/`, and decision [0007](../../decisions/0039-desktop-and-remote-execution.md) (Proposed).
- Updated: `run-codiak.py`, `docs/runbooks/desktop.md`, `README.md`, `ARCHITECTURE.md`.

## Verification

All of the following were run on 2026-12-12 with `qwen3.5:9b` on the local Ollama service (32k context).

**Through the launcher on `.codiak`.** `./run-codiak.py` was started with `-- --remote-debugging-port=N`. The window was operated through the Chrome DevTools Protocol, reading its DOM and computed styles. Screenshots were captured only in the first smoke test, on a scratch state. Later captures hung because the window was not on screen and Chromium produced no frames.

- **Prerequisite.** `.codiak` had no saved link. `./run-fec.py` created link 1 (25 of 25 matched; runs 3–9) and verified it after the 1982 append. The FEC host reset one download and the launcher retried it.
- **First question (run 10).** "Which saved FEC links do you have? …" showed **Wallace is working**, three dots animating `pulse` (1.2 s, infinite), a timer, and then **Run 10**. The run took 6 s. The answer named link 1, revisions 3 and 2, and 25 matched, 0 unmatched, 0 empty. The receipt showed one `dataset_catalog` attempt.
- **Second question (run 11), cancelled.** The indicator went from "Starting Codiak." to "Run 11 · Thinking. No tool attempt is active." and then to "Tool `fec_documentation` · attempt 37 · running" at 0:06. The timer advanced to 0:08. **Cancel** produced "Run 11 cancelled · cancelled by the operator (SIGTERM)". `codiak inspect 11` shows the run and attempt 37 as `cancelled`.
- **Reduced motion (run 12).** With `prefers-reduced-motion: reduce` emulated before sending, the window showed a static mark and "Wallace is working…" with no animated dots. The timer still counted. The run completed normally.
- **Reopen.** After reloading the window, which empties the in-window conversation, opening run 10 restored its question, answer, and `dataset_catalog` activity from CPM. Opening run 2 (the 2026 donor question) showed `interrupted` with all 12 attempts, both failed `fec_import` errors (`target/fec-indiv.component.wasm` missing), and revision 1, a 50,000-row prefix.

**Codiak CLI.**

- `codiak wallace` against a model endpoint that never answered exited 143 on SIGTERM and recorded run 1 as `cancelled`.
- `codiak call fec_download` for the 2.7 GB 2024 archive, cancelled mid-download, recorded the run and the running attempt as `cancelled`. The next writer removed the 171 MB partial file.
- These checks ran in scratch states.

**Tests.** `cargo test --workspace` passes, including `cancel_records_the_run_and_its_unfinished_attempts`, and `cargo clippy -D warnings` and `cargo fmt --check` are clean. `npm test` in `ui/desktop` passes 9 tests against a fake `codiak`.

**Fixed during verification.**

- The navigation and IPC origin checks copied from Vux compared `URL.origin`. That is `"null"` for every non-special scheme, `file:` included, so the comparison is now on protocol and host. Vux's `main.cjs` has the same pattern.
- Reduced motion is now read when each run starts. Chromium does not dispatch media-query change events to a window that is not rendering.
- An interrupted run with no recorded result now says why.

**Not verified.**

- A real operating-system reduced-motion toggle. The setting was emulated through DevTools.
- Closing the window during a run. It is covered by the `shutdown` path but was not exercised in the live window.
- Packaging and platforms other than Linux on Wayland with software rendering.
