# 0010 — Wallace investigation views

- Status **first slice implemented and verified**. Owner: Codex, 2026-12-13.
- Builds on [0009 saved results](0009-saved-results-and-query-executors.md) and the [desktop](../../docs/desktop.md). Document retrieval builds on [0008](../backlog/0008-unstructured-retrieval.md).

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
| PDF and local search | Give Wallace a PDF or let it find a passage across previously collected documents. Open the original page from the answer. | Use the existing artifact store and Sact Vextract text-layer PDF path, with page locators. Evaluate reusing Valle's page-level Tantivy index behind a Grundyoke search capability. |
| Hypotheses | Ask Wallace to create or investigate a hypothesis. Review evidence for it, against it, and gaps. Attach an existing graph or saved query. | Reuse the Vux workflow for claims, questions, evidence roles, and history. Persist hypotheses in Grundyoke and give hypotheses typed evidence references and run receipts. Let Wallace propose connections and the user record interpretations. |
| Images and audio | Provide a scan, image, or audio clip and ask Wallace to use what it contains. Reopen the region or timestamp it cited. | Retain originals by digest. Add OCR, vision, or transcription capabilities that produce attributed derivatives with page/region or time ranges. Index the extracted text through the same search path. |

### Follow-up — committee names in an existing result

Ask Wallace for the recorded names of the recipients in saved result 1 without naming the reference table. Check whether it finds a same-cycle Committee Master revision and uses `CMTE_ID` to resolve `CMTE_NM`. If the reference revision is missing, it should identify the dataset and cycle needed. Partial reference coverage should leave unresolved IDs visible. Use the existing catalog and link tools for this check. The catalog lists schemas and recorded links, but it does not advertise candidate relationships between datasets whose revisions have never been linked.

For a labeled graph, keep the committee ID as the node identity, add the name as its label, and verify the eight original pairs and counts are preserved. Record the source result and Committee Master revision so the labels can be reopened. `table_join` pages rows from recorded revision links. `dataset_query` saves results from one source and cannot yet bind a saved result and a reference revision together. The first lookup can be tested independently of any proposal for how to persist the enriched graph.

Use 8, 20, and 40 rows of the same ranked query to check how well the graph reads with increasing density. At each size, see whether an operator can find a named node, read only its connections, and confirm a count from the table. Vary the number of unique nodes and shared endpoints within the existing 40-row save limit before considering a larger limit.

## Verification

- Rust workspace tests and Clippy passed. The Electron production bundle and nine desktop tests passed.
- All 34 MCP checks passed on a copy of the state. The checks covered column and row limits, result digest and coverage, and opening a saved view through a second process during a live query.
- In Electron with local Qwen, Wallace received a request to graph the eight most frequent state-to-committee pairs in published revision 1. It queried the revision, saved eight rows to Parquet, then called `view_save`. A fresh window reopened that conversation, rendered all eight connections, filtered the connection list when a node was selected, and opened the originating run. A saved bar chart also reopened from the Views pane.
- The first version sent a nested column mapping. The model supplied that mapping as a string. The tool now accepts flat column arguments, which the model used in the successful run. The view still stores the mapping as structured receipt data.
- Tests ran on an isolated copy of the local state.
- On 2026-12-23, operator screenshots show the Mac desktop connected to Smackstation and reopening run 11, saved result 1, and view 69. The timeline records `dataset_catalog`, `dataset_query`, and `view_save`, with no acquisition attempt. The graph displays eight state-to-committee pairs from the first 100,000 rows of the published 2026 contribution revision and filters the displayed connections when the CA node is selected.
- Run 14 is an example of partial work that the run analytics must make visible. The live Mac receipt showed 19 attempts and a final failed outcome because the model returned no final report. It still recorded Committee Master revision 2 with prefix coverage and link 1 with 100,000 matched contribution rows and zero unmatched. The run shows field validation errors, a denied full publication, a denied query outside the selected relation, and a successful query using `CMTE_NM`. It recorded no replacement view.
