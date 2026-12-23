# FEC individual contributions

From the Grundyoke checkout, build the parser and run Wallace. The example uses a tool-capable model already available in a local Ollama instance. Set the endpoint and model to match your setup.

```sh
rustup target add wasm32-unknown-unknown
cargo install wasm-tools --locked
cargo build --locked -p fec-indiv-component --release --target wasm32-unknown-unknown
wasm-tools component new target/wasm32-unknown-unknown/release/fec_indiv_component.wasm \
  -o target/fec-indiv.component.wasm

OPENAI_BASE_URL=http://127.0.0.1:11434/v1 OPENAI_API_KEY=ollama \
  cargo run --locked -p grundyoke -- --max-download-mib 32 wallace --model qwen3.5:9b \
  'Find and download the official FEC individual contributions archive for the cycle ending in 1980, then import the first 25 rows. Report the receipt.'
```

With an OpenAI endpoint, use a matching `OPENAI_API_KEY` and model and omit the local `OPENAI_BASE_URL`. Every invocation prints a run ID to stderr. Use it with the same state directory to open the objective, tool arguments, policy decisions, and results.

```sh
cargo run --locked -p grundyoke -- inspect RUN_ID
```

A human operator can invoke the same tools without a model. Pass the SHA-256 printed by the download command to the import command.

```sh
cargo run --locked -p grundyoke -- call fec_search '{"cycle":1980}'
cargo run --locked -p grundyoke -- --max-download-mib 32 call fec_download '{"cycle":1980}'
cargo run --locked -p grundyoke -- call fec_import '{"cycle":1980,"sha256":"SHA256_FROM_DOWNLOAD","max_rows":25}'
```

Use `--allow-full-import` before the subcommand and `"full":true` in an import request to load the entire member. Import defaults to the first 1,000 rows. The sample limit applies to database rows. The download always retains the complete compressed archive, subject to the process's `--max-download-mib` limit. The 1979–1980 archive is about 8 MB.

An MCP client can launch `grundyoke --state PATH --component PATH mcp` over stdio. It gets the same FEC tools, including the [table definition and linking tools](fec-tables.md), plus any [registered component tools](capabilities.md). `fec_search` and `fec_download` default to this dataset; pass `"dataset":"committee_master"` for Committee Master. A state directory has one writer at a time. `inspect` can read committed state while that writer runs. For state directory defaults and existing data, see [Existing local state](../../../README.md#existing-local-state).

## Data and provenance

Each imported row keeps the FEC's 21 reported fields, a signed integer `amount_cents` when present, and its original one-based `source_line`. The receipt identifies the cycle, source URL, archive SHA-256, member, parser SHA-256, row count, and coverage. The input remains at `.grundyoke/archives/<sha256>.zip`. The amount and transaction date text are preserved verbatim after decoding. The parser uses UTF-8 with a Windows-1252 fallback. Reported rows retain amendments and memo entries.

Query the SQLite database by receipt ID to scope results to one import revision. A sample and a full import of the same archive are distinct receipts.

```sh
sqlite3 .grundyoke/grundyoke.sqlite3 'SELECT count(*), min(source_line), max(source_line)
  FROM fec_indiv WHERE import_id = 1;'
```

The database rolls back the rows and receipt together on an import failure. CPM records the failed attempt. Repeating an import with the same cycle, archive digest, parser digest, and coverage returns the original receipt. After an abrupt exit, the next writer marks unfinished runs and attempts as interrupted. Earlier committed imports remain readable.

[Official FEC bulk catalog](https://www.fec.gov/data/browse-data/?tab=bulk-data) · [INDIV field definitions and coverage](https://www.fec.gov/campaign-finance-data/contributions-individuals-file-description/)

## Verification

The local Wallace CLI used Qwen 3.5 9B via Ollama to search, download, and commit a 25-row prefix of the official 1979–1980 archive. The human CLI also imported all 308,696 rows from that ZIP in a separate run. Verification reopened the SQLite receipts, checked the SHA-256 and source line against the retained archive, retried the prefix import without duplicating rows, and observed the policy denial for an ungranted full import. A fixture with a malformed line after one valid batch verified rollback. A separate stdio session exercised tool discovery and recovery after process interruption.
