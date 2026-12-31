# 0041 — The UI first, and document upload

- Status: Proposed
- Date: 2026-12-30
- Decided by: pending. The lead stated the direction on 2026-12-30: prefer the UI, keep the CLI to core operations, and make document upload from the UI a priority.
- Subsystems: `ui/desktop`, `grundyoke serve`, CLI, `cpm`
- Invariants: 09, 10, 12, 13, 16, 24
- Builds on / supersedes: adds to [0039](0039-desktop-and-remote-execution.md), [0028](0028-retained-document-retrieval.md), and [0018](0018-thread-centric-analytics.md)

## Context

Features have been arriving with two ways in, a CLI command and a desktop action. Each route has to be built, tested, and documented, and they drift.

Documents have only the CLI route. A PDF added with `artifact add` belongs to no thread, so Wallace does not know it exists. In thread 12 he was given its digest and tried to read the raw PDF as extracted text (attempts 209 to 211).

## Decision (proposed)

1. **The desktop is where operator features are built.** A new feature gets a UI route. It gets a CLI command only if it is a core operation.
2. **Core operations** are what it takes to run, deploy, recover, inspect, and test without a display: `serve`, `wallace`, `call`, `observe`, `mcp`, `inspect`, `runs`, `diagnostics`, trust changes (`source`, `register`, `releases`), and `artifact add` and `get`. A new command outside this list needs its reason stated in a decision.
3. **One operation, however it is reached.** A surface calls CPM and holds no rules of its own.
4. **Upload a document into a thread from the desktop.** The desktop sends the file to the server, which retains it, extracts its text, and records both in the thread. Wallace's thread context then names it. A file that cannot be extracted says why in the UI.

## Choices for the lead

| | Question | Recommended |
|---|---|---|
| U1 | Extract on upload, or behind a button? | On upload. An unextracted document is invisible to search. |
| U2 | How is it recorded? | As a human run in the thread, so the extraction is an ordinary attempt that thread search finds. Operator runs belong to no thread today. |
| U3 | What is Wallace told? | Each attached document's name, extracted-text digest, page count, and pages without text. Not its contents. |
| U4 | Which component extracts? | The approved release that accepts the file's input contract. If more than one does, the upload fails and says so. Grundyoke names no component ([0030](0030-source-capabilities-leave-grundyoke.md)). |
| U5 | What about large files? | Refuse with the limit. The extractor reads 4 MiB. |
| U6 | Trim existing CLI commands? | No. Apply the rule to new work. |

## Alternatives

- **Both routes for every feature.** Rejected by the lead: it grows without bound.
- **No CLI.** Deployment, recovery, and testing on a host without a display need it.
- **`call --thread`.** It would let operator extractions be searched, but adds CLI surface for what upload does.
- **Tell Wallace digests by hand.** Works for testing. It is what thread 12 did.

## Consequences

`grundyoke serve` gains a write endpoint that takes file bytes, behind the same loopback bind and bearer token. It needs a size cap and an invariant check. The first extraction in each run compiles the component, which a debug build does slowly ([0039](0039-desktop-and-remote-execution.md)).

Nothing here is built.
