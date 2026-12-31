# 0006 — Typed DuckDB dataset storage

- Status: Implemented for inferred FEC datasets
- Date: 2026-12-12
- Revises the row storage and execution parts of [0005](0005-table-definitions-and-dataset-revisions.md).

## Context

The FEC proof validated a schema and pinned the right Committee Master revision. Its SQLite row store packed every non-key field into a positional JSON array. A 308,696-row join confirmed the cost of extracting the join field. A one-row page also took as long as a 25-row page because both rechecked the full link digest. The project lead requested a DuckDB analytical database and SQLite process records.

## Implementation

- CPM keeps the validated definition, run, policy, revision receipt, link, and physical table name in `grundyoke.sqlite3`. `cruntime::analytical` executes the authorized write and reads against one embedded `datasets.duckdb` per state directory.
- Each publication creates a table named `<dataset>_r<revision_id>` from the validated fields plus `source_line`. The runtime quotes identifiers and derives SQL types from the structured definition. ZIP codes and committee IDs stay text. Amounts use the declared exact decimal precision and scale. Dates are stored as `DATE`. Source bytes and raw locators remain in the receipt, and empty optional values become SQL `NULL`.
- DuckDB streams decoded text into a staging table, casts it to the named columns, and rejects duplicate keys. It commits the table before SQLite commits its receipt. A failed DuckDB write rolls back its table. A stop between commits can leave an unreferenced table in DuckDB. Grundyoke resolves tables only from committed SQLite receipts, and a retry can replace an unreferenced table with its allocated name. Use the receipt to identify the published table when auditing DuckDB directly.
- On the first writer open of an older state directory, Grundyoke copies its existing JSON snapshots into DuckDB and records their physical table names. It retains the original rows, artifact pins, and revision IDs. New publications write rows to DuckDB. The fixed-schema `fec_import` command is still the 0003 regression path.
- `table_link` records the result of joining the named columns. `table_join` reads a page using the pinned table names. Use `"verify":true` to recompute the full source-line-pair digest. `inspect --summary` exposes committed snapshots, link evidence, and ordered attempt status and policy decisions. Full `inspect` includes the tool payloads.

## Consequences

An auditor can read the names from SQLite receipts and run ordinary SQL against DuckDB. The Grundyoke state directory owns both database files and the retained artifacts, so back up the whole directory with the writer stopped. Open DuckDB read-only for audit. The reviewed local FEC path uses typed columns and one writer process. Full contemporary-cycle performance remains a separate measurement.

[DuckDB Rust client](https://duckdb.org/docs/stable/clients/rust/overview) · [FEC runbook](../../runbooks/components/fec-tables.md)
