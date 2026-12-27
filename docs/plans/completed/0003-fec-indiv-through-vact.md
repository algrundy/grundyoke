# Move FEC INDIV normalization to Vact

Status: **closed 2026-12-27 without being built.** Replaced by [plan 0024](../active/0024-source-capabilities-leave.md) under [decision 0030](../../decisions/0030-source-capabilities-leave-grundyoke.md): FEC moves to a component in `grundy-barn`, not Vact, and publishes through a generic path. The bounded-read and row-comparison requirements below carry over.

## Objective

The existing 1980 FEC workflow retains the official archive, runs normalization through a signed Vact release, and publishes queryable rows with a receipt that maps them to the retained archive and physical source lines. Grundyoke runs this workflow in one process. The existing CLI and receipt read path are the regression baseline.

## Ownership and reuse

| Concern | Proposed home |
| --- | --- |
| FEC archive member selection, row decoding, fields, and normalization | A FEC INDIV guest in the separate Vact repository, built on `valle:vact@1.0.0` and registered as a signed release. Start with the behavior in Grundyoke's `components/fec-indiv`. Reuse Sact `vfec`'s bounded ZIP traversal and parser fixtures where they fit. |
| Scoped artifact reads and writes, WASM limits, and concurrency | `cruntime::vact`. Implement file-backed offset reads and staged chunked outputs behind the existing WIT handles. |
| Exact input, component release, derived rows, policy, and publication receipt | CPM admits and records the work and commits the receipt. A host-side dataset writer applies the approved schema and destination. The Vact guest emits typed normalized artifacts. |
| FEC catalog and fetch rules | Keep the working acquisition path for the first migration. Move FEC's catalog, URL, and archive routing rules to the FEC tooling layer as a follow-up. Sact's existing HTTP service is an option for shared acquisition when justified. |

Vact already supports bounded reads by offset and chunked output writes at the ABI boundary. Grundyoke's host currently buffers both. Preserve digest verification while moving to file-backed I/O, enforce byte and expansion limits, and publish staged outputs only on a successful call. The Vact SDK provides `Read`; adapt its offset-based input handle to `Seek` for ZIP access if the guest reads the retained ZIP directly.

Sact `vfec` has useful archive traversal, batching, lineage, and fixture code. Its older output schema selects and normalizes fields, and its parser uses strict UTF-8. Grundyoke's local importer preserves all 21 fields after decoding, supports a Windows-1252 fallback, and records nullable amount cents and the original one-based `source_line`. Preserve these semantics. Reuse the typed, immutable NDJSON handoff from `sact-structured` where it fits local storage. Its MinIO-specific publisher and the native `vfec` service are separate from the parser.

## Verification and cutover

1. Prove bounded I/O with the existing CSV guest and verify refusal and cleanup when an invocation fails or exceeds its limits. Confirm that I/O uses the existing execution slots.
2. Register the signed FEC release. Use the official retained 1979–1980 ZIP and compare the first 25 rows and exact original lines against the old path. Preserve the row count, coverage, and archive locator; keep algorithm-tagged references to the new release and output. Record any approved sample/full setting in the receipt.
3. Publish the normalized rows through the existing SQLite workflow. Verify retry behavior, malformed-row rollback, and readback of earlier receipts. Replay the complete historical archive as the bounded-memory proof before replacing the old runner. Check the process count and memory across the run.
4. Once the new path passes, remove the FEC-specific parser host from `cruntime`. Move the remaining source-specific acquisition and schema code to its owning tool or dataset package. Keep the user-facing discovery, import, and inspection workflow available throughout the migration.

The proposed first slice fits inside Grundyoke's existing Vact runtime. The next resident Sact service and its capacity policy remain a separate proof.
