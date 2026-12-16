# 0008 — Retrieve, extract, and search retained unstructured objects

- Status **backlog**. Proposed 2026-12-13 by the development agent as the follow-on to [0007](../active/0007-query-and-run-inspection.md). No owner.
- Builds on: capability contracts ([decision 0008](../../docs/decisions/0008-dataset-queries-and-capability-contracts.md)), registered Sact services ([native-services.md](../../docs/components/native-services.md), [decision 0004](../../docs/decisions/0004-external-components-and-services.md)), and the content-addressed artifact store.

## Objective

Wallace or a human can answer a question from retained documents such as PDFs, HTML, and FEC documentation pages. The answer cites exact locations in retained bytes, and every step is reproducible from receipts, just as `dataset_query` answers questions over tables.

## Proposed flow

Each step is a capability with a `sact::CapabilityContract`, a policy effect, and an attempt receipt. No step needs a new service unless the capability itself justifies one.

1. **Retrieve by digest (built-in, read-only).** `artifact_read {digest, offset, length}` returns a bounded byte or text window of a retained artifact.
   - Contract: accepts `artifact` from the `digest` argument; returns `artifact_digest` plus a source reference (digest, byte range, media type).
   - Bounds: a maximum window size, and media-type-aware decoding. Binary content returns a summary, never raw bytes into the model.
   - Effect: `read_source`.
2. **Extract (registered Sact service).** For example Vextract's `document.pdf → document-text-v1`, registered with `grundyoke register-service` and called through the existing service path.
   - The derived artifact is retained by digest, as service outputs are today. CPM also records a **derivation link**: input digest, output digest, service release, binding, and receipt. Later steps can then trace text back to its source document.
   - Contract: execution `service`; accepts `artifact` with the input contract; returns input and output digests. A new `ReferenceKind`, for example `derived_from`, is needed only if `run_inspect` should show the link directly.
3. **Search (built-in, read-only, bounded).** `artifact_search {query, digests?, contract?, limit}` searches extracted text artifacts. Each hit returns:
   - A snippet.
   - The text artifact's digest and its location: page and character or line range.
   - The source document's digest, through the derivation link.
   - Contract: accepts `artifact`; returns `artifact_digest` and a new `text_location` reference kind.
   - Whether the index is built on demand or kept as a derived artifact is a decision for this slice. DuckDB full-text search over a derived table would reuse the analytical sandbox.

## Open questions for the human lead

- Where derivation links live: a new CPM table, or a generalization of `table_links`.
- Whether search covers all retained text or only artifacts named in the call.
- Which extractors to register first, and whether any need a service at all rather than a hosted component ([invariant 04](../../INVARIANTS.md)).

## Out of scope

Embedding or vector search, OCR of scans without a text layer, and remote document stores.
