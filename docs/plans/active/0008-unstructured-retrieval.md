# 0008 — Documents: retrieve, OCR, extract and search

- Status: **active, starting 2026-12-24.** Moved from the backlog on 2026-12-23 at the lead's direction ("we are at a spot where we are suited to expand capability; focus on search, OCR, extraction"). First proposed 2026-12-13 as the follow-on to [0007](../completed/0007-query-and-run-inspection.md).
- Owner: development agent (Claude), with the human lead reviewing each decision gate.
- Decisions: implements a new record still to be written (**slice 0** below). Builds on [0008](../../decisions/0008-dataset-queries-and-capability-contracts.md) (capability contracts), [0012](../../decisions/0012-capability-contract-in-grundyoke.md) (one component contract), [0016](../../decisions/0016-retire-external-sact-services.md) (components only; a service is a daemon with a component as its routine, under its own record) and [0020](../completed/0020-transient-data-configurable-tools.md) (configurable tools). [0022](../../decisions/0022-capability-sources-component-only.md) helps once several extractors exist but does not block this plan: `grundyoke register` already admits one signed release at a time.
- Rejected and removed, not to be reintroduced: the external Sact service path (the original version of this plan routed extraction through it), building from Git, a central registry service.

## Objective

A human or Wallace gives Grundyoke a document (PDF, HTML, a scan) or points at documents already retained, and gets answers that cite the exact page and span in the retained bytes. Every step is a recorded attempt, as `dataset_query` answers over tables are today.

## The pipeline

```
retained bytes ──extract──▶ text with page locators ──index──▶ search hits ──▶ answer cites page + span
       │                         ▲
       └──OCR (no text layer)────┘
```

Every arrow is a capability with a contract, a policy effect and a receipt. Each derived artifact is retained by digest, with a **derivation link** back to its input, so a search hit leads to the original page.

## Slices, in order

### Slice 0 — Proposed decision record (stop for review)

New tool shapes, a derivation-link table and a search index cross the decision threshold ([CONTRIBUTING](../../../CONTRIBUTING.md)). The record answers:

1. **Text format.** One `document-text-v1` JSON shape for every extractor and for OCR: pages, spans with character offsets, and for OCR a bounding box and confidence per span.
2. **Derivation links.** A new CPM table (input digest, output digest, release, attempt), or a generalization of `table_links`. Recommendation: a new table, since `table_links` joins revisions, not artifacts.
3. **Search index.** DuckDB full-text search over a derived table in the analytical sandbox (recommended: no new dependency, results can be saved like any query), or Tantivy (better ranking, a new dependency and storage format).
4. **Search scope.** Everything retained in the thread, or only the digests named in the call. Recommendation: the thread, following 0018 §4's isolation.
5. **Where OCR runs.** Inside a component if it fits the host limits (see slice 4). Otherwise a local daemon driven by a component, following the lead's note on 0016.
6. **Tool names and shapes:** `artifact_read`, `artifact_search`, and the extractors as component tools (`vact_pdf_text`, …).

### Slice 1 — Read a retained artifact (built-in)

`artifact_read {digest, page?, offset, length}` returns a bounded text window with its media type, never raw binary into the model. Effect `read_source`. Gives Wallace a way to quote what it cites.

### Slice 2 — PDF text-layer extraction (signed component)

A Vact function `pdf-text` in pure Rust (for example `lopdf`, compiled to `wasm32`) that turns a PDF into `document-text-v1`. It uses the same derive-artifact shape as `csv-to-json`. It is published with `grundyctl` and registered with `grundyoke register`. The derivation link is recorded. This replaces the retired Vextract service for born-digital PDFs.

- Host limits it must fit: 64 MiB memory, 30 s, 8 MiB output (`cruntime::vact::DEFAULT_LIMITS`); release objects up to 64 MiB.
- Regression documents: a generated one-page PDF with known text, and one real public filing (C.H. Robinson's 10-K, already used by the SEC work).

### Slice 3 — Search

`artifact_search {query, limit}` over the thread's extracted text. Each hit returns a snippet, the text artifact's digest and page/span, and the source document's digest through the derivation link. A new `text_location` reference kind lets `run_inspect` show hits with no special case.

### Slice 4 — OCR for scans without a text layer

1. **Measure first:** build a pure-Rust OCR engine (for example `ocrs` with `rten`) for `wasm32` and run one scanned page under the host limits. Record memory, time and accuracy.
2. If it fits, ship it as a component like slice 2. If not, write the daemon-plus-component record (GPU on Smackstation) before building anything.

Output is the same `document-text-v1`, so search covers OCR text unchanged.

### Slice 5 — End to end through Wallace

Give Wallace a PDF and a scan in one thread, ask a question answerable only from a specific page, and check that the answer cites the page and span and that the figures match the receipts. Then the desktop: open the cited page from the answer (plan [0010](0010-wallace-investigation-views.md)'s "PDF and local search" row).

## Affected crates, contracts and documents

`sact` (new tool contracts and reference kind), `cpm` (derivation links, search), `cruntime::analytical` (if DuckDB FTS), Vact (`functions/pdf-text`, later OCR), `wallace` (nothing source-specific, per 0020), the runbooks for queries, capabilities and SEC. The [SEC runbook](../../runbooks/components/sec.md#extraction-and-table-inference) still points narrative extraction at Vextract through the removed service path; slice 2 rewrites that paragraph.

## Invariants touched

04 (component primacy: slices 2 and 4), 09 and 15 (every derivation and hit traceable to its source bytes), 12 (derived artifacts and links append-only), 13 (extractors are operator-approved releases), 16 (a failed page is reported, never skipped silently), 17 and 21 (slice 5), 22 (crate edges), 25 (no source names in the preamble). Checks are named per slice in [invariant-checks.md](../../invariant-checks.md) as they land.

## Open questions for the lead

- **"Search" twice.** The focus was given as search / OCR / extraction / search. This plan reads the second "search" as searching retained text (slice 3). Does the first mean finding documents at a source, such as EDGAR full-text search or the FEC documentation pages? If so, it becomes a retrieval tool ahead of slice 1, with its own source policy.
- Which document collection matters first: SEC filings, FEC documentation, or the lead's own documents.

## Out of scope

Embedding or vector search, remote document stores, audio and video, and the 0022 registry work.

## Progress

- 2026-12-23: moved to active and rewritten after 0016's removal. Nothing built.

## Verification

Nothing verified yet. Each slice records tests, its demonstration IDs, documentation and what was not verified, per [the plans README](../README.md#completion-requires-evidence).
