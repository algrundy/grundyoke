# 0024 — Source capabilities leave Grundyoke

- Status: **active.** The cleanup fixes and the removal of `fec_import` are built. The contract additions are next and need the lead's review of their shape.
- Owner: development agent (Claude), for the human lead.
- Decision: [0030](../../decisions/0030-source-capabilities-leave-grundyoke.md) (Accepted 2026-12-27). It also directs §1–4 of [0029](../../decisions/archive/0029-stabilize-existing-workflows.md) and §1 of [0023](../../decisions/0038-datasets-queries-and-results.md).
- Related: [plan 0025](0025-wallace-defines-schemas.md) needs step 4 below.

## Objective

No code in Grundyoke names a data source. FEC and SEC become signed WASM components in `grundy-barn`, and Wallace reaches them like any other approved component. Both keep working throughout.

**Out of scope:** the shelf Wallace manages and components built from pinned source (0030 §7), and schemas without documentation (plan 0025).

## Steps

| Step | State |
|---|---|
| 1. Cleanup from 0029 §1–3: test harness, desktop replay, terminal outcomes | Built. Live desktop check open. |
| 2. Remove `fec_import` | Built |
| 2b. Move Vact's components, the document-text extractor among them, to `grundy-barn` (0030 §2) | Started 2026-12-30: sources copied from commit `f6a9fa9`, not yet committed, built for `wasm32` or published there. Publish with the same signing key and a new version number. |
| 3a. Contract shape: declared parameters, host-performed fetch, bounded reads, two ABI versions | Next. Needs review before building (0030 §3). |
| 3b. SEC as a component in `grundy-barn`; compare results; remove `cruntime::sec` | Not started |
| 4. Generic definition and publication | Not started |
| 5. FEC as a component; compare a revision row for row; remove `cruntime::fec`, the `fec_*` tools and `sact::Dataset` | Not started |
| 6. Fitness check for source names in `scripts/` | Not started |

## To settle in the 3a contract

Found 2026-12-30 while scoping new sources ([plan 0033](../backlog/0033-congress-and-minnesota-records.md)):

- **Operator identity.** SEC requires a declared User-Agent. The host has to send one the operator configured; the component must not choose it.
- **Credentials.** Some APIs need a key (Congress.gov does). The host has to attach it; the component, the model and the receipts must not see it.
- **Byte-range fetch.** Reading one record from a large remote file needs a bounded `Range` request. Common Crawl (wanted by the lead, later) is the case: find a page in its URL index, then fetch only that record.
- **Limits, routes and credentials.** Proposed in [0043](../../decisions/0043-polite-outbound-requests.md), [0044](../../decisions/0044-network-routes.md) and [0045](../../decisions/0045-credentials.md). Settle them with the contract shape.

## Affected

`cpm`, `sact`, `cruntime`, `grundyoke`, `capability`, `capability-sdk`, `crules`, `policies/`, `ui/desktop`, and the `grundy-barn` repository.

Invariants 04, 05, 08, 09, 12, 13, 15, 16, 17, 22, 23 and 25. Their checks are in the [check map](../../invariant-checks.md).

## Progress

2026-12-27:

- **Test harness (0029 §1).** The `serve` tests pass `--bind 127.0.0.1:0` and read the address the server prints. No test picks a port in advance.
- **Desktop replay (0029 §2).** `remote.cjs` tracks whether a connection opened. A mutation whose reply was lost after that is never sent again. The person is told that Grundyoke may already have it, and the window reloads the recorded runs. Reads, and mutations that never connected, still wake the host and are sent again. A reply cut off partway used to leave the request waiting forever. It is now reported.
- **Terminal outcomes (0029 §3).** `finish`, `finish_attempt`, component start and component completion refuse to change a recorded outcome. 0029 left open whether late work could change a cancelled receipt. It could: with the new checks removed, late component work changed a cancelled attempt to completed and attached its output.
- **`fec_import` removed (0029 §4, 0023 §1).** The tool, `cruntime::fec::import`, `components/fec-indiv`, the `--component` flag and the silent 1,000-row default are gone. New states do not create `fec_imports` or `fec_indiv`. Existing ones are left alone, and old receipts still show their import ID and archive digest.

A built-in removed in a later step moves its receipt pointers to `sact::contract::retired_returns`, as `fec_import` did. Otherwise `run_inspect` stops showing what its old receipts refer to.

## Verification (2026-12-27)

Run in a Linux x86-64 container on a copy of the working tree, against DuckDB 1.5.3. The base was `49504c7` plus uncommitted documentation.

| Check | Result |
|---|---|
| `cargo test --workspace --locked` | 102 passed, 0 failed (100 before the change) |
| `cargo clippy --workspace --all-targets` | No warnings |
| `serve` suite, 20 runs, four at a time | 200 passed, 0 failed, no port clash |
| `ui/desktop` `npm test`, `npm run build` | 31 passed (28 before); builds |
| New lost-reply test against the old `remote.cjs` | Fails, as it should |
| `work_that_finishes_after_cancellation_records_nothing` with the checks removed | Fails, as it should |
| A state written by the previous binary, opened with the new one | `inspect 2` shows the old failed `fec_import` attempt and its error. The `fec_indiv` row is kept. `call fec_import` is refused as unknown. MCP `tools/list` has 19 tools, without `fec_import`. |
| `check-crate-edges.py`, `check-doc-links.py` | Pass |

## Not verified

- Nothing was run on the Mac or on Smackstation, and nothing was run against live FEC or SEC sites.
- The wake, submit, cancel and reopen demonstration that 0029 asks for, on the real desktop. `WallacePane.svelte` builds, but its reload after a lost reply has not been seen in a window.
- An old state with a completed `fec_import` is covered by a test with rows written in the old shape, not by a real old import.
- 0029 §1 also asks for roadmap branch names to be replaced with evidence links. That was not done.
