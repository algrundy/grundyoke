# 0030 — Source capabilities live outside Grundyoke

- Status: Accepted
- Date: 2026-12-27
- Decided by: the human lead, 2026-12-27. The lead set the direction the same day: Grundyoke is a core; capabilities for particular sources, such as FEC and SEC, are developed in isolation in another repository, and Wallace reaches them through the extension mechanism. The same day the lead created that repository, `grundy-barn`, and ruled out service binaries for Wallace to deploy. A development agent wrote the details.
- Subsystems: `cruntime` (`fec`, `sec`), `sact` (tool names, `Dataset`), `cpm` (`local`, `datasets`), `capability` (WIT and release contract), `capability-sdk`, `crules` and `policies/`, `components/`, the `grundy-barn` repository
- Invariants: 04, 05, 08, 09, 12, 13, 15, 16, 17, 20–25
- Builds on: [0004](0004-external-components-and-services.md), [0012](0012-capability-contract-in-grundyoke.md), [0016](0016-retire-external-sact-services.md), [0022](0022-capability-sources-component-only.md), [0023](0023-hard-coding-review.md) §1, [0029](0029-stabilize-existing-workflows.md). Replaces 0023 §3 and [plan 0003](../plans/completed/0003-fec-indiv-through-vact.md).
- Plan: [0024](../plans/active/0024-source-capabilities-leave.md)

## Context

The architecture already says that capability repositories hold the capabilities and that Grundyoke has one capability mechanism, signed components (ARCHITECTURE.md §2). The code does not match it:

- **9 of the 22 built-in tools belong to one source.** Eight are `fec_*`; the ninth is `sec_company_concept`.
- **The source code is in the execution crate.** `cruntime::fec` and `cruntime::sec` are about 1,580 lines of downloading, scraping and parsing two websites. Nothing else in `cruntime` uses them.
- **The contracts know the source too.** `sact::Dataset` lists two FEC files, and CPM's state has `fec_sources` and `fec_documentation` tables.

Invariant 25 says code must not encode a particular dataset or schema, so this is a gap against the letter of the invariants as well as their intent. Each further source would add to `sact`, `cruntime` and `cpm` again.

Deleting the code is easy. Replacing it is not, because a component cannot do what these tools do today:

1. **No network.** The five host capabilities are reading an input, writing an output, progress, logging and a clock. The component policy permits only `derive_artifact`.
2. **No parameters.** `ComponentArgs` takes one artifact digest, a contract and a version. "Committee master, 2024" or "this CIK and tag" cannot be expressed.
3. **No generic publication.** Turning rows into a typed, pinned dataset runs through `fec_propose_table` and `fec_publish_table`, keyed by FEC archive and cycle.
4. **No streaming.** The guest ABI buffers whole inputs, and FEC archives can be very large.

## Decision

### 1. The boundary

**If it names a source, it is not in Grundyoke.** Grundyoke keeps what works on any data: artifacts, table definitions, publication, links, queries, saved results, runs, threads, notes, views, policy and component hosting. No new source-specific code is added to Grundyoke from acceptance onward.

### 2. Capabilities are developed in isolation

**Capabilities live in [grundy-barn](https://gitlab.com/algrundy/grundy-barn).** Vact was the template: its working components and build setup are reused where they fit, and no new work goes there. Its signed `csv-to-json` and extraction releases stay usable until the barn publishes replacements.

The barn depends on `capability-sdk` and uses `grundyctl` to publish. It never depends on `cpm`, `sact` or `cruntime`. Grundyoke's tests never build a capability from source; they use a published release or a small fixture. If a capability cannot be built that way, the contract is missing something, and the contract is what gets fixed.

The WIT and `capability-sdk` stay in Grundyoke, and the barn pins them by git revision, as Vact does. The SDK is generated from the WIT, so keeping them together gives the specification one owner. If the barn held the SDK, it would be checking its work against its own copy of the spec.

**The barn holds signed WASM components only.** No service binaries and no containers for Wallace to deploy (0016).

### 3. The contract gains what a source needs

Each item is a change to `capability` and needs its exact shape reviewed before it is built:

- **Declared parameters.** A release carries a schema for its arguments. CPM validates a call against it, records the arguments, and shows the schema in `tools/list`.
- **Host-performed fetch.** A component asks the host for a URL; it never opens a socket. The release declares the origins it needs, the operator approves them with the release, and the host refuses everything else, redirects included. The host enforces size, time and per-origin rate limits, retains the bytes by digest, and records the URL, time and digest. Policy gains a separate effect for it.
- **Bounded reads of large inputs**, without buffering the whole input.

Components built for `grundy:capability@1.0.0` must keep working. `tools/list` currently offers only releases that match one ABI string, so supporting two versions is part of this work.

### 4. Definition and publication become generic

`fec_propose_table` and `fec_publish_table` become operations over any retained artifact or component output that carries rows. The scope is a caller-supplied label, not an FEC cycle. Definition checks, append-only revisions, stated coverage, the full-import grant and provenance stay as they are. Schemas for data without official documentation are [0031](0031-wallace-defines-schemas.md).

### 5. Order

0029's first three items come first: test harness, desktop replay, terminal outcomes. Then:

1. **Retire `fec_import`** (0029 §4, 0023 §1). It needs no replacement.
2. **Move SEC first.** It is one small JSON fetch, so it proves parameters, fetch and approval with the least else in the way. Remove `cruntime::sec` when the component returns the same result with a receipt.
3. **Make definition and publication generic**, still fed by the built-in FEC code.
4. **Move FEC.** Compare a published revision against one from the old path, row for row, then remove `cruntime::fec`, the `fec_*` tools and `sact::Dataset`.

A built-in tool is removed only when its replacement is approved and its workflow has been run end to end. Old runs, receipts, retained archives and `fec_*` tables stay readable (12).

### 6. No gap in service

The order above keeps FEC and SEC working throughout. The lead was offered the faster choice, deleting both now, and accepted this order. Deleting first would leave Wallace no way to acquire data until §3 is built.

### 7. Later, each under its own record

Raised by the lead on 2026-12-27. Neither is needed to move SEC or FEC.

- **A shelf that Wallace manages.** Wallace chooses which approved components are on hand, within a limit, and can add, swap and drop them. Dropping one takes it off the shelf; the release and its receipts stay (12). Trust is unchanged: Wallace can shelve only what the operator approved, or what a trusted source supplied (0022 §6). What Wallace keeps, drops and fetches again becomes something to measure. A limit on the number of tools is likely more telling than one on bytes, because each tool offered also takes room in the model's context.
- **Components built from pinned source.** Compiling runs a project's build scripts and macros outside the WASM sandbox, so the build needs its own isolation. Until then the barn builds and signs. If Wallace later writes or compiles a component, it should arrive as a separate, untrusted source with its own key, staged for the operator.

## Alternatives

- **Move `fec` and `sec` into another crate in this workspace.** It tidies `cruntime`, but Grundyoke still grows with every source.
- **Only turn the FEC datasets into data (0023 §3).** The tools, parser and tables would still belong to one source.
- **External services, as Sact had.** Isolated development, which is the part worth keeping. 0016 removed that path because it added a second mechanism and a process per capability.
- **Let components open their own connections.** Simpler to write. Rejected: the host could no longer limit, retain or record what was fetched (09, 13, 15).
- **Dynamic native libraries.** Attractive for speed and simplicity. Rejected: no sandbox and no resource limits, and a crash takes the host down. Components already give most of the benefit, because Wasmtime compiles them to native code before running them.
- **Keep building in Vact.** Rejected by the lead: it is a remnant of Valle, and a fresh repository is a stricter test of the boundary.

## Consequences

**Easier**
- A new source is a new release. Grundyoke is not rebuilt and does not grow.
- A capability can be written and tested without the rest of the codebase in view.
- Every fetch has the same limits and the same receipt.

**Harder**
- The contract grows, and it is the hardest part to change later.
- Approving a release now also means approving where it may connect.
- Tool names change, which affects recorded tool-transition preferences (0010) and any saved instructions that name `fec_*` tools.

**Checks**
- Add a fitness check to `scripts/` that fails when source names appear in Grundyoke's crates, with the current files listed as exceptions that shrink to none.
- Update invariant 25's row in [invariant-checks.md](../invariant-checks.md) when that check lands.
