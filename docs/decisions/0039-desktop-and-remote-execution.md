# 0039 — Desktop and remote execution

- Status: **Accepted** by the lead on 2026-12-30. A consolidation: it restates rules already in force and adds none. The records it replaces are in the [archive](archive/README.md).
- Date: 2026-12-30
- Decided by: the human lead, 2026-12-30. A development agent wrote the text.
- Subsystems: `ui/desktop`, `grundyoke serve`, CLI
- Invariants: 09, 10, 12, 13, 16
- Builds on / supersedes: replaces 0007 and 0014. The host's service, sleep and wake rules are in [plan 0023](../plans/backlog/0023-smackstation-power-policy.md).

## Context
Two records described local and remote execution, the second changing the first.

## Decision

### Desktop
- An Electron app with a Svelte renderer in `ui/desktop/`. The renderer is sandboxed, has no Node access, and calls a narrow preload bridge whose sender the main process checks.
- The desktop never opens CPM's database. What it shows comes from recorded state.
- Grundyoke records cancellation, not the window. A killed run is marked `interrupted` by the next writer, which also removes partial files.
- In local mode, quitting cancels the run. In remote mode the server owns the run, and quitting only disconnects.

### Server
- `grundyoke serve` binds loopback only and is reached over SSH forwarding. Every request needs a bearer token from a `0600` file that is never logged or passed on a command line.
- It admits one run at a time and runs each as a supervised `grundyoke wallace` child, which alone holds the writer lock during the run.
- Cancel sends SIGTERM, then SIGKILL after a grace period. The slot stays busy until CPM records a terminal status, and blocked recovery is retried and reported.
- Shutdown drains the active run first. A worker whose server dies exits, and startup recovery marks its run `interrupted`.
- Event streams carry committed state only. Full import can be granted only when the server starts.

### Outcomes and retries
- A recorded outcome is never changed by late work.
- A mutation whose reply was lost after the connection opened is never sent again.

## Alternatives
Rejected options are in the [index](README.md#rejected-and-removed). The endpoint table and the original arguments are in the archived records.

## Consequences
Still open:
- Concurrent recorded runs.
- The compiled component cache is not shared between worker processes. Cold compilation on Smackstation is unmeasured.

Checks are unchanged: see [invariant checks](../invariant-checks.md).
