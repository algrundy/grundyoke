# Live Grundyoke desktop

The desktop is an Electron window for asking Wallace questions over a local Grundyoke state or a remote `grundyoke serve` instance over SSH port forwarding. Decisions [0007](../decisions/0039-desktop-and-remote-execution.md) and [0014](../decisions/0039-desktop-and-remote-execution.md) record the design. For the Mac-to-workstation setup, see [Remote Wallace execution](remote.md).

## Running it

Run from the Grundyoke checkout. First-time setup is in [Installing Grundyoke](install.md).

```bash
./run-grundyoke.py                  # Wallace on Smackstation (the usual way)
./run-grundyoke.py --model TAG      # same, with another model for new threads
./run-grundyoke.py --local          # Grundyoke runtime and Ollama on this machine
./run-grundyoke.py --remote URL --token-file FILE   # a serve you tunnelled yourself
```

**Smackstation (default).** It needs Python 3, Node.js 22 or newer with npm, and the SSH key from [install](install.md#mac-desktop-client). The launcher:

1. Sends Wake-on-LAN if Smackstation doesn't answer, unless `--no-wake` is given.
2. Starts `grundyoke serve` there if nothing answers on port 4810: the systemd user unit if it's installed, otherwise a `grundyoke-remote` tmux session.
3. Fetches the bearer token and opens an SSH tunnel on an ephemeral local port. The tunnel closes about 30 s after the box sleeps and is reopened when the box is back.
4. Installs the desktop's locked npm dependencies on first use, builds the renderer, and opens the window. The window requests `qwen3:32b-16k`, or `--model`, for new threads. `--pull --model TAG` pulls the tag on Smackstation first.

While the window is open, a request that finds Smackstation asleep wakes it ([0025](../plans/backlog/0023-smackstation-power-policy.md)). Code lives in `run-grundyoke.py` and `scripts/smackstation.py`. See [remote](remote.md).

**Local (`--local`).** It also needs Rust and a running Ollama with `qwen3:32b-16k`, or another tool-capable model selected with `--model`. The launcher builds Grundyoke and the renderer, then opens the window on the [state directory](../../README.md#existing-local-state).

Electron keeps its profile and caches in `desktop-profile/` inside the selected state directory.

Overrides:

- `--state PATH` changes the state directory (`--local`) or the Electron profile root (otherwise).
- `OPENAI_BASE_URL` and `OPENAI_API_KEY` select another compatible endpoint (`--local`).
- `--allow-full-import` lets the window authorize explicit full-import requests (`--local`; a server grants it with its own flag).
- Options after `--` go to Electron. For example, `-- --user-data-dir=/path/to/profile` selects a different desktop profile.
- On Wayland, the window uses software rendering. Set `GRUNDYOKE_LINUX_GRAPHICS=auto` for native GPU rendering or `x11` for XWayland.

The launcher stays in the terminal until the window closes. The app shows its window as soon as the page loads, including on Wayland sessions where a hidden window may wait indefinitely for its first paint.

## Using it

- **Ask.** Type a question and press **Send** or Enter. If you have run the FEC workflow, try "Which saved FEC links do you have? Give the link ID, both revisions, and the match counts."
- **While it works.** The question stays visible. Below it, **Wallace is working** shows three animated dots and an elapsed timer. The run ID appears as soon as Grundyoke records the run. While CPM records a tool attempt as running, its name and attempt ID appear under the animation. With the system's reduced-motion setting, the status is static.
- **Cancel.** **Cancel** stops the run. Grundyoke records the run and any unfinished attempt as `cancelled`. Anything an attempt had already committed stays committed.
- **Outcome.** A completed run shows Wallace's answer as Markdown, with a receipt line: run ID, status, tool-call count, and elapsed time. A failed, cancelled, or interrupted run shows the error CPM recorded, every failed attempt with its error, and the run ID.
- **Coverage.** Under a completed answer, **Coverage** lists what that run's tools read, taken from their recorded outputs and not from Wallace's words: sample or whole dataset, rows of a saved result, documents and pages searched or read. Partial statements come first. "This run read no rows or document text" means the answer rests on thread context or the model itself.
- **Import requests.** When Wallace asks to publish a whole dataset without permission, a card above the composer shows it with its size. **Approve** or **Refuse**, then ask Wallace to try again.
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
| Launcher | `run-grundyoke.py`, `scripts/smackstation.py` | By default, `smackstation.session()` wakes the box, prepares `serve`, and keeps the tunnel, then Electron starts with `GRUNDYOKE_DESKTOP_REMOTE_URL`, `…_REMOTE_TOKEN_FILE`, `…_MODEL`, `…_WAKE_HOST` and `…_WAKE_MACS`. With `--local`, it builds Grundyoke and the renderer and passes `GRUNDYOKE_DESKTOP_BINARY`, `…_STATE`, `…_MODEL` and `…_FULL_IMPORT`. |
| Main process | `ui/desktop/electron/main.cjs` | Creates the sandboxed window and serves the bundle at `grundyoke://app/`. Denies navigation, pop-ups, and permissions. Handles the IPC calls. |
| Runs (local) | `ui/desktop/electron/grundyoke.cjs` | Starts `grundyoke wallace` (`--model` for the window's first question, `--thread T` after it), reads `Grundyoke run N` and `Grundyoke thread T` from stderr, and polls `grundyoke inspect N --summary` for the active attempt. Sends SIGTERM on cancel and SIGKILL after 10 seconds. Reads the full `grundyoke inspect N` for the outcome and receipt. |
| Runs (remote) | `ui/desktop/electron/remote.cjs` | Connects to `grundyoke serve` over loopback HTTP/SSE with a `0600` bearer token kept in the main process. Sends the window's thread with later questions. Closing the window detaches subscriptions without cancelling; only explicit **Cancel** sends `POST /runs/{id}/cancel`. |
| Preload | `ui/desktop/electron/preload.cjs` | Bridges run status, question submission, cancellation, run receipts, saved views, and external links. |
| Renderer | `ui/desktop/src/` | `WallacePane.svelte` owns selection, conversation, composer and Activity. `ThreadsSidebar.svelte` lists the directory. `threads.js` follows page cursors, sorts by activity and groups views. `TimelinePane.svelte` filters the selected timeline and `RunAnalytics.svelte` draws CPM counts. `ViewsPane.svelte` opens the unchanged result behind a view. |

Only one question runs at a time. Grundyoke's writer lock allows one writer per state directory. While a question runs, `grundyoke call` against the same state fails at once with "another Grundyoke process is using this state directory", and a question sent while another writer runs fails the same way. Reopening a run is read-only and works during a run.

### Failure modes

- **Grundyoke cannot start a run**, for example because another process holds the writer lock. The window shows Grundyoke's error with no run ID.
- **The model or a tool fails.** The run is `failed`, and the window shows the recorded error and the failed attempts.
- **A cancelled run does not exit within 10 seconds.** It is killed, and the window says the run has no recorded outcome. The next Grundyoke process records it as `interrupted`.
- **The window is closed during a run.** Closing cancels a local run. Remote runs continue.
- **The connection drops after something was sent to a remote host.** The host may already have the question or note, so it is not sent again. The window says so and reloads the recorded runs. Check them before sending it again ([0029](../decisions/archive/0029-stabilize-existing-workflows.md) §2). Reads, and requests that never connected, still wake the host and are retried.
- **Inspection fails during a run.** Polling retries. The outcome is read again when the run ends.

### Changing or removing it

- Add an IPC operation in `main.cjs`, `preload.cjs`, and the renderer together. Keep each operation fixed and validated. Do not expose a generic command runner.
- The desktop uses the CLI's `thread`, `runs`, `observe`, `wallace` and `inspect` commands, the `Grundyoke run N` and `Grundyoke thread T` stderr lines, and `inspect`'s JSON. A change to any of those must update `grundyoke.cjs` and its tests.
- To remove the desktop, delete `ui/desktop/`, `run-grundyoke.py` and `scripts/smackstation.py`. Grundyoke's CLI is unaffected.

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

Ask for a **table** view to get up to 1,000 rows you can search, filter by column (text, or a comparison such as `> 100`) and sort. Choose a source and target column under it to graph the filtered rows; that graph is not saved.

The desktop reads the view and its saved result through the read-only observer. Views persist across desktop sessions and retain the source coverage. [Saved-view tools](components/queries.md#saved-views)

## Diagnostics

**Diagnostics** in the header shows runs and tool calls ([plan 0032](../plans/active/0032-run-diagnostics.md)).

- **Scope:** this thread, all threads, or one other thread; narrow by model and date, then search objectives, tools, arguments, results and errors. Counts are over what is in scope, beside the total recorded.
- **Calls:** select a tool for its counts, then a count to list the calls behind it. Select a call for its whole arguments, output, policy and where its hashes came from.
- **Tokens in / out by turn** sits under each run: what the model server reported for every reply. See [the view guide](../views/diagnostics.md).
- **Lines** join a call that returned a hash or digest to a later call in the same run that used it. **Unsourced** means the value was in no earlier result of the thread, prompt, thread context or artifact registry. Review it; it is not proof of fabrication.
- **Copy for review** / **Save review:** the ticked calls, a chosen run, or the calls listed, as one Markdown file with whole arguments, results, policy and the run's source documentation.
- **Export** writes the listed calls as JSON Lines.

Reviews and exports can contain source data and prompts.

In remote mode the server must be built from the same revision. From the CLI:

```
grundyoke --state DIR diagnostics thread 1
grundyoke --state DIR diagnostics report --search sha256
grundyoke --state DIR diagnostics attempt 145
grundyoke --state DIR diagnostics export --thread 1 --class invalid_arguments > calls.jsonl
grundyoke --state DIR diagnostics review --run 24 > review.md
```
