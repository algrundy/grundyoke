# 0029 — Stabilize existing workflows before adding capabilities

- Status: Proposed
- Date: 2026-12-26
- Decided by: pending as a whole. The lead paused feature work and requested a cleanup review. §1–4 were directed on 2026-12-27 by accepting [0030](../0030-source-capabilities-leave-grundyoke.md), whose §5 puts them first. They are built: see [plan 0024](../../plans/active/0024-source-capabilities-leave.md#progress).
- Scope: The Mac desktop, the supervised Wallace run, CPM receipts, the legacy FEC import, and the checks for those workflows.
- Invariants: 09, 10, 12, 13, 15–20, 22–25
- Builds on: [0007](0007-electron-desktop.md), [0008](0008-dataset-queries-and-capability-contracts.md), [0014](0014-remote-wallace-execution.md), [0018](../0018-thread-centric-analytics.md), [0021](0021-documentation-structure-and-completion-evidence.md), [0023](0023-hard-coding-review.md), and [0025](0025-smackstation-power-policy.md).

## Context

The daily workflow is to open the desktop, wake Smackstation as needed, submit an investigation, and reopen or cancel it through its recorded run. The cleanup should make that workflow more predictable and easier to trace. The review compared the code at `694bd36` with the architecture, decision index, invariant map, and runbooks. It found a reproducible desktop retry problem, a flaky integration harness, inconsistent guards around recorded outcomes, and an obsolete publication path already covered by 0023.

## Proposed order

### 1. Fix the test harness and document the baseline

`free_loopback_addr` in [the serve integration tests](../../../crates/grundyoke/tests/serve.rs) asks the OS for a port and drops the listener before the child binds it. The parallel workspace suite hit `Address already in use` while starting `blocked_cancellation_settlement_keeps_admission_busy_until_recorded`. The actual [server](../../../crates/grundyoke/src/serve.rs) can bind port `0` and already prints the address it owns. Let the test child bind port `0` and read that address from the ready line. Run the parallel suite repeatedly to verify the fix. Keep the timeout and cancellation assertions.

Record the existing Mac DuckDB test setup in the [check map](../../invariant-checks.md#running-the-checks), which still says the Mac can only check and lint. Correct the architecture where its status table says current dataset revisions live in SQLite. CPM tracks them there and the current typed rows live in DuckDB. In the roadmap, replace handoff branch references with evidence links for work already merged. Use existing test entry points and keep the baseline runnable without Ollama or production data.

### 2. Prevent automatic replay when the desktop cannot know the outcome

In [the remote desktop transport](../../../ui/desktop/electron/remote.cjs), `requestOnce` marks all request errors `unreachable`, including errors after connecting. `requestJson` can then wake the host and replay a `POST`. A later SSH probe cannot tell whether the server had already accepted that submission. In a local loopback fixture, the first request was accepted and its response was lost. The next wake check caused a second `POST`, and the client returned the second run ID.

Keep the wake-and-retry path in [0025](0025-smackstation-power-policy.md#decision) when the original connection failed before the request could have reached the server. For a mutation with uncertain delivery, report that the outcome is unknown and refresh the existing run or thread view before the user decides to retry. Read-only requests can still reconnect. Add a test for a lost reply after receipt of a POST alongside the existing closed-tunnel test. Verify both new-run submission and an append-only thread action through the same remote transport.

### 3. Make CPM preserve terminal outcomes consistently

In [CPM's built-ins](../../../crates/cpm/src/local.rs), `finish` and `finish_attempt` update by ID alone. [Query completion](../../../crates/cpm/src/queries.rs) checks the attempt is still `running` inside the commit transaction. [Component execution](../../../crates/cpm/src/components.rs) marks a queued attempt running and later commits outputs without the equivalent status check. The code review identified this inconsistency. Whether a live cancellation can produce a changed terminal receipt is unverified.

Reuse the query path's transactional check where a late worker can publish. CPM should verify the current run and attempt states before moving an attempt to running or publishing output rows. Keep admission, result publication, and receipt commit in their existing transaction boundaries. Share the status predicates where they match; keep query, component, and built-in output handling with their owners. Demonstrate with a deterministic test that a worker finishing after cancellation cannot change the recorded outcome or attach new output rows. Rerun the server's cancellation, drain, and restart recovery tests. This concerns execution receipts under 0014. Wallace's decision steps remain in [0027](../0027-step-transitions-evidence-authorization-stop.md).

### 4. Retire the original SQLite FEC import as its own change

`fec_import` still exposes a fixed-schema write path and accepts a silent 1,000-row sample. Its current replacement, `fec_publish_table`, takes explicit coverage and publishes typed, pinned DuckDB revisions. Start with §1 of [0023](0023-hard-coding-review.md#1-retire-fec_import) for lead review. Remove the old tool, its legacy WASM normalizer, and the related CLI option together. Preserve the existing SQLite tables and the ability to inspect prior import receipts. Verify the old tool disappears from discovery, a prior receipt still opens, and the normal FEC publication path still records coverage and provenance. Review the limits configuration and dataset manifest proposals in 0023 separately.

## Follow-up findings

- **Long-running built-ins under the CPM lock.** [`Coordinator::call`](../../../crates/cpm/src/local.rs) holds the connection mutex while `fec_download` does network I/O. `fec_profile` decompresses and scans inside a SQLite transaction. The query and component paths already have a short admission and completion pattern. After outcome settlement is tested, use `fec_profile` as the first candidate to pin a source, scan outside the transaction, and record its result in a short commit. Publication writes to both SQLite and DuckDB and deserves its own review before changing transaction placement.
- **Cold component compilation.** [Plan 0008](../../plans/active/0008-unstructured-retrieval.md#verification) recorded a 52–58 second first extraction in the Mac debug host and about 0.6 seconds for the 82-page PDF with the default build's cache warm. [0014](0014-remote-wallace-execution.md) assumed per-worker recompilation would be small. Measure a release build on Smackstation before proposing persistent caches or changing process boundaries.

## Alternatives

- A broad file split or rewrite would move the code before the failure cases are covered. Make each change against an existing operator workflow and split modules only where it clarifies that work.
- Server-side mutation IDs could support safe retries after ambiguous delivery. They would add a request and storage contract. The immediate fix can reuse the run and thread views.
- Keeping the old importer as a sample still exposes another callable write path. Its recorded history can remain readable after the tool is retired.

## Completion evidence

Use the [invariant checks](../../invariant-checks.md) for observations, authority, history, provenance, and failures (09, 12, 13, 15, 16). Keep `explicit_cancellation_settles_and_admits_next_run`, `blocked_cancellation_settlement_keeps_admission_busy_until_recorded`, `unexpected_crash_recovers_interrupted_run_on_restart`, and the recorded-run desktop tests. Add the missing lost-reply and late-completion cases. Preserve `publication_is_validated_idempotent_and_append_only` and document the old receipt and replacement publication IDs. Before resuming feature work, demonstrate wake, submit, cancel, and reopen on the desktop with those receipts. Run both fitness scripts and record the baseline and remaining gaps under [the completion evidence rules](../../plans/README.md#completion-requires-evidence).

At review time, all 28 desktop tests, the scripted CLI replay, and both fitness scripts passed. The parallel Rust run hit the port collision described above. All 100 Rust tests passed on the serial rerun. Live Smackstation behavior remains unverified in this review.
