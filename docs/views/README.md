# Desktop views

What each screen in the desktop shows, where its data comes from, and which file draws it. Start here to change the UI. Running and using the window is in the [desktop runbook](../runbooks/desktop.md).

The rule behind all of them: **the desktop reads CPM's records and draws them.** It does not write state itself or invent progress ([0007](../decisions/0039-desktop-and-remote-execution.md), [0014](../decisions/0039-desktop-and-remote-execution.md)).

| Screen | What it answers | Component (`ui/desktop/src/`) | Guide |
|---|---|---|---|
| Conversation | What did I ask, and what did Wallace answer? | `WallacePane.svelte`, `WallaceMarkdown.svelte` | [Conversation and threads](conversation.md) |
| Threads, runs, notes | Which investigation is this, and what did the model receive? | `ThreadsSidebar`, `ThreadSettings`, `Notepad`, `TimelinePane`, `RunAnalytics`, `PromptContext` | [Conversation and threads](conversation.md) |
| Views | What did Wallace save for me to look at? | `ViewsPane.svelte`, `ConnectionGraph.svelte` | [Saved views](saved-views.md) |
| Diagnostics | What did each tool call do, and why did it fail? | `DiagnosticsView.svelte`, `LineageLines.svelte` | [Diagnostics](diagnostics.md) |

## How data reaches a screen

`Svelte component → window.grundyoke (electron/preload.cjs) → electron/main.cjs → grundyoke.cjs (local CLI) or remote.cjs (serve) → CPM`

Adding an operation means changing `preload.cjs`, `main.cjs`, both transports and `serve.rs`. Keep each operation fixed and validated. In remote mode the server and desktop must be built from the same revision.

## Changing a screen

1. A change to what is drawn from data already sent needs no decision record.
2. A new view kind, tool argument or recorded field is a contract change and starts as an ADR ([CONTRIBUTING](../../CONTRIBUTING.md)).
3. Run `npm test` and `npm run build` in `ui/desktop`, then look at the real window. Tests do not check layout.
