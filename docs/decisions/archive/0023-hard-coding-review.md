# 0023 — Hard-coding review under 0020: retire `fec_import`, configure ceilings, describe FEC datasets as data

- Status: **Proposed**
- Date: 2026-12-23
- Decided by: pending, except §1 (retire `fec_import`), accepted on 2026-12-27 through [0030](../0030-source-capabilities-leave-grundyoke.md) §5. 0030 also replaces §3. §2 (ceilings) is still open. The review was directed by the human lead through [plan 0019](../../plans/completed/0019-gemini-handoff.md), task 4. The plan requires a Proposed record before any new configuration contract or change of authority. The preamble change it also directed is already done (plan 0019, "Task 4 evidence") and is not part of this record.
- Subsystems: `sact` (tool contracts), `cpm::local`, `cruntime::fec`, `cruntime::analytical`, `components/fec-indiv`, CLI, `crules` (unchanged)
- Invariants: 08, 12, 13, 16, 17, 23, 25
- Builds on: [0002](0002-fec-indiv-slice.md), [0005](0005-table-definitions-and-dataset-revisions.md), [0008](0008-dataset-queries-and-capability-contracts.md), [0009](0009-saved-results-and-query-executors.md), [0020](../../plans/completed/0020-transient-data-configurable-tools.md)

## Context

[0020](../../plans/completed/0020-transient-data-configurable-tools.md) listed existing hard-coding to review under invariant 25. [Plan 0019's inventory](../../plans/completed/0019-gemini-handoff.md#task-4-inventory) records each item: file and symbol, current behavior, owner, and whether it is a safeguard, an operator choice, or a decision Wallace can make. Three findings change an MCP contract or add configuration, so CONTRIBUTING's threshold applies:

1. **`fec_import`** loads the 21 INDIV fields into a fixed SQLite table, `fec_indiv`, through a WASM normalizer (`components/fec-indiv`). No tool reads that table. `fec_publish_table` covers the same ground generically: a definition checked against the retained documentation, typed DuckDB storage, append-only revisions, and stated coverage. `fec_import` is also the last tool that takes a silent sample: without `max_rows` it keeps the first 1000 rows (`DEFAULT_SAMPLE_ROWS`).
   - **Consumers:** the `Capability::Import` arm in `cpm::local`; `cruntime::fec::import`; the CLI's `--component` flag and `Coordinator::open`'s component path; a desktop test fixture that uses the tool name as text; a run-inspection test that uses the name as text.
   - **Retained state:** the `fec_imports` and `fec_indiv` tables, and the `fec_import` attempts in `attempts`.
2. **Ceilings held as code constants.** Examples: `sact::query`'s maximum response rows, timeout, statement bytes and saved-result bounds; `cruntime::analytical::query`'s 1 GB memory, 4 threads and 32 KiB response; and the 100,000-row publication sample ceiling (`MAX_SAMPLE_ROWS`).
   - They protect the host and keep data out of the model's context (08), so they stay enforced.
   - Their values are deployment choices: a large host can afford more memory or a longer timeout, and a small one less.
   - Every query receipt already records the limits it ran under.
3. **FEC datasets are an enum.** `sact::Dataset` has two variants. `cruntime::fec::archive::spec` maps each one to an archive prefix, a member name, a description page and a header file. Supporting another FEC bulk file (for example `pas2`) means editing `sact` and `cruntime`.

What already meets 0020 and stays as it is:

- **Full-import consent.** It is a safeguard (13): a full publication needs the operator's grant, and the policy decides it.
- **Coverage disclosures and parser guards.**
- **`fec_publish_table`'s refusal of an omitted coverage.**
- **Documented defaults** for response rows, profile rows, join and page sizes. They are Wallace's to override, and the schema advertises them.
- **The FEC bulk host and the download and response bounds** in `cruntime::fec` and `cruntime::sec`. They are an allowlist and bounds (08, 13).
- **The word "cycle"** in catalog keys and the preamble. It names CPM's revision scope. Renaming it would change the catalog contract for no reader's benefit, so it is left as is.

## Decision

### 1. Retire `fec_import`

- **Remove:**
  - the `fec_import` tool (`Capability::Import`, `ImportArgs`, `ImportReceipt`, `DEFAULT_SAMPLE_ROWS`);
  - `cruntime::fec::import`;
  - the `components/fec-indiv` workspace member;
  - the CLI's `--component` flag and `Coordinator::open`'s component path.
- **Keep, readable:**
  - the `fec_imports` and `fec_indiv` tables, which are never dropped or migrated;
  - old `fec_import` attempts, which `run_inspect` and `grundyoke inspect` read as recorded (12).
- **Afterwards,** publication is `fec_publish_table` alone, and no tool takes a sample without being asked.

### 2. Ceilings become operator configuration, defaulting to today's values

- **Where it lives.** A `limits` section of the host configuration the CLI already builds (`HostConfig`, which today holds execution slots, the compiled cache and maximum input). It is set by CLI flags or a configuration file at startup.
- **What it holds.** The ceilings listed above:
  - maximum response rows and bytes;
  - maximum timeout;
  - maximum statement bytes;
  - saved-result rows and bytes;
  - query memory and threads;
  - the publication sample ceiling;
  - the profile row ceiling.
- **Outside Wallace's reach.** It is configuration, not a tool argument or a profile field that a thread can change (13).
- **Visible.** Admission reads the configured values, and every receipt records them as it does today. The tool schemas advertise them: `tools/list` descriptions say "maximum N" from configuration, not from a constant.
- **Defaults stay code.** The documented defaults (100 rows, 30 s, 10 preview rows) stay documented defaults. Each is clamped to the configured ceiling, and a default above a lowered ceiling is an error at startup, not a silent change.
- **A floor stays code.** No ceiling can be raised past the bound that keeps a response readable by a small model (32 KiB stays the maximum response size unless a later record changes it). This keeps 08 from becoming a configuration choice.

### 3. FEC datasets as data in the FEC tooling

- **The data.** `cruntime::fec` holds a table of dataset specs: name, archive prefix, member, description page, header file. The `sact` schema takes the dataset as a string and advertises the names from that table as its `enum`.
- **Adding a dataset** means adding a row, not changing a match. An unknown name is refused, and the refusal lists the known ones.

**For the lead to choose:** where the table lives:

- **(a) A data file compiled into `cruntime::fec`.** Recommended: it is reviewable, and it can't be changed at run time.
- **(b) An operator configuration file.**
- **(c) Inferred at run time** from the FEC bulk catalog page that `fec_search` already parses. That is fully inferred, but it depends on the page's layout, which would then decide what the tools accept.

## Alternatives

- **Keep `fec_import` as a demonstration.** It costs a WASM component, a CLI flag and a second write path, and it has no reader. A model that ignores its description can still use it to answer questions.
- **Retire `fec_import` but drop its tables.** Rejected: history must stay readable (12).
- **Make ceilings profile fields.** Rejected: profiles are per thread. Ceilings protect the host, which threads share, and every thread would have to repeat them.
- **Remove ceilings and rely on the 1 GB memory limit.** Rejected: the bounds keep data out of the model's context (08), which is a separate concern from host memory.
- **Make defaults configurable too.** Not proposed: a default is a convenience Wallace can override per call, and making it configuration would only add settings.
- **Rename "cycle" to "scope" in catalog output.** Deferred: it is a contract change with no current reader asking for it.

## Consequences

- **Fewer tools and fewer paths.** One publication path, and no silent sample.
- **Ceilings change without a build,** and receipts keep recording what each query ran under. Tests must cover a lowered and a raised ceiling, and the startup error for an inconsistent default.
- **A new FEC bulk file** becomes a reviewed data change.
- **Follow-up work,** once accepted:
  - remove `fec_import` and verify that an old `fec_import` receipt still opens through `run_inspect`;
  - add the `limits` configuration with tests for omitted, explicit, invalid and over-limit values under a non-default ceiling (extending `query_rows_and_timeouts_default_bound_and_refuse` and `publication_row_limits_default_bound_and_refuse`);
  - move the FEC dataset specs to data.
- **Open:** whether Wallace's 40-turn bound (`wallace::MAX_TURNS`) belongs in a profile, since temperament and budget are already per thread.
- **Checks:** invariant 25's row in the [check map](../../invariant-checks.md) cites the two bounds tests. Invariant 12 gains the `run_inspect` check on an old `fec_import` receipt when the removal lands.
