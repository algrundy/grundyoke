# 0028 — Retained document retrieval and citations

- Status: **Accepted** by the lead on 2026-12-30. Slices 1 and 2 were directed and built before acceptance.
- Date: 2026-12-26; search amended 2026-12-30 at the lead's direction
- Decided by: the human lead, 2026-12-30. On 2026-12-26 the lead directed implementation of slices 1 and 2 under 0022 and 0016, with webpages first and reuse of Vextract's extraction work.
- Work item: [plan 0008](../plans/active/0008-unstructured-retrieval.md)
- Subsystems: `cpm`, `sact`, `crules`, signed extraction components, and the desktop citation viewer
- Invariants: 04, 07, 08, 09, 10, 12–17, 19–22, 24, 25
- Builds on: [0008](0038-datasets-queries-and-results.md), [0012](0037-capabilities-and-sources.md), [0016](0037-capabilities-and-sources.md), [0018](0018-thread-centric-analytics.md), [0020](../plans/completed/0020-transient-data-configurable-tools.md), and [0022](0037-capabilities-and-sources.md)

## Context

Give Wallace a retained webpage or PDF, ask a question about it, and reopen the original artifact from the citation. An operator can already retain a file with `artifact add` and fetch its bytes by digest with `artifact get`. A signed component call already records its exact release and input and output digests. Wallace needs a bounded way to read extracted text and cite the extraction that ties it back to the original.

[0016](0037-capabilities-and-sources.md) retired the old Vextract route. [0022](0037-capabilities-and-sources.md) already covers distribution and approval of its replacement. This record takes the document-specific design from plan 0008 and uses the existing component and receipt contracts as its starting point.

## Decision

### 1. One versioned text format

Use a UTF-8 JSON output contract named `document-text-v1`. Each document has `version: 1` and an ordered `pages` array. Each page has a one-based `page` number, `text`, and `status` of `text` or `no_text`. A webpage is one logical page. For a PDF these are physical page numbers. A `no_text` page has empty text and remains in the output. A page the extractor could not process fails the attempt with the page number.

Text ranges are zero-based, half-open Unicode scalar offsets in the stored page text. The host and clients use those offsets without normalizing the text on read. OCR uses the same pages and supplies `spans` with `start`, `end`, `bbox` and `confidence`. The box is normalized to the displayed page, with the origin at its top left. Confidence records the engine's score on a 0–1 scale, along with the engine release in the attempt receipt. The born-digital extractor can omit geometry. CPM validates the document contract and page layout before recording successful extraction. The PDF bytes stay in the current content-addressed store.

### 2. Use component receipts as the derivation link

CPM resolves a citation through a completed extraction attempt. `component_calls` pins the source digest and exact component release. `component_outputs` pins the extracted text digest and contract. A document citation carries `extraction_attempt_id`, `text_digest`, `source_digest`, `page`, `start` and `end`. The caller supplies the attempt ID to reopen a citation. Identical text bytes can come from several PDFs, so the output digest alone cannot identify its source. Re-extracting a document records another attempt and leaves old citations resolvable.

### 3. Read by reference and search within the thread

- `artifact_read {digest, page, offset, length, extraction_attempt_id?}` returns a bounded window of `document-text-v1` page text and its actual range, including the next offset when there is more to read. A supplied attempt must have emitted the named digest under that contract, and the result then includes the source citation. Without an attempt, an explicitly named artifact can be read if it validates as `document-text-v1`, with no original-document citation. This lets the first slice use a retained text fixture before the PDF component exists. Raw PDFs and invalid payloads fail visibly. Explicit references follow the existing local artifact access model, subject to the recorded `read_source` policy decision.
- `artifact_search {query, regex?, limit?, thread?}` searches completed document outputs in one thread. CPM resolves Wallace's scope from the run; an operator names the thread. **Matching ignores case.** `query` is literal text in which a space matches any run of whitespace, because extracted text wraps where the source did. With `regex: true` it is a Rust regular expression, where `^` and `$` match at line ends. Matching runs in time linear in the text, and the compiled pattern is size-bounded. Hits are ordered by extraction attempt, physical page, and offset, and each carries a bounded snippet and a `text_location`. `has_more` says when the limit cut hits off, and `coverage` counts the documents, pages, and pages without text that were searched. Repeating an extraction of the same source adds no hits; different sources with identical text each cite their own. The receipt records the query, the thread, the input extraction attempts, and the effective limits; the input list stays out of the tool response. A thread over the scan limit (500 documents or 64 MiB of text) fails without being searched. An out-of-thread document supplied by exact reference remains usable for a direct read and stays outside search discovery.

Search scans retained text under the recorded `read_source` policy. Measure a representative collection and add an index under a follow-up decision if scan latency or ranked retrieval warrants it. Search hits point to immutable text and source bytes.

### 4. Extract in a signed component and measure OCR in the same host

Publish a document-text extractor under the existing `derive_artifact` contract and approve it through a 0022 capability source. Start with retained UTF-8 HTML. Sact's Vextract reader validated UTF-8, used Xberg to extract normalized text, and kept offsets relative to that text. Reuse its underlying HTML parser and its invoice fixture. Static HTML becomes one logical page with offsets into the extracted text. PDF text-layer extraction follows the same input-digest and output contract, using Vextract's physical page numbering without its Poppler subprocess. The caller retains the source bytes before invoking the component.

For OCR, measure a scanned page under the current component limits, including memory, wall time, output size, and transcription accuracy against known text. If the engine fits, use a signed component with the same output contract. A local daemon and any new host capability would need their own proposal under 0016 and 0022.

## Alternatives

- A new derivation table or generalizing `table_links` would duplicate the input-to-output record that CPM already commits for every component call. `table_links` continues to pin dataset revisions.
- DuckDB full-text search and Tantivy are candidates once measurements or search requirements justify an index. The current analytical sandbox disables extension autoloading and locks configuration. DuckDB FTS would need a verified loading and index-build path. Tantivy would add a dependency and an index to rebuild and maintain.
- State-wide discovery would expose other investigations' documents in search. Thread scope follows 0018's discovery boundary and preserves direct use of explicit references.

## Consequences and verification

Build the bounded reader first. Through `grundyoke call`, read a retained text fixture with non-ASCII characters and inspect its attempt. Then discover the signed component through MCP and reopen an extracted HTML passage by attempt and digest. Demonstrate that two HTML sources with identical extracted text still resolve to their own sources. For PDF, verify that reopening a passage resolves to the correct physical page. Search two threads with distinct fixtures and verify that search includes only the selected thread's extractions. Exercise invalid pages, malformed outputs, and exhausted search limits. Record the attempt and thread IDs in plan 0008. The final workflow runs through Wallace and opens the cited source from the desktop.

See [plan 0008](../plans/active/0008-unstructured-retrieval.md#verification) for CLI and MCP evidence covering the reader and signed extraction. The [invariant check map](../invariant-checks.md#retained-document-retrieval) tracks the remaining gaps.
