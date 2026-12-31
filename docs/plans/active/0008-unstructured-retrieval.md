# 0008 — Documents: retrieve, OCR, extract and search

- Status: **active.** Slices 1 and 2 are verified locally. The lead directed them on 2026-12-26, starting with webpages and reusing Vextract under 0022 and 0016. First proposed 2026-12-13 as the follow-on to [0007](../completed/0007-query-and-run-inspection.md).
- Owner: development agent (Codex) for slices 1 and 2.
- Decisions: implements accepted [0028](../../decisions/0028-retained-document-retrieval.md). Builds on [0008](../../decisions/0038-datasets-queries-and-results.md) (capability contracts), [0012](../../decisions/0037-capabilities-and-sources.md) (one component contract), [0016](../../decisions/0037-capabilities-and-sources.md) (components only), [0018](../../decisions/0018-thread-centric-analytics.md) (thread scope), and [0020](../completed/0020-transient-data-configurable-tools.md) (configurable tools). Use [0022](../../decisions/0037-capabilities-and-sources.md) for capability sources or use `grundyoke register` to admit an individual signed release.
- Rejected and removed, not to be reintroduced: the external Sact service path (the original version of this plan routed extraction through it), building from Git, a central registry service.

## Objective

A human or Wallace gives Grundyoke a document (PDF, HTML, a scan) or points at documents already retained, and gets answers that cite the exact page and span in the retained bytes. Every step is a recorded attempt, as `dataset_query` answers over tables are today.

## The pipeline

```
retained bytes ──extract──▶ text with page locators ──search──▶ search hits ──▶ answer cites page + span
       │                         ▲
       └──OCR (no text layer)────┘
```

Extraction and search are recorded capabilities. Each derived artifact is retained by digest. The extraction attempt links the text to its source so a search hit leads to the original page.

## Slices, in order

### Slice 0 — Decision record and lead direction

[0028](../../decisions/0028-retained-document-retrieval.md) specifies the page format, the existing component receipt as the derivation link, thread-scoped literal search, and where to measure OCR. The lead directed the reader and extraction slices. The record was accepted on 2026-12-30, which covers the remaining slices.

### Slice 1 — Read a retained artifact (built-in)

`artifact_read {digest, page, offset, length, extraction_attempt_id?}` returns a bounded page text window. Effect `read_source`. Verify it through `grundyoke call` on a retained `document-text-v1` fixture with non-ASCII text. When the caller supplies an extraction attempt, resolve the original document through its receipt.

### Slice 2 — HTML first, then PDF text layer (signed component)

A Vact component turns retained source bytes into `document-text-v1` using the same derive-artifact shape as `csv-to-json`. Start with UTF-8 HTML, using the HTML parser from Vextract's Xberg path and its original invoice fixture. Then extract PDF text by physical page. Publish with `grundyctl`, sync a local capability source, and explicitly approve the staged release. The component receipt links the source and output. Its guest has no network or subprocess access.

- Host limits it must fit: 64 MiB memory, 30 s, 8 MiB output (`cruntime::vact::DEFAULT_LIMITS`); release objects up to 64 MiB.
- Regression documents: Vextract's HTML invoice, a generated three-page PDF with a blank middle page, and the C.H. Robinson 2022 annual report containing its Form 10-K.

### Slice 3 — Search

**Built 2026-12-30.** `artifact_search {query, regex?, limit?, thread?}` finds text across completed extractions in the thread, ignoring case, as literal text or a regular expression ([0028](../../decisions/0028-retained-document-retrieval.md)). Each hit returns a snippet and a `text_location`. Run on a real model 2026-12-30 (below). Still open: timing a representative collection before proposing a persistent index.

### Slice 4 — OCR for scans without a text layer

1. **Measure first:** build a pure-Rust OCR engine (for example `ocrs` with `rten`) for `wasm32` and run one scanned page under the host limits. Record memory, time and accuracy.
2. If it fits, ship it as a component like slice 2. If not, write the daemon-plus-component record (GPU on Smackstation) before building anything.

Output is the same `document-text-v1`, so search covers OCR text unchanged.

### Slice 5 — End to end through Wallace

Give Wallace a PDF and a scan in one thread, ask a question answerable only from a specific page, and check that the answer cites the page and span and that the figures match the receipts. Then the desktop: open the cited page from the answer (plan [0010](0010-wallace-investigation-views.md)'s "PDF and local search" row).

## Affected crates, contracts and documents

`sact` defines the reader's contract and citation references. `cpm` reads artifacts, validates the document contract, and resolves extraction receipts using the existing `crules` read policy. The guest lives in Vact under `functions/document-text`. See the [document runbook](../../runbooks/components/documents.md) and the [SEC runbook](../../runbooks/components/sec.md#extraction-and-table-inference). Thread search, OCR, and the desktop citation viewer follow.

## Invariants touched

See [0028](../../decisions/0028-retained-document-retrieval.md) for the invariants and the [check map](../../invariant-checks.md#retained-document-retrieval) for current coverage and planned workflow checks.

## Open questions for the lead

- **"Search" twice.** The focus was given as search / OCR / extraction / search. This plan reads the second "search" as searching retained text (slice 3). Does the first mean finding documents at a source, such as EDGAR full-text search or the FEC documentation pages? If so, it becomes a retrieval tool ahead of slice 1, with its own source policy.
- Which document collection matters first: SEC filings, FEC documentation, or the lead's own documents.

## Out of scope

Embedding or vector search, remote document stores, audio and video, and the 0022 registry work.

## Progress

- 2026-12-23: moved to active and rewritten after 0016's removal. Nothing built.
- 2026-12-26: drafted [0028](../../decisions/0028-retained-document-retrieval.md) from this plan and the existing component decisions. Awaiting review before implementation.
- 2026-12-26: implemented slices 1–2 at the lead's direction. Reused Vextract's HTML parser and fixture from Sact at `f7fab9a`, with Lopdf for in-guest PDF text extraction. Vact's component source is commit `f6a9fa9` on local branch `document-text-0028` in `.grundyoke/vact-0028`. The patch is `.grundyoke/vact-document-text-0028.patch` and applies to the Vact capability branch at `30ae111`.

- 2026-12-31: the lead moved OCR (slice 4) and citations end to end (slice 5) out of [plan 0034](0034-gaps-found-dogfooding.md). They are tracked here only.

## Verification

### Local Mac verification, 2026-12-26

Ran the Rust workspace tests and Clippy with warnings denied, plus both fitness scripts. Built the Vact guest for `wasm32-unknown-unknown`. The wrapped component imported only `grundy:capability/host@1.0.0` and exported the corresponding guest interface. [CLI and MCP workflow test](../../../tests/document-retrieval/mcp_case.py)

| Check | Recorded evidence |
|---|---|
| Signed source under 0022 | Source runs 1–3 in `.grundyoke/0028-html-proof/full-state` added the source, staged release 1, and approved it. |
| Bounded CLI read | Run 4, attempt 3 read `é𐐷` at Unicode offsets `[1, 3)` and returned `next_offset: 3`. |
| HTML provenance | MCP run 5, attempts 4 and 5 produced the same text digest for two distinct retained copies of the invoice. Read attempts 6 and 7 each resolved to the corresponding original HTML digest. |
| PDF physical pages | MCP attempt 8 extracted a generated three-page PDF. Read 9 returned `no_text` for page 2. Read 10 returned the known passage on page 3 and `run_inspect` reported its `text_location`. Attempts 11–14 recorded failures for invalid page, excess length, mismatched extraction attempt, and raw HTML passed to the text reader. `artifact get` reopened the original PDF byte for byte. |
| Public PDF | MCP attempt 15 extracted 82 physical pages of the [C.H. Robinson 2022 annual report](https://s25.q4cdn.com/568306620/files/doc_financials/2022/ar/chrw-2022-annual-report-10-k.pdf). Read 16 cited physical page 2. macOS PDFKit independently counted 82 pages and confirmed the page heading. |
| Public HTML | The HTML-only release extracted [RFC 20](https://www.rfc-editor.org/rfc/rfc20.html) in run 6, attempt 5, in `.grundyoke/0028-html-proof/state`. Run 7, attempt 6 reopened a passage with the original HTML digest. |

The full component took 58 seconds through its first extraction in the Mac debug host, with a compiled-cache miss. In the same MCP process, the 82-page PDF took about 0.6 seconds with the cache warm. A size-optimized build passed the same workflow in `.grundyoke/0028-html-proof/size-state` and still took 52 seconds cold. The publishing script keeps the default release profile. The guest timeout starts after compilation. No deployment or cold-load measurement on Smackstation has been made. PDF reading order and rendering fidelity across other filings, live-model use, desktop page opening, search, and OCR remain unverified.
- 2026-12-30: built slice 3 at the lead's direction, with case-insensitive literal and regex matching. The `search_ignores_case_and_stays_in_its_thread` test in `cpm` covers scope, Unicode offsets reopened by `artifact_read`, duplicate extractions, invalid patterns, the receipt, and the scan limit. The workspace tests and Clippy passed in a Linux cloud build. Not yet run against a real extracted document or a model, and `mcp_case.py` has no search step.
- 2026-12-30: thread 12 on Smackstation (attempts 209–211) read a raw PDF, because no extractor was installed. Added `scripts/install-document-extractor.sh`, raised the default `--max-input-kib` to 4096 (the PDF was 1.6 MB against a 1 MiB limit), made `artifact_read`'s `offset` and `length` optional with an error that says to extract first, and optimized the component compiler in debug builds. In a Linux cloud build, the script installed the signed release into a fresh state against a mock host, and a `wallace` run with a scripted model extracted a generated 3-page, 1.5 MB PDF and found a phrase wrapped across lines with `artifact_search`. The cold compile went from about 140 s to 18 s on two cores. Not yet run on Smackstation or with a real model.
- 2026-12-30: thread 13 on Smackstation (`qwen3:32b-16k`, run 43) worked on a real filing. The extractor read the 1.6 MB C.H. Stens complaint (66 pages, none without text, about 6 s, attempt 214), and `artifact_search` found the phrase (attempt 218). Three earlier calls failed (attempts 215–217) because the model tried to name the document with fields that did not exist, and the 10 hits came mostly from the same few lines of pages 1–2. Search now takes `digest` or `extraction_attempt_id`, merges matches that share a snippet, collapses whitespace in snippets, and returns 6 hits by default. Not yet run on Smackstation with these changes.
