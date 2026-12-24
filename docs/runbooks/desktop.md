# Live Grundyoke desktop

The desktop is an Electron window for asking Wallace questions over a local Grundyoke state or a remote `grundyoke serve` instance over SSH port forwarding. Decisions [0007](../decisions/0007-electron-desktop.md) and [0014](../decisions/0014-remote-wallace-execution.md) record the design. For the Mac-to-workstation setup, see [Remote Wallace execution](remote.md).

## Running it

Run from the Grundyoke checkout with Python 3, Rust, Node.js 22 or newer with npm, and a running Ollama with `qwen3:32b-8k` or another tool-capable model selected with `--model`.

```bash
./run-grundyoke.py
```

The launcher does the following:

1. Builds Grundyoke.
2. Installs the desktop's locked npm dependencies in `ui/desktop/` on first use, including Electron's binary.
3. Builds the renderer.
4. Opens the window on the same [state directory](../../README.md#existing-local-state) as `run-fec.py`.

Electron keeps its profile and caches in `desktop-profile/` inside the selected state directory.

Overrides:

- `--state PATH` and `--model NAME` change the state directory and model.
- `--remote URL` and `--token-file PATH` connect to a remote `grundyoke serve` loopback listener (over SSH port forwarding) without building Rust locally. See [Remote Wallace execution](remote.md).
- `OPENAI_BASE_URL` and `OPENAI_API_KEY` select another compatible endpoint.
- `--allow-full-import` lets the window authorize explicit full-import requests.
- Options after `--` go to Electron. For example, `-- --user-data-dir=/path/to/profile` selects a different desktop profile.
- On Wayland, the window uses software rendering. Set `GRUNDYOKE_LINUX_GRAPHICS=auto` for native GPU rendering or `x11` for XWayland.

The launcher stays in the terminal until the window closes. The app shows its window as soon as the page loads, including on Wayland sessions where a hidden window may wait indefinitely for its first paint.

## Using it

- **Ask.** Type a question and press **Send** or Enter. If you have run the FEC workflow, try "Which saved FEC links do you have? Give the link ID, both revisions, and the match counts."
- **While it works.** The question stays visible. Below it, **Wallace is working** shows three animated dots and an elapsed timer. The run ID appears as soon as Grundyoke records the run. While CPM records a tool attempt as running, its name and attempt ID appear under the animation. With the system's reduced-motion setting, the status is static.
- **Cancel.** **Cancel** stops the run. Grundyoke records the run and any unfinished attempt as `cancelled`. Anything an attempt had already committed stays committed.
- **Outcome.** A completed run shows Wallace's answer as Markdown, with a receipt line: run ID, status, tool-call count, and elapsed time. A failed, cancelled, or interrupted run shows the error CPM recorded, every failed attempt with its error, and the run ID.
- **Activity.** **Open receipt** shows the run's attempts in the Activity panel, with their arguments and errors and any revisions or links the run created.
- **Threads.** Choose a thread to restore its prompts, answers, failures and view links. New thread clears the selection. The next prompt creates a thread. Unthreaded lists older and operator runs. At narrow widths, use Threads and Runs in the header.
- **Edit thread & model.** Select a thread and open this control above the summary in Runs. Enter a name, an installed model tag, and one label per line. Delete a label line to remove it. Save changes applies the edit to future prompts. Old receipts retain their original models. Selecting a model does not install it. A missing model or unreachable endpoint produces a recorded failure when you ask.
- **Runs.** In the right column, click a status, model or tool to filter the timeline. Click again to clear. Open a run for Activity. Save as view records a human run and freezes one chart. Choose the chart and confirm its title. CPM appends the UTC time.
- **Views.** The center lists saved views by thread with the current group expanded. Open a chart or graph and follow it back to its run. Conversation returns to the prompts.
- **Reopen.** Enter a run ID in the right column for its receipt. Select its thread on the left to restore the full conversation.

Each question is a prompt run of the window's thread ([threads](components/threads.md), decision [0018](../decisions/0018-thread-centric-analytics.md)). The first question starts the thread on the window's model. Later questions join it and run on the thread's profile. The header shows the thread, and each receipt line shows the model that ran the question. A new window starts a new thread.

Open a thread to continue with recent prompts and notes. In **Edit thread & model**, expand **Memory & temperament** for the three character budgets and TOML. The thread notepad supports human notes, corrections and history. **Rerun #N** uses the original prompt and context with the current profile. Choose **Open receipt → What Wallace received** to see which earlier prompts, replies and notes reached the model. Expand **Recorded input and temperament** for the exact snapshot and leaving notices. Older servers without thread context display a warning. Local mode means Electron launches the CLI on this computer. Remote mode talks to a server. A narrow window moves the side panels behind buttons.

## How it works

In local mode the Mac runs the CLI and owns the state. In remote mode Smackstation runs the CLI and owns the state. The Mac renders both. Below 1001 CSS pixels wide the two sidebars become header toggles.

`ThreadSettings.svelte` compares the form with the current profile, title and labels through `threads.js`. Main checks the sender, selection, active run and field types. The local bridge calls `thread change`, the remote bridge posts to the thread events endpoint. CPM owns validation and appends the events together. On failure the form stays open. Remove the editor and changeThread bridge calls to remove the controls without changing the stored history.

| Part | File | Role |
| --- | --- | --- |
| Launcher | `run-grundyoke.py` | Builds Grundyoke and the renderer, then starts Electron with `GRUNDYOKE_DESKTOP_BINARY`, `GRUNDYOKE_DESKTOP_STATE`, `GRUNDYOKE_DESKTOP_MODEL`, and `GRUNDYOKE_DESKTOP_FULL_IMPORT`. |
| Main process | `ui/desktop/electron/main.cjs` | Creates the sandboxed window and serves the bundle at `grundyoke://app/`. Denies navigation, pop-ups, and permissions. Handles the IPC calls. |
| Runs (local) | `ui/desktop/electron/grundyoke.cjs` | Starts `grundyoke wallace` (`--model` for the window's first question, `--thread T` after it), reads `Grundyoke run N` and `Grundyoke thread T` from stderr, and polls `grundyoke inspect N --summary` for the active attempt. Sends SIGTERM on cancel and SIGKILL after 10 seconds. Reads the full `grundyoke inspect N` for the outcome and receipt. |
| Runs (remote) | `ui/desktop/electron/remote.cjs` | Connects to `grundyoke serve` over loopback HTTP/SSE with a `0600` bearer token kept in the main process. Sends the window's thread with later questions. Closing the window detaches subscriptions without cancelling; only explicit **Cancel** sends `POST /runs/{id}/cancel`. |
| Preload | `ui/desktop/electron/preload.cjs` | Bridges run status, question submission, cancellation, run receipts, saved views, and external links. |
| Renderer | `ui/desktop/src/` | `WallacePane.svelte` owns selection, conversation, composer and Activity. `ThreadsSidebar.svelte` lists the directory. `threads.js` follows page cursors, sorts by activity and groups views. `TimelinePane.svelte` filters the selected timeline and `RunAnalytics.svelte` draws CPM counts. `ViewsPane.svelte` opens the unchanged result behind a view. |

Only one question runs at a time. Grundyoke's writer lock allows one writer per state directory. While a question runs, `run-fec.py` or `grundyoke call` against the same state fails at once with "another Grundyoke process is using this state directory", and a question sent while another writer runs fails the same way. Reopening a run is read-only and works during a run.

### Failure modes

- **Grundyoke cannot start a run**, for example because another process holds the writer lock. The window shows Grundyoke's error with no run ID.
- **The model or a tool fails.** The run is `failed`, and the window shows the recorded error and the failed attempts.
- **A cancelled run does not exit within 10 seconds.** It is killed, and the window says the run has no recorded outcome. The next Grundyoke process records it as `interrupted`.
- **The window is closed during a run.** Closing cancels a local run. Remote runs continue.
- **Inspection fails during a run.** Polling retries. The outcome is read again when the run ends.

### Changing or removing it

- Add an IPC operation in `main.cjs`, `preload.cjs`, and the renderer together. Keep each operation fixed and validated. Do not expose a generic command runner.
- The desktop uses the CLI's `thread`, `runs`, `observe`, `wallace` and `inspect` commands, the `Grundyoke run N` and `Grundyoke thread T` stderr lines, and `inspect`'s JSON. A change to any of those must update `grundyoke.cjs` and its tests.
- To remove the desktop, delete `ui/desktop/` and `run-grundyoke.py`. Grundyoke's CLI is unaffected.

### Tests

```bash
cd ui/desktop && npm test
```

For the Mac Rust tests, use the downloaded DuckDB library at link time and runtime. The local Python launcher sets both paths for its own build.

```bash
LIBRARY_PATH="$PWD/target/debug/deps" DYLD_LIBRARY_PATH="$PWD/target/debug/deps" DUCKDB_DOWNLOAD_LIB=1 cargo test --workspace
```

The tests run `grundyoke.cjs` against a fake `grundyoke` executable. They cover progress, answers, cancellation, failures, a process that never starts a run, a run that ignores SIGTERM, reopening, input validation, and the bundle protocol.

Use [SEC EDGAR](components/sec.md) to enable SEC queries in the same window.

## Verification

See [work item 0005](../plans/completed/0005-electron-desktop.md#verification).

## Saved views

Ask Wallace to create a bar chart or a connection graph from a query. For example, ask for a connection graph of the eight most frequent contributor-state to recipient-committee pairs in the published 2026 sample, with record counts. Open the view from the reply's receipt or the **Views** pane. Select a node to see its connections and use **Open run** to inspect the work that created the view.

The desktop reads the view and its saved result through the read-only observer. Views persist across desktop sessions and retain the source coverage. [Saved-view tools](components/queries.md#saved-views)
