# 0002 — Local FEC INDIV slice

- Status: Implemented for the first slice. Broader storage and runtime choices remain open.
- Date: 2026-12-07

## Workflow

A researcher asks Wallace to import the FEC's individual contributions for a cycle and can inspect the resulting receipt and rows. The original scaffold had crate boundaries and no executable capabilities, model loop, or database. The CLI gives the slice a runnable entry point while Codui is still a separate scaffold.

## Decisions

- Sact describes three composable tools. Wallace discovers them through an actual MCP session and uses Rig for the model loop. Grundyoke opens the same MCP connection for a human CLI call and can expose the tools via stdio. A fixed local policy distinguishes disk writes from catalog reads and requires a process-level grant for whole-archive database imports. CPM persists the policy source and digest, objective, caller, attempts, and tool results.
- Runtime handles HTTPS, archive storage, ZIP traversal, and SQL. The WASM component accepts bounded batches of physical lines and returns the normalized fields. It has zero host imports. The WIT contract, fuel and memory limits, archive and line bounds, and parser digest give a narrow execution boundary. The ZIP stays on disk and rows move directly from the parser to SQL.
- SQLite commits rows, their receipt, and the successful attempt in one transaction. This makes the slice runnable without a database service. An archive is renamed into content-addressed storage before it is registered in SQL. A crash between the file and SQL commits can leave an unregistered file that a later identical download can reuse. Each Grundyoke process has a local writer lock. Read-only run inspection uses the committed WAL snapshot.
- The FEC source search reads the official INDIV links. The download capability constructs the cycle URL and restricts redirects to the FEC's current bulk bucket and matching object. A changed catalog layout or bucket is a visible tool failure until support is updated.

## Trade-offs and remaining work

An OpenFEC query would exercise filtered API results and credentials. Bulk downloads exercise the seekable source artifact, resumable human workflow, and source-line provenance that Grundyoke needs. A single all-in-one import tool would shorten the demo but hide the handoffs that Wallace and operators need to inspect and reuse.

The full historical archive is the size tested for this local store. A full contemporary cycle needs separate throughput and storage measurements before choosing a production write path. Full imports hold a SQLite transaction for the duration of ingestion. A malformed row fails the attempted import with its physical line number. A separate design is needed for quarantine or partial publication. Stopping the process interrupts work and the next writer records that outcome. Live cancellation, continuing a model conversation after restart, artifact garbage collection, remote workspaces, and the Codui Activity panel are outside this slice.
