# Claude assignment — 3 then 7

Start from the local `thread-viewer` tip including plan 0018 in a separate worktree on `claude-catalog-registry`. Follow AGENTS.md in order. No push, merge, deployment or live-state changes. Keep the two tasks in separate commits. Coordinate with Gemini on shared CPM, contract, CLI and index files. Record progress and evidence here.

## 3. Thread catalogs under [0018 §4](../../decisions/0018-thread-centric-analytics.md)

Trace `dataset_catalog` and `view_catalog` from CPM dispatch in `crates/cpm/src/local.rs` to the result and view queries. Derive scope from the active Wallace run inside CPM. Follow saved work through its owning run, including human thread summary views. Filter before counting, sorting and pagination. Audit nested references and alternative listing paths. Keep revisions and links shared, operator discovery global, old unthreaded work readable to operators, and existing run and note scoping intact. Preserve desktop operator grouping.

Test two threads on one disposable state, both with results and views, plus unthreaded legacy data. Prove lists, cursors and counts never reveal the other thread's work. Section 4 permits explicitly supplied cross-thread result IDs under normal policy. Test that exception separately from discovery. Do not infer broader view access or change this rule silently. If a blanket explicit-ID ban is wanted, propose an amendment and await lead review. Demonstrate via actual Wallace tools and operator inspection. Record thread, run, result and view IDs.

## 7. Capability sources under [0013](../../decisions/0013-capability-registry.md)

Start with the design review. Read 0012, 0016 and the capability runbook. Resolve 0013's service phase in favor of 0016's component-only scope. Ask the lead about automatic approval versus staging and tool-name collisions. Write the Proposed amendment and wait for review before implementing any new trust or storage contract. Coordinate with Gemini's service removal before touching registration.

Once directed, limit the first slice to a local static signed index and existing release verification. Reuse grundyctl packaging and CPM registration. No Git builds, central service, remote transport or service descriptors. Test idempotent sync, wrong keys, tampered artifacts, duplicate names, partial failure, provenance, existing registrations and a real approved component invocation via MCP. Report deferred phases separately.

## Verification to return

Map checks for 01, 02, 07–10, 12–17, 21, 24 and 25 via [invariant checks](../../invariant-checks.md). Run both Python fitness scripts, workspace check, Clippy and tests, desktop tests/build if affected and the thread memory smoke test. Update the index, architecture, roadmap and runbooks. Report commits, commands and host, demonstration IDs, lead decisions needed and unverified paths.
