# Live Grundyoke desktop

The desktop is an Electron window for asking Wallace questions over a local Grundyoke state or a remote `grundyoke serve` instance over SSH port forwarding. Decisions [0007](../decisions/0007-electron-desktop.md) and [0014](../decisions/0014-remote-wallace-execution.md) record the design. For the Mac-to-workstation setup, see [Remote Wallace execution](remote.md).

## Running it

Run from the Grundyoke checkout with Python 3, Rust, Node.js 22 or newer with npm, and a running Ollama with `qwen3.5:9b`.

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
- **Analytics.** Open **Analytics** beside **Views** to see distinct runs started or opened in this window. Click a run outcome or tool to filter the timeline below, then open a receipt or saved view from its run. Tool usage counts failed and denied attempts separately. Recorded tool time sums attempts with both start and finish timestamps. The timeline also shows the elapsed time for finished runs. While Wallace works, the view observes its committed receipt through the same read-only path as Activity. The model label describes new submissions. This grouping lasts as long as the window, and the original run records remain available to reopen.
- **Reopen.** Under **Open a run**, enter any run ID from this state, including runs from the CLI or `run-fec.py`. The recorded question, answer or error, and activity load from CPM.

Each question is a prompt run of the window's thread ([threads](components/threads.md), decision [0018](../decisions/0018-thread-centric-analytics.md)). The first question starts the thread on the window's model. Later questions join it and run on the thread's profile. The header shows the thread, and each receipt line shows the model that ran the question. A new window starts a new thread.

Each run is still its own model context: a thread does not yet carry earlier answers into the next run. Include an earlier dataset, link, or run ID when it matters to a follow-up. The thread and its runs are saved; the window's conversation is not yet restored from them.

## How it works

| Part | File | Role |
| --- | --- | --- |
| Launcher | `run-grundyoke.py` | Builds Grundyoke and the renderer, then starts Electron with `GRUNDYOKE_DESKTOP_BINARY`, `GRUNDYOKE_DESKTOP_STATE`, `GRUNDYOKE_DESKTOP_MODEL`, and `GRUNDYOKE_DESKTOP_FULL_IMPORT`. |
| Main process | `ui/desktop/electron/main.cjs` | Creates the sandboxed window and serves the bundle at `grundyoke://app/`. Denies navigation, pop-ups, and permissions. Handles the IPC calls. |
| Runs (local) | `ui/desktop/electron/grundyoke.cjs` | Starts `grundyoke wallace` (`--model` for the window's first question, `--thread T` after it), reads `Grundyoke run N` and `Grundyoke thread T` from stderr, and polls `grundyoke inspect N --summary` for the active attempt. Sends SIGTERM on cancel and SIGKILL after 10 seconds. Reads the full `grundyoke inspect N` for the outcome and receipt. |
| Runs (remote) | `ui/desktop/electron/remote.cjs` | Connects to `grundyoke serve` over loopback HTTP/SSE with a `0600` bearer token kept in the main process. Sends the window's thread with later questions. Closing the window detaches subscriptions without cancelling; only explicit **Cancel** sends `POST /runs/{id}/cancel`. |
| Preload | `ui/desktop/electron/preload.cjs` | Bridges run status, question submission, cancellation, run receipts, saved views, and external links. |
| Renderer | `ui/desktop/src/` | `WallacePane.svelte` holds the conversation, working indicator, composer, and Activity panel. `TimelinePane.svelte` orders and filters the current window's receipts. `RunAnalytics.svelte` counts the recorded outcomes and tool attempts, and sums available tool durations. `WallaceMarkdown.svelte` and `markdown.js` render replies. They are adapted from Vux's `WallacePaneView`, `WallaceMarkdown`, and `wallace-markdown.ts`. `app.css` holds Vux's palette. |

Only one question runs at a time. Grundyoke's writer lock allows one writer per state directory. While a question runs, `run-fec.py` or `grundyoke call` against the same state fails at once with "another Grundyoke process is using this state directory", and a question sent while another writer runs fails the same way. Reopening a run is read-only and works during a run.

### Failure modes

- **Grundyoke cannot start a run**, for example because another process holds the writer lock. The window shows Grundyoke's error with no run ID.
- **The model or a tool fails.** The run is `failed`, and the window shows the recorded error and the failed attempts.
- **A cancelled run does not exit within 10 seconds.** It is killed, and the window says the run has no recorded outcome. The next Grundyoke process records it as `interrupted`.
- **The window is closed during a run.** Closing cancels the run first, then quits.
- **Inspection fails during a run.** Polling retries. The outcome is read again when the run ends.

### Changing or removing it

- Add an IPC operation in `main.cjs`, `preload.cjs`, and the renderer together. Keep each operation fixed and validated. Do not expose a generic command runner.
- The desktop depends only on the CLI's `wallace` and `inspect` commands, the `Grundyoke run N` and `Grundyoke thread T` stderr lines, and `inspect`'s JSON. A change to any of those must update `grundyoke.cjs` and its tests.
- To remove the desktop, delete `ui/desktop/` and `run-grundyoke.py`. Grundyoke's CLI is unaffected.

### Tests

```bash
cd ui/desktop && npm test
```

The tests run `grundyoke.cjs` against a fake `grundyoke` executable. They cover progress, answers, cancellation, failures, a process that never starts a run, a run that ignores SIGTERM, reopening, input validation, and the bundle protocol.

Use [SEC EDGAR](components/sec.md) to enable SEC queries in the same window.

## Verification

See [work item 0005](../plans/completed/0005-electron-desktop.md#verification).

## Saved views

Ask Wallace to create a bar chart or a connection graph from a query. For example, ask for a connection graph of the eight most frequent contributor-state to recipient-committee pairs in the published 2026 sample, with record counts. Open the view from the reply's receipt or the **Views** pane. Select a node to see its connections and use **Open run** to inspect the work that created the view.

The desktop reads the view and its saved result through the read-only observer. Views persist across desktop sessions and retain the source coverage. [Saved-view tools](components/queries.md#saved-views)
