# Claude assignment — 3 then 7

- Status: **completed.** Closed 2026-12-29: the lead judged this complete. Items listed as not verified stay unverified. Decision 0018 records the slice 4 readings as accepted.

Start from the local `thread-viewer` tip including plan 0018 in a separate worktree on `claude-catalog-registry`. Follow AGENTS.md in order. No push, merge, deployment or live-state changes. Keep the two tasks in separate commits. Coordinate with Gemini on shared CPM, contract, CLI and index files. Record progress and evidence here.

## 3. Thread catalogs under [0018 §4](../../decisions/0018-thread-centric-analytics.md)

Trace `dataset_catalog` and `view_catalog` from CPM dispatch in `crates/cpm/src/local.rs` to the result and view queries. Derive scope from the active Wallace run inside CPM. Follow saved work through its owning run, including human thread summary views. Filter before counting, sorting and pagination. Audit nested references and alternative listing paths. Keep revisions and links shared, operator discovery global, old unthreaded work readable to operators, and existing run and note scoping intact. Preserve desktop operator grouping.

Test two threads on one disposable state, both with results and views, plus unthreaded legacy data. Prove lists, cursors and counts never reveal the other thread's work. Section 4 permits explicitly supplied cross-thread result IDs under normal policy. Test that exception separately from discovery. Do not infer broader view access or change this rule silently. If a blanket explicit-ID ban is wanted, propose an amendment and await lead review. Demonstrate via actual Wallace tools and operator inspection. Record thread, run, result and view IDs.

## 7. Capability sources under [0013](../../decisions/0013-capability-registry.md)

Start with the design review. Read 0012, 0016 and the capability runbook. Resolve 0013's service phase in favor of 0016's component-only scope. Ask the lead about automatic approval versus staging and tool-name collisions. Write the Proposed amendment and wait for review before implementing any new trust or storage contract. Coordinate with Gemini's service removal before touching registration.

Once directed, limit the first slice to a local static signed index and existing release verification. Reuse grundyctl packaging and CPM registration. No Git builds, central service, remote transport or service descriptors. Test idempotent sync, wrong keys, tampered artifacts, duplicate names, partial failure, provenance, existing registrations and a real approved component invocation via MCP. Report deferred phases separately.

## Verification to return

Map checks for 01, 02, 07–10, 12–17, 21, 24 and 25 via [invariant checks](../../invariant-checks.md). Run both Python fitness scripts, workspace check, Clippy and tests, desktop tests/build if affected and the thread memory smoke test. Update the index, architecture, roadmap and runbooks. Report commits, commands and host, demonstration IDs, lead decisions needed and unverified paths.

## Status

Owner: Claude (Opus 5.5), branch `claude-catalog-registry` in worktree `grundyoke-claude`, from `thread-viewer` at b353e7a. Nothing pushed, merged or deployed. Live state on Smackstation (4810, `remote-verify`) was not touched.

| Task | Status |
|---|---|
| 3. Thread catalogs | Implemented, tested and demonstrated. Its readings of 0018 §4 await the lead's review (see [0018, Slice 4](../../decisions/0018-thread-centric-analytics.md#slice-4-catalog-isolation-directed-2026-12-23-through-plan-0020)). |
| 7. Capability sources | Design review done. [0022](../../decisions/0022-capability-sources-component-only.md) **accepted** 2026-12-23 after two reviews. Subsequent implementation and tests are in [plan 0021](0021-capability-sources.md#verification). |

Task 3 commit: `234004f` ("Scope Wallace's catalogs to its thread").

**Coordination with Gemini.** No Gemini worktree or branch existed when this started. Task 3 touched only CPM catalog code (`results.rs`, `views.rs`, `threads.rs`, one call in `queries.rs`, dispatch in `local.rs`) and three tool descriptions in `sact/src/lib.rs`. It did not touch `wallace/src/lib.rs`, registration, services, `crules` or the CLI. Gemini's 0016 removal will delete `cruntime/src/service.rs`. That file also explains why `cargo check -p cpm` and `cargo test -p cpm` fail when run alone: `reqwest`'s `json` feature is enabled only through workspace feature unification. Workspace builds are unaffected.

## Task 3 evidence

**Decisions.** This implements [0018](../../decisions/0018-thread-centric-analytics.md) §4 (slice 4) and keeps slices 1 and 3 (`run_list`, `run_inspect` and note scope) as they were. Nothing on the **Rejected and removed** list is reintroduced. The tool shapes stay additive: `dataset_catalog` gains `scope` on scoped lists, and three descriptions gain one sentence each. The slice is directed, so no new record is needed. The interpretations are recorded in 0018 for review.

**Trace.** All of Wallace's tools reach CPM through `cmcp` → `Coordinator::call` or `Coordinator::query_dataset` with Wallace's `Run`.

- `local.rs` `execute` computes `threads::discovery_scope(run)` for `dataset_catalog`, `query_save` and `view_catalog`. `queries.rs` `admit_query` does the same for saved-query names.
- `results::catalog` → `list` and `saved_queries`, `results::save_query`, `SavedQuery::latest` and `views::catalog` apply `threads::made_in(attempt column)` in `WHERE`, before `ORDER BY`, `LIMIT` and `OFFSET`.
- The observer (`cpm::observe`, used by `grundyoke observe`, `mcp --read-only`, `serve` `/views` and the desktop) passes no scope.
- Other paths audited:
  - Detail by ID (`dataset_catalog {result}`, `result_page`, `dataset_query {result}`, `view_save`) is the §4 exception and stays open.
  - Revisions, links and their details are shared.
  - `run_list`, `run_inspect` and notes were already scoped.
  - Context assembly (`memory::references`) reads only the thread's own runs.
  - `thread_inspect` and `thread_list` are operator-only.
  - Lineage inside a result's detail may name another thread's result. It is kept as provenance (15).

**Tests.** Smackstation (Fedora, `~/grundycraft/grundyoke-claude`, a disposable copy of this worktree), `DUCKDB_DOWNLOAD_LIB=1 cargo test --workspace`: 93 passed, 0 failed. Log: `~/grundycraft/logs/claude-test-1.log`. New tests are in `crates/cpm/src/thread_isolation.rs`:

- `catalogs_list_only_the_active_threads_saved_work`:
  - Setup: two threads on one state, with 21 interleaved results each from real `dataset_query` saves, 26 views each, saved queries under one shared name, a human summary view in thread A, and unthreaded operator results, views and saved queries.
  - Each thread's offset pages and `next_before` cursors hold exactly its own work: results paged 20 then 2 or 1, views paged 25 then 2.
  - Shared revisions are listed to both threads.
  - Opening another thread's or an unthreaded view fails as missing, and `thread` naming another thread is refused.
  - A saved-query name resolves within the thread, and saving another thread's attempt is refused.
  - `run_list` and `run_inspect` scoping is unchanged.
  - Operators list everything, and per-thread view grouping is unchanged.
- `an_explicit_result_id_from_another_thread_is_usable`: another thread's result, and an unthreaded result, work by ID through `dataset_catalog {result}`, `result_page`, `dataset_query` and `view_save`. Using one does not make it listed.

On the Mac: `cargo check --workspace --all-targets` and `cargo clippy --workspace --all-targets` were clean. `python3 scripts/check-crate-edges.py` checked 12 crates with 0 violations. `python3 scripts/check-doc-links.py` reported 0 broken links. `ui/desktop` `npm test` passed 22 tests; the desktop code is unchanged. Thread memory smoke test `python3 scripts/check-thread-memory.py` on Smackstation: exit 0, replay digest `effc9875…9248` as before.

**Demonstration.** Smackstation used Wallace on `qwen3.5:9b` through `grundyoke wallace` and operator inspection through `grundyoke observe`, `inspect` and `thread show`. The state was `~/.local/state/grundyoke/claude-isolation-demo`, a reflink copy of `remote-verify.backup-pre-threads-20261223` holding unthreaded legacy result 1 and view 69. Scripts are in `~/grundycraft/scratch/claude-isolation-demo{1,2,3}.sh`, logs in `~/grundycraft/logs/claude-isolation-demo{1,2,3}.log`.

| Thread | Runs | Saved results | Views |
|---|---|---|---|
| 1 "Isolation A" | 17 (Wallace), 19 (human summary), 20, 22 | 2, 4 (summary) | 121, 125 (summary) |
| 2 "Isolation B" | 18, 21 | 3 | 124 |
| Unthreaded (legacy) | 1–16 | 1 | 69 |

- Run 20 (thread 1): `dataset_catalog` attempt 126 listed results [4, 2], revisions [2, 1], no saved queries, and `scope.thread_id` 1. `view_catalog` attempt 127 listed views [125, 121] with `next_before` null.
- Run 21 (thread 2): attempt 128 listed results [3] and revisions [2, 1]. Attempt 129 listed views [124].
- Run 22 (thread 1), explicit IDs: `result_page {result: 3}` attempt 130 completed, with 10 rows of thread 2's result. `view_catalog {view: 124}` attempt 131 failed with "no saved view 124".
- Operator: `observe dataset_catalog` listed results [4, 3, 2, 1] with no `scope`. `observe view_catalog` listed 125, 124, 121 and 69 (thread null). With `thread` 1 it listed [125, 121], and with `thread` 2 [124]. Legacy result 1 and view 69 opened. `thread show` counted 2 results and 2 views for thread 1, and 1 and 1 for thread 2.

**Invariant checks touched.**

| Invariant | Check |
|---|---|
| 02 | New `thread_isolation` tests, added to the map. |
| 10 | Operator catalogs stay global, checked by `catalogs_list_only_the_active_threads_saved_work`. |
| 12, 15 | No record changed: the filter reads only. Results keep their lineage, and the summary test still passes. |
| 13 | Scope comes from CPM's record of the run, not from an argument, and no permission is added. |
| 09, 16 | Refusals are recorded as failed attempts (131). |
| 07, 08 | Filtering runs in SQL, and no rows move through the model. |
| 25 | No dataset or column is named in the code. |
| 17, 21 | Demonstrated through `grundyoke wallace` and the operator CLI. |
| 24 | Directed slice; readings recorded in 0018. |
| 01, 14 | Unaffected. |

**Not verified.**

- `serve` and the desktop against this build. Their code paths are unchanged, and the desktop's `view_catalog {thread}` grouping was checked through `observe`.
- A remote desktop window.
- Larger models.
- The per-name saved-query version leak is recorded, not fixed (see the runbook).
- `cargo test -p cpm` alone (the pre-existing feature gap above).

## Task 7 progress

**Design review.** Read [0013](../../decisions/0013-capability-registry.md), [0012](../../decisions/0012-capability-contract-in-grundyoke.md), [0016](../../decisions/0016-retire-external-sact-services.md) and the [capability runbook](../../runbooks/components/capabilities.md), and checked them against `cpm::components::register_release`, `cruntime::vact::release` (`Keyring::verify`, `verify_release`), `grundyctl::publish` and `policies/local-components.star`. Findings, each answered in 0022:

1. 0013's service descriptors (section 4, phase 4) were first read as contradicting 0016. At acceptance the lead corrected this: a component can be the capability to use a service, so descriptors are unnecessary rather than contradictory. They are withdrawn, and sources carry signed components only.
2. A "signed index" needs a new `payload_kind` in `capability`'s format, because `Keyring::verify` accepts only descriptor payloads. This is the one format change, so it needs review.
3. `register` records no run or attempt. Sync and approve are proposed as recorded human runs.
4. Trusting a source's keys would let it publish a new version of another source's component ID, which would become the tool's default. The lead chose to bind IDs to their first source. An explicit `--adopt` is proposed for IDs already registered by hand.
5. The existing policy already refuses non-`approved` releases, so staging needs no policy change.

**Lead decisions, 2026-12-23** (asked in session):

- **Approval.** Sync stages new releases, and the operator approves them.
- **Collisions.** A component ID is bound to the first source or manual registration.

Both are recorded in 0013's header, in 0022, and under **Rejected and removed**.

**Lead's second review, 2026-12-23** (revises the first; recorded in [0022](../../decisions/0022-capability-sources-component-only.md)'s header):

- The signed-index contract change is approved.
- **Approval:** a source the operator marks trusted (`--auto-approve`) approves what verifies, and others stage. Staging alone would surface a forgotten approval late, mid-run, as an ambiguous error. Auto-approval is for development sources; production sources stay untrusted (guidance). A staged release is refused with a reason naming the source and the approve command.
- **Collisions:** a component ID is bound to its first **signing key**, replacing the first-source binding and `--adopt`. The source stays as provenance.
- No namespaced tools. Every add, sync, trust change and approval is a recorded run.
- Human-readable names are required: a component's display name must differ from its ID, and keyring entries carry a `name`.
- A component may be a capability or a routine driving a local service (0016's acceptance note). The daemon side is deferred to its own record.

**Coordination with Gemini.** `register_release` calls `services::check_service_tool_available`, which Gemini's 0016 removal (task 5) deletes. 0022's first slice waits for that removal or is rebased onto it. Gemini: please take the next free decision number after 0022. *Update, 2026-12-23:* the lead handed plan 0019 to Claude. The removal landed on `isolation` ([plan 0019, task 5](0019-gemini-handoff.md#task-5-evidence)), so `register_release` no longer has a service check, and 0022's first slice waits only for review. Plan 0019 took decision number 0023.

**Next: 0022 accepted 2026-12-23.** Build the first slice as 0022's Consequences list it: a local directory, the signed index, the named keyring, `source add`, `sync`, `trust`, `approve` and `list`, the key binding and the naming rules. It reuses `grundyctl` packaging, `verify_release`, `check_component` and CPM registration. Its tests are listed in 0022, ending with an approved component called through MCP.

**Deferred phases**, reported separately. Each needs its own review:

- revocation and `source remove`;
- source key rotation;
- remote transports (HTTPS, S3, package registry);
- index freshness and rollback protection for remote sources.

Withdrawn: service descriptors. Still rejected: Git builds and a central service.

## Verification summary (both tasks)

| Check | Result | Host |
|---|---|---|
| `cargo test --workspace` (`DUCKDB_DOWNLOAD_LIB=1`) | 93 passed, 0 failed | Smackstation, disposable checkout `~/grundycraft/grundyoke-claude` |
| `cargo check --workspace --all-targets`, `cargo clippy --workspace --all-targets` | clean | Mac |
| `python3 scripts/check-crate-edges.py` | 12 crates, 0 violations | Mac |
| `python3 scripts/check-doc-links.py` | 0 broken | Mac, after each commit's docs |
| `python3 scripts/check-thread-memory.py` | exit 0 | Smackstation |
| `ui/desktop` `npm test`, `npm run build` | 22 passed, build succeeded (desktop code unchanged) | Mac, Node 26 |

**Invariant map for task 7.** No code was written, so no check ran or changed. 0022 names the checks its slice must add: 13 (staged release refused), 15 (provenance), 16 (partial failure), 17 and 21 (MCP demonstration), and 22 (the edge script; no new edge). 24 was met by stopping at a Proposed record until the lead accepted it.

**Not verified.**

- This handoff covered design only. See [plan 0021](0021-capability-sources.md) for local source verification.
- `serve`, the desktop and a remote window against the task 3 build.
