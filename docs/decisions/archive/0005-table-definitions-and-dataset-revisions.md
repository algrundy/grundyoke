# 0005 — Table definitions, append-only dataset revisions, and links

- Status: Proposed
- Date: 2026-12-12
- Decided by: pending
- Work item: [0004 — Infer and link FEC committee history](../../plans/completed/0004-fec-committee-history.md)
- Runbook: [FEC table inference and linking](../../runbooks/components/fec-tables.md)

Published row storage and join execution were revised in [0006](0006-duckdb-dataset-storage.md). This record describes the original SQLite proof.

## Context

The INDIV slice ([0002](0002-fec-indiv-slice.md)) loads one dataset into a fixed table whose schema is compiled into Grundyoke. Work item 0004 needs more. Wallace proposes table definitions from official documentation and a profile. Deterministic code decides whether a proposal holds. CPM publishes snapshots of more than one dataset without losing earlier ones, and a link between two tables stays reproducible after new snapshots arrive. Work item 0003 already anticipates "a host-side dataset writer [that] applies the approved schema and destination". This record describes that writer.

## Decision

1. **A table definition is data, versioned by digest.** `sact::TableDefinition` holds ordered fields, each with a type (`text`, `integer`, `decimal`, or `date_mmddyyyy`), a `max_length`, an optional `scale`, and a `required` flag, plus an optional single-field key. CPM stores each distinct definition once, under the SHA-256 of its canonical JSON. Types are claims checked against every value. Values are always stored verbatim as text.
2. **Source-specific knowledge stays with the source's tooling.** `cruntime::fec` knows the catalog layout, where the description page and header file are, how a documented `VARCHAR2`, `NUMBER`, or `DATE` maps to a field type, and how archive lines become values. It checks a proposal against the *retained* documentation bytes and a bounded pass over the retained archive. Its report keeps three things separate for every field: the claim (proposed by Wallace or a human), the documented value, and the measurement (invariant 14).
3. **"Validated" means every deterministic check passed.** CPM records every check, including rejected ones. A definition is validated while at least one recorded check passed. No human approval step exists yet. `policies/local-datasets.star` is where to add one.
4. **Revisions are append-only and policy-gated.** CPM resolves the publication's facts from its own records: definition status, cycle, source digest, normalizer revision, requested operation, and the full-import grant. It evaluates the dataset policy, which authorizes `append` only. A revision is written as `staging`, every row is validated and inserted, and the revision is sealed as `published` in one SQLite transaction. An identical publication returns the original receipt. A different source or normalizer revision appends a new revision. SQLite triggers refuse updates and deletes of published revisions, rows, definitions, checks, and links, independently of the policy.
5. **Rows are stored generically.** `dataset_rows(revision_id, source_line, key, fields)` stores the values as a JSON array in definition order. `key` duplicates the key value under a unique index, which enforces key uniqueness per revision.
6. **The line normalizer is native and digest-pinned.** `cruntime::fec::lines` decodes each physical line as UTF-8, falling back to Windows-1252, and splits it on `|`. Its revision is `fec-pipe-lines@sha256:<digest of lines.rs>`, so any edit to that file pins a new revision.
7. **Links pin revisions and a result digest.** `table_link` accepts a many-to-one link only to the right revision's declared key, and only between revisions of the same scope (FEC cycle). It also measures that the right side is unique. It records match, miss, and empty counts, a sample of unmatched keys, and a SHA-256 over the revision IDs and every joined source-line pair. `table_join` and `grundyoke inspect` recompute the digest and report whether the result is unchanged.

## Alternatives considered

- **Typed SQL tables created per definition.** These would allow faster ad hoc SQL. They would also need DDL generated from names a model proposed, and schema migration whenever a definition changes. Generic rows avoid both. Revisit this with the DuckDB/Parquet prototype in work item 0004, which would put typed columns in immutable files instead.
- **A WASM normalizer for Committee Master.** This would match [0002](0002-fec-indiv-slice.md)'s parser boundary. The work is a decode-and-split step with no source-specific logic. Under 0003, a signed Vact release is expected to take over normalization, so a second local WASM component would be replaced soon. The native normalizer's revision is still pinned in every receipt.
- **Checking a proposal only against the data.** A schema that fits the data but contradicts the documentation is accepted silently: a ZIP code typed as an integer loses leading zeros only in some later cycle. The checks require claims to agree with the retained documentation *and* the data.
- **Letting the model write the definition without checks.** This would violate invariants 07 and 14.
- **Linking to the latest Committee Master snapshot.** Appending 1982 would then silently change 1980 results (invariant 12). Pinning the revision makes the dependency explicit.

## Consequences

- Wallace and humans propose, publish, link, and re-check tables through the same MCP tools. Every result can be reopened by ID.
- The legacy `fec_import`/`fec_indiv` path remains alongside the new writer until 0003 cuts over. This is a known, temporary duplication. Remove `fec_indiv` and the INDIV parser host when the Vact normalizer feeds this writer.
- Ad hoc SQL over revision rows needs `json_extract`. Full-cycle analytics should wait for the DuckDB measurement.
- Publication holds CPM's database lock for the whole import, as the INDIV importer does.
- Definitions support single-field keys and one fixed date layout. Composite keys and other layouts need an extension to `sact::table`.
