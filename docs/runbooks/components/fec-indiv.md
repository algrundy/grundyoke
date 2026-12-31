# FEC individual contributions

Individual contributions (INDIV) use the same tools as every other FEC dataset. See [FEC table inference and linking](fec-tables.md) for the workflow: search, download, profile, propose a table, publish it, and query it. `fec_search` and `fec_download` default to this dataset.

A human operator can retain an archive without a model:

```sh
cargo run --locked -p grundyoke -- call fec_search '{"cycle":1980}'
cargo run --locked -p grundyoke -- --max-download-mib 32 call fec_download '{"cycle":1980}'
```

The download always retains the complete compressed archive at `.grundyoke/archives/<sha256>.zip`, subject to the process's `--max-download-mib` limit. The 1979–1980 archive is about 8 MB.

[Official FEC bulk catalog](https://www.fec.gov/data/browse-data/?tab=bulk-data) · [INDIV field definitions and coverage](https://www.fec.gov/campaign-finance-data/contributions-individuals-file-description/)

## The retired `fec_import` tool

The first slice ([0002](../../decisions/0038-datasets-queries-and-results.md)) loaded INDIV rows into a fixed SQLite table through a WASM parser. That tool, its parser and the `--component` flag were removed on 2026-12-27 ([plan 0024](../../plans/active/0024-source-capabilities-leave.md)). `fec_publish_table` replaces it: it takes a checked definition, requires stated coverage, and publishes rows that `dataset_query` can read.

A state that used it keeps its `fec_imports` and `fec_indiv` tables. Grundyoke never drops them, and no tool reads them. Old attempts open as before:

```sh
cargo run --locked -p grundyoke -- inspect RUN_ID
```

To read the old rows, query the database by receipt ID. Each import is one revision, and a sample and a full import of the same archive are separate receipts.

```sh
sqlite3 .grundyoke/grundyoke.sqlite3 'SELECT count(*), min(source_line), max(source_line)
  FROM fec_indiv WHERE import_id = 1;'
```
