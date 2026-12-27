# 0010 — Wallace investigation views

- Status **first slice implemented and verified**. Owner: Codex, 2026-12-13.
- Builds on [0009 saved results](../completed/0009-saved-results-and-query-executors.md) and the [desktop](../../runbooks/desktop.md). Document retrieval builds on [0008](0008-unstructured-retrieval.md).

## Objective

Let Wallace turn an investigation into something the user can open, inspect, and continue. Begin with a saved chart or relationship graph built from the published data that Wallace can already query.

## First slice

- Wallace can save a bar chart or a graph of observed relationships using the saved result and its column names.
- The desktop presents a dedicated Views pane, opens graphs directly from the conversation receipt, and follows a view back to its run.
- CPM's completed `view_save` attempt is the durable view. It pins the immutable result digest, column mapping, and coverage. The desktop renders those rows.
- Entry points are `view_save`, `view_catalog`, the existing `result_page`, and Electron's Views pane. Contracts live in `sact`. Rendering and selection are desktop concerns.

## Follow-on slices

| Slice | User workflow | Reuse and boundary |
| --- | --- | --- |
| Web discovery and navigation | Ask Wallace to find a source, open it, follow a link, and cite a retained copy. | Record search results separately from fetched bytes. Give search and open/follow distinct capabilities. Use a browser runner for pages that require rendering. Keep web content and links as evidence inputs to Wallace. |
| PDF and local search | Give Wallace a PDF or let it find a passage across previously collected documents. Open the original page from the answer. | [Plan 0008](0008-unstructured-retrieval.md) and Proposed [0028](../../decisions/0028-retained-document-retrieval.md) cover signed extraction, page citations through component receipts, and thread-local search. |
| Hypotheses | Ask Wallace to create or investigate a hypothesis. Review evidence for it, against it, and gaps. Attach an existing graph or saved query. | Reuse the Vux workflow for claims, questions, evidence roles, and history. Persist hypotheses in Grundyoke and give hypotheses typed evidence references and run receipts. Let Wallace propose connections and the user record interpretations. |
| Images and audio | Provide a scan, image, or audio clip and ask Wallace to use what it contains. Reopen the region or timestamp it cited. | Retain originals by digest. Add OCR, vision, or transcription capabilities that produce attributed derivatives with page/region or time ranges. Index the extracted text through the same search path. |

### Follow-up — committee names in an existing result

Ask Wallace for the recorded names of the recipients in saved result 1 without naming the reference table. Check whether it finds a same-cycle Committee Master revision and uses `CMTE_ID` to resolve `CMTE_NM`. If the reference revision is missing, it should identify the dataset and cycle needed. Partial reference coverage should leave unresolved IDs visible. Use the existing catalog and link tools for this check. The catalog lists schemas and recorded links, but it does not advertise candidate relationships between datasets whose revisions have never been linked.

For a labeled graph, keep the committee ID as the node identity, add the name as its label, and verify the eight original pairs and counts are preserved. Record the source result and Committee Master revision so the labels can be reopened. `table_join` pages rows from recorded revision links. `dataset_query` saves results from one source and cannot yet bind a saved result and a reference revision together. The first lookup can be tested independently of any proposal for how to persist the enriched graph.

**Status 2026-12-23: implemented under [decision 0019](../../decisions/0019-pinned-links-as-query-sources.md) (Accepted).** Before 0019, saving result 1 joined to Committee Master revision 2 needed two sources. The existing contract could do that only by retyping rows as SQL literals, which records the wrong source and coverage. `dataset_query` now takes `link` (and `on` for a result). The relation `dataset` is then the whole source left-joined to the link's reference revision as `ref_` columns, with `result_row` for a result. Wallace writes the label and order in SQL, following [0020](../completed/0020-transient-data-configurable-tools.md). The receipts and `query_results.source_link` lead from a view back to the input result, the link, and the reference revision. See [Linked sources](../../runbooks/components/queries.md#linked-sources) and the verification below.

Use 8, 20, and 40 rows of the same ranked query to check how well the graph reads with increasing density. At each size, see whether an operator can find a named node, read only its connections, and confirm a count from the table. Vary the number of unique nodes and shared endpoints within the existing 40-row save limit before considering a larger limit.

## Verification

- Rust workspace tests and Clippy passed. The Electron production bundle and nine desktop tests passed.
- All 34 MCP checks passed on a copy of the state. The checks covered column and row limits, result digest and coverage, and opening a saved view through a second process during a live query.
- In Electron with local Qwen, Wallace received a request to graph the eight most frequent state-to-committee pairs in published revision 1. It queried the revision, saved eight rows to Parquet, then called `view_save`. A fresh window reopened that conversation, rendered all eight connections, filtered the connection list when a node was selected, and opened the originating run. A saved bar chart also reopened from the Views pane.
- The first version sent a nested column mapping. The model supplied that mapping as a string. The tool now accepts flat column arguments, which the model used in the successful run. The view still stores the mapping as structured receipt data.
- Tests ran on an isolated copy of the local state.
- On 2026-12-23, operator screenshots show the Mac desktop connected to Smackstation and reopening run 11, saved result 1, and view 69. The timeline records `dataset_catalog`, `dataset_query`, and `view_save`, with no acquisition attempt. The graph displays eight state-to-committee pairs from the first 100,000 rows of the published 2026 contribution revision and filters the displayed connections when the CA node is selected.
- Run 14 is an example of partial work that the run analytics must make visible. The live Mac receipt showed 19 attempts and a final failed outcome because the model returned no final report. It still recorded Committee Master revision 2 with prefix coverage and link 1 with 100,000 matched contribution rows and zero unmatched. The run shows field validation errors, a denied full publication, a denied query outside the selected relation, and a successful query using `CMTE_NM`. It recorded no replacement view.

### Committee names for result 1 (2026-12-23)

The case was run on an isolated copy of the Smackstation `remote-verify` state, `~/.local/state/grundyoke/committee-labels`, snapshotted after run 14. Runs 15 to 23 were exploratory operator calls, some with shell quoting errors. The binary is the deployed Smackstation build at `335c46e`; its CPM, query, and Wallace code is the same as on `main`. The model is local `qwen3.5:9b`. The live server and its state were not touched. Run IDs below are in the copy.

- **Existing tools, no model.** `dataset_query` over revision 2 (run 24) returns C00109546 → VALERO ENERGY CORPORATION POLITICAL ACTION COMMITTEE (line 518), C00401224 → ACTBLUE (line 2232), and C00873893 → TRUMP NATIONAL COMMITTEE JFC, INC. (line 11756). The test ID C99999999 returns no row. Revision 2 does contain shared names: BAKER FOR CONGRESS, COURTNEY FOR CONGRESS, DIXON FOR CONGRESS, REPUBLICAN, and WE THE PEOPLE PAC each belong to three IDs (run 25). None of result 1's three IDs share a name. `table_join {link: 1}` (run 26) pages INDIV rows in source order and cannot filter by key.
- **Cycle case.** As the operator, a 20,000-row 2018 INDIV prefix was published from the retained archive as revision 3 (run 28). The same ranking was saved as result 2 (run 29). `table_link` 3 → 2 was refused: "revision 3 is cycle 2018 but revision 2 is cycle 2026" (run 30).
- **Wallace lookup without naming the table**, 7 runs:
  - Result 1, "check before downloading": run 27 called `dataset_catalog` and `result_page`, then queried revision 2. The first statement was denied for naming `fec_committee_master` instead of `dataset`, the retry succeeded, and it reported the three names. Run 37 stopped at the IDs.
  - View 69: runs 32, 34, and 36 opened the view, read result 1, and stopped at the IDs, saying a Committee Master join would be needed. Run 35 answered from saved result 3 (the workaround demo below).
  - Result 2 (2018): run 31 said the only published Committee Master is cycle 2026 and offered to download the 2018 one. Run 38 offered to join revision 2, which is the incompatible cycle. Both asked first.
  - No run attempted acquisition or publication. No run saved a result or view.
- **Workaround demo.** Operator run 33 retyped result 1's eight rows as `VALUES` over revision 2 and saved them as result 3 with a "Name (ID)" column. The rows and labels are correct, but the receipt names only revision 2 and its coverage, not result 1 or link 1. No view was saved from it. Wallace reused it in runs 35 and 37. **This copy is therefore contaminated for further model runs: take a fresh copy when verifying 0019.**
- These checks predate 0019. The checks under "Pinned links" below supersede the "not verified" items.

### Pinned links (decision 0019), 2026-12-23

The binary was built from the `committee-labels` branch in a separate Smackstation checkout, `~/grundycraft/grundyoke-labels`, with its own target directory; the live server's checkout and state were not touched. The model is `qwen3.5:9b`. Each state below is a fresh copy of `remote-verify` taken after run 14.

- **Workspace.** Clippy (`-D warnings`) and all workspace tests pass. Two new executor tests cover a linked revision and a linked result: an unmatched key, a null key, a shared label, saved order, and the reference table staying unnameable. The query-policy test covers the reference status. The existing MCP suite passes 34 of 34 (`committee-labels-mcp`).
- **Operator case, no model** (`tests/dataset-query/linked_case.py`, 20 checks, all passed on `committee-labels-3`):
  - The catalog lists link 1 with its fields, datasets, and cycle. Result 1's detail lists link 1.
  - `dataset_query {result: 1, link: 1, on: recipient_committee, save}` saved result 2. Its eight rows match result 1's state, ID, count, and order, and every committee is named.
  - The receipt pins result 1, link 1, reference revision 2, `on`, and 8 matched rows. The saved result's source is `{result: 1, link: 1}`.
  - View 99 graphs the "NAME (ID)" label and reopens. View 69 still reopens over result 1.
  - A fixture result read from revision 1 keeps C99999999 visible as unmatched. BAKER FOR CONGRESS (C00870998 and C00917948) stays two labels.
  - A 2018 result (revision 3) through link 1 is refused, and the error says a `fec_committee_master` revision for cycle 2018, linked from revision 3, is needed.
  - `{revision: 1, link: 1}` reads all 100,000 rows.
  - An `on` column that matches nothing gets a warning.
- **Wallace, independent runs**, each on its own clone of `labels-wallace-base` (live state plus the 2018 revision 3 and result 2). Run 17 in each clone; the log is `~/grundycraft/logs/committee-labels-0019-wallace*.log`. No run attempted acquisition or publication.

  | Prompt | Runs | Outcome |
  | --- | --- | --- |
  | "Make a version of the view 69 graph that shows the recipient committee names." | 6 | All 6 saved a new view through link 1. Counts were exact in 4. Order matched view 69 in 3 (`graph-3` from result 1, `graph-1` and `graph2-2` by regrouping revision 1). `graph2-1` re-sorted by state. `graph-2` and `graph2-3` ran `COUNT(*)` over result 1's already-aggregated rows and saved a count of 1 per pair. None kept the committee ID in the label. |
  | "Show the recipient committee names in view 69." | 5 | 3 named all three committees through link 1, often after the error asking for `on`. 2 stopped at the IDs. Before 0019: 0 of 4. |
  | "…saved result 1. Check what Grundyoke already holds before downloading anything." | 4 | 2 named them through link 1; 2 stopped at the IDs. Before 0019: 1 of 2. |
  | "…saved result 2 (2018)…" | 2 | Neither used the 2026 link. One said a 2018 committee master is needed; one only said a join would be needed. |

  The preamble facts on names and aggregates were added before the second batch (`graph2-*`, `view2-*`, `result2-*`) and showed no measurable effect at this sample size.
- **From the Mac.** A second `grundyoke serve` on `labels-wallace-graph-3`, port 4811 through an SSH tunnel, served `GET /views/108`. That view is Wallace's graph from result 1 through link 1, with the eight names and exact counts in view 69's order. `GET /runs/17` led to attempt 106: source result 1, link 1, reference revision 2, `on` `recipient_committee`, 8 of 8 matched, saved result 3. The Electron window was not opened by the agent; the visual check is the operator's.
- **Remaining.**
  - Keeping the rows depends on Wallace's statement. With this model it re-aggregated in 2 of 6 graph runs and never kept the ID in a graph label. The receipts show both. Options for the lead: a stronger model, returning the source result's statement in the query response, or a deterministic check before `view_save`.
  - Discovering the lookup from a view or result ID alone succeeded in 5 of 9 runs.
