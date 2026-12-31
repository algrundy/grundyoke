# Invariant checks

This file maps each invariant in [INVARIANTS.md](../INVARIANTS.md) to the checks that would fail if the invariant were violated. These checks are architectural fitness functions. Decision [0040](decisions/0040-how-work-is-decided-and-documented.md) sets the rules:

- Work that touches an invariant cites its checks here.
- Where an invariant could be checked and isn't, the work adds a check or records the gap.
- Removing or weakening a listed check is an architectural change and needs a decision record.

**Coverage**

| Value | Meaning |
|---|---|
| **Checked** | The main ways of violating the invariant are caught by a check that runs. |
| **Partial** | Some aspects are checked. The note says which aren't. |
| **Review only** | The invariant cannot reasonably be mechanized. Review is the check, and AGENTS.md lists what reviewers look for. |
| **Gap** | It could be checked and isn't yet. Gaps are candidates for later work. |

The first version of this map was compiled on 2026-12-23 from the existing tests. It names each test by its function. Find one with `grep -rn "fn NAME" crates`.

## Running the checks

| Check | Command | Where |
|---|---|---|
| Rust tests | `cargo test --workspace` | Smackstation, or any host that can link DuckDB (`DUCKDB_DOWNLOAD_LIB=1`, `LD_LIBRARY_PATH=target/debug/deps`). The Mac needs the library paths in the [desktop runbook](runbooks/desktop.md). |
| Desktop tests | `cd ui/desktop && npm test` | Any host with Node 22 or later. |
| Crate boundaries | `python3 scripts/check-crate-edges.py` | Any host with Cargo. |
| Documentation links | `python3 scripts/check-doc-links.py` | Anywhere. |
| MCP query suite | `tests/dataset-query/mcp_client.py` | A host with a built `grundyoke` and a published revision. See [tests/README.md](../tests/README.md). |
| Linked-query operator suite | `tests/dataset-query/linked_case.py GRUNDYOKE STATE` | A state with the prerequisites in its docstring. |

## Map

### I. Wallace and persistence

| Invariant | Coverage | Checks | Not covered |
|---|---|---|---|
| 01 Continuity independent of the model | Partial | `inspect_reports_receipts_references_and_the_recorded_state`, `unexpected_crash_recovers_interrupted_run_on_restart`, `a_prompt_without_a_thread_starts_one_and_later_prompts_join_it` (each run records its model) | Objectives, tasks, and discoveries are not yet represented outside the model. |
| 02 Wallace can reconstruct his working context | Partial | `list_filters_by_typed_status_and_actor`, `threads_hold_prompt_runs_and_change_only_between_runs`, desktop “directory and timeline follow cursors, restore failures and group by owner”, and the recorded preamble digest | `scripts/check-thread-memory.py` checks serialized replay and `reduced_only_history_forecasts_the_next_prompt` and `pressure_requires_a_committed_note_and_preserves_pointers` check bounded tiers. `catalogs_list_only_the_active_threads_saved_work` checks that a thread's catalogs, cursors and offsets hold only its own saved work, and `an_explicit_result_id_from_another_thread_is_usable` checks 0018 §4's explicit-ID exception apart from discovery. Model token overflow remains open. Global ID sequences and per-name saved-query versions still show that other work exists (see the [threads runbook](runbooks/components/threads.md#isolation)). |
| 03 Intentions are explicit | Gap | — | Objectives, planned actions, and blockers are not recorded as state. |

### II. Components and execution

| Invariant | Coverage | Checks | Not covered |
|---|---|---|---|
| 04 Capabilities are components, not services | Partial | `refuses_core_modules_and_unknown_capabilities`, `component_policy_requires_an_approved_release_and_known_actor` | The service path was removed (0016). The MCP suite and `virgil_csv-to-json` over MCP show components are the one mechanism. Service justification is checked in review. |
| 05 Components are independently useful and composable | Partial | `tests/vact-csv-to-json/mcp_client.py` drives a signed component through MCP alone | Composition across components is checked in review. |
| 06 Workflows emerge from work | Review only | — | Recipes do not exist yet. |
| 07 Deterministic work belongs outside the model | Partial | `shape_rules_reject_inconsistent_definitions`, `rows_are_checked_against_each_claim`, `policy_refuses_overwrite_and_unvalidated_definitions`, `same_seed_same_posterior_same_selections`, `reference_sequence_is_stable`, `a_linked_revision_is_every_row_with_its_reference_columns` | Whether new logic was put into a prompt instead of code is checked in review. |
| 08 Data does not travel through model context | Partial | `rows_bytes_time_and_storage_are_bounded`, `a_saved_result_keeps_every_row_in_order_and_reads_back`, `a_result_over_the_saved_bound_is_not_kept`, MCP suite "a saved result keeps every row as a Parquet artifact and returns only the first rows" | A model retyping values instead of passing IDs is visible in receipts but not detected automatically. |
| 25 Data is transient; tools are configurable | Partial | `scripts/test_smackstation.py` (launcher default and override), `a_profile_refuses_unknown_fields_and_flag_like_models` (configuration is explicit), `query_rows_and_timeouts_default_bound_and_refuse` and `publication_row_limits_default_bound_and_refuse` (omitted, explicit, invalid and over-limit values are recorded, never silently clamped) | Hard-coded datasets, columns, or step sequences are checked in review (0020's criteria). |
| 27 Components are built outside Grundyoke | Gap | — | No fitness check yet. The source-name check [0030](decisions/0030-source-capabilities-leave-grundyoke.md) asks for is not built, and the FEC and SEC built-ins remain until [plan 0024](plans/active/0024-source-capabilities-leave.md) moves them. Checked in review. |
| 28 Repeatable work is automated | Gap | — | Nothing checks that a closed plan has its Automation section ([0047](decisions/0047-repeatable-work-is-automated.md)). Plan [0046](plans/active/0046-watching-the-box.md) slice 8. |

### III. Human agency and transparency

| Invariant | Coverage | Checks | Not covered |
|---|---|---|---|
| 09 Operational work is observable | Checked | [CSV source suite](../tests/vact-csv-to-json/sources.py) (source mutation and attempt checks), `summary_snapshot_has_lineage_and_excludes_itself`, `every_capability_has_a_contract_with_its_attempt_reference`, `cancel_records_the_run_and_its_unfinished_attempts`, `lifecycle_auth_busy_multi_observer_disconnect_and_reconnect`, `threads_hold_prompt_runs_and_change_only_between_runs` (token counts per model reply), `a_review_holds_the_selection_whole_with_its_documentation` (an unreported count is not zero), MCP suite "the receipt records SQL, revision, coverage, and source digest" and "every out-of-revision statement is refused and recorded as denied" | — |
| 10 Humans are first-class participants | Review only | Desktop “edit only changed profile fields and labels with literal CLI arguments” and “remote thread selection, continuation and summary routes”. `catalogs_list_only_the_active_threads_saved_work` checks that operator catalogs stay global, with unthreaded work and per-thread view grouping. The human CLI and MCP paths call the same tools as Wallace (MCP suite) | — |
| 11 Humans can augment and revise Wallace's work | Partial | `notes_and_inputs_preserve_lineage_and_scope`, desktop note correction tests | Human corrections preserve history. Finding revision remains open. |
| 12 Revision does not destroy history | Checked | [CSV source suite](../tests/vact-csv-to-json/sources.py) (`migration_keeps_component_calls_and_legacy_key_ownership`), `publication_is_validated_idempotent_and_append_only`, `dataset_policy_allows_only_pinned_appends`, `links_pin_revisions_and_report_misses`, `objects_are_immutable`, `a_run_keeps_its_thread_and_thread_events_are_kept`, `migration_preserves_result_chain_and_triggers`, the `query_results` and `saved_queries` immutability triggers, `work_that_finishes_after_cancellation_records_nothing`, `a_retired_import_stays_readable_and_is_not_served` and `a_retired_service_call_stays_readable_and_is_not_served` (removed capabilities keep their receipts) | — |
| 13 Authority remains with the human | Checked | [CSV source suite](../tests/vact-csv-to-json/sources.py) (`colliding_tools_refuse_the_whole_listing`, staged denials, owner and trust changes), `component_policy_requires_an_approved_release_and_known_actor`, `query_policy_allows_only_published_sources_in_known_dialects`, `dataset_policy_allows_only_pinned_appends`, `input_handles_require_the_read_grant_and_stay_in_scope`, `refuses_non_loopback_bind_and_loose_token_permissions` | That thread changes are human-only is enforced because no MCP tool exists, not by a test. |

### IV. Evidence and knowledge

| Invariant | Coverage | Checks | Not covered |
|---|---|---|---|
| 14 Evidence, inference, and speculation stay distinguishable | Partial | `rows_are_checked_against_each_claim`, `documentation_is_parsed_from_retained_bytes`, `coverage_notes_state_prefix_samples` | Wallace's answer text is not checked. |
| 15 Findings are traceable | Partial | [CSV source suite](../tests/vact-csv-to-json/sources.py) (signed index and approval provenance), `summary_snapshot_has_lineage_and_excludes_itself`, `linked_case.py` lineage checks, MCP suite "a result saved from a result records its lineage", `artifacts_endpoint_serves_only_recorded_digests`, `a_linked_result_keeps_its_rows_order_and_unmatched_keys` | Claims in answers are not linked to receipts automatically. |
| 16 Operational failures are visible | Checked | [CSV source suite](../tests/vact-csv-to-json/sources.py) (tampering and partial sync), `fresh_directory_lists_no_threads_without_creating_state`, `threads_hold_prompt_runs_and_change_only_between_runs` (409 during a run), `explicit_cancellation_settles_and_admits_next_run`, `blocked_cancellation_settlement_keeps_admission_busy_until_recorded`, `stubborn_cancel_keeps_slot_occupied_until_sigkill_and_recovery`, `unexpected_crash_recovers_interrupted_run_on_restart`, `a_glob_matching_nothing_is_an_error`, `unsampleable_posteriors_are_errors`, desktop “a mutation whose reply was lost … is not sent again”, desktop "a failure surfaces the recorded error, the failed attempt, and the run ID", MCP suite timeout and memory-limit checks | `serve --inhibit-sleep-during-runs` ([0024](plans/backlog/0023-smackstation-power-policy.md)) has no automated test, because it needs logind. Its held, released and refused log lines were checked on Smackstation only. The 0025 idle policy's decision function is unit tested (`scripts/test_idle_suspend.py`), but its suspend and resume can only be checked live. |
| 26 Statistical claims carry their model | Gap | `unsampleable_posteriors_are_errors` (invalid `preference` posteriors are errors) | Proposed in [0026](decisions/0026-statistical-claims-carry-their-model.md). Recording priors, likelihood sources, independence assumptions and sample size with each statistical result is not implemented. Zero normalizing totals outside `preference` are not checked. |

### V. Development and maintainability

| Invariant | Coverage | Checks | Not covered |
|---|---|---|---|
| 17 Development exercises the user-facing path | Review only | AGENTS.md completion evidence; plan records' verification sections | — |
| 18 The developer understands the system | Review only | Runbooks with entry points, control flow, and failure modes | — |
| 19 Decisions are explicit and documented | Partial | `scripts/check-doc-links.py` (records and links resolve) | Whether a change needed a record is checked in review. |
| 20 Complexity is justified by demonstrated need | Review only | — | — |
| 21 Complete vertical slices | Review only | Plan records' completion evidence | — |
| 22 Clear ownership and boundaries | Checked | `scripts/check-crate-edges.py` compares `cargo metadata` with ARCHITECTURE.md §4 | State ownership (which crate writes which table) is checked in review. |
| 23 Amenable to removal | Review only | Each runbook's "Changing or removing it" section | — |
| 24 Architectural change begins as a decision | Review only | The decision index; CONTRIBUTING's threshold | — |

### Retained document retrieval

[0028](decisions/0028-retained-document-retrieval.md) is Accepted. The reader and signed extraction have [local workflow evidence](plans/active/0008-unstructured-retrieval.md#verification). Thread search has a unit test. OCR and desktop citation opening are later slices.

| Invariants | Checks and coverage | Still to verify |
|---|---|---|
| 04, 09, 12, 13, 15 | `input_handles_require_the_read_grant_and_stay_in_scope`, `artifacts_are_content_addressed_and_idempotent`, `artifacts_endpoint_serves_only_recorded_digests`. The [document workflow test](../tests/document-retrieval/mcp_case.py) checks signed source approval, deduplicated HTML text that cites two distinct originals, and physical PDF page citations. | Opening citations from a Wallace answer in the desktop. |
| 07, 08, 10, 13, 14, 16, 25 | `every_capability_has_a_contract_with_its_attempt_reference`, `document_contract_rejects_invalid_pages_and_spans`, `catalogs_list_only_the_active_threads_saved_work`, `search_ignores_case_and_stays_in_its_thread` (thread scope, offsets, scan limit, receipt). The workflow test checks Unicode offsets, invalid pages, read bounds, malformed documents and mismatched receipts. | Thread search over a real component extraction through MCP. |
| 17, 19–22, 24 | Both fitness scripts and the [completion evidence requirements](plans/README.md#completion-requires-evidence). CLI and MCP attempts are recorded in plan 0008. | Compare search and OCR measurements against host bounds. |

### Gaps found dogfooding

[Plan 0034](plans/active/0034-gaps-found-dogfooding.md) records the evidence.

| Invariants | Checks and coverage | Still to verify |
|---|---|---|
| 12, 13, 16 (whole-dataset approval) | `a_whole_import_waits_for_the_operator_and_then_publishes`, `an_unattended_run_stays_within_its_budget` | A real model, the desktop card in Electron, and the server routes. |
| 14, 25 (table views) | `a_table_takes_more_rows_and_view_errors_name_the_columns`, desktop `table.test.cjs` | Electron. |
| 08, 09, 12, 16 (shortening in a long run) | `a_long_result_keeps_its_ids_counts_and_coverage`, `only_the_results_the_caller_shortens_are_replaced`, `the_request_is_restated_and_bounded`, `one_attempts_whole_output_is_read_in_parts` | Whether a real model reads a shortened result back when it needs to. |

### Further sections of INVARIANTS.md

| Invariant | Coverage | Checks | Not covered |
|---|---|---|---|
| Component primacy and service justification | Review only | — | Each service's justification is reviewed against the list in INVARIANTS.md. |
| Logical vs operational boundaries | Partial | `scripts/check-crate-edges.py` (logical boundaries) | The process count is checked in review. |
| Recipe and policy persistence | Partial | Policies: digests are recorded with every attempt (`policies` table), and the policy tests above | Recipes do not exist yet. |
