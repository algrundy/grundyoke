# FEC table inference and linking

Wallace or a human retains the official FEC documentation and archives, proposes table definitions that deterministic checks validate, publishes append-only snapshots, and links contributions to the Committee Master snapshot of the same cycle. The storage and audit workflow are recorded in [decision 0006](../../decisions/0038-datasets-queries-and-results.md). Work item [0004](../../plans/completed/0004-fec-committee-history.md) tracks the slice.

## Tools

All tools are served over the same MCP connection as the other tools and go through CPM's attempt record and `policies/local-fec.star`.

| Tool | Effect | What it does |
| --- | --- | --- |
| `fec_search` | `network_read` | Lists a dataset's archives in the official catalog (`individual_contributions` by default, or `committee_master`) and the catalog's links to its description page and header file. |
| `fec_documentation` | `retain_source` | Fetches the description page and header file, retains both as CPM artifacts, and returns their digests and the documented fields. |
| `fec_download` | `retain_source` | Retains a dataset's archive for one cycle by SHA-256. |
| `fec_profile` | `read_source` | Measures a bounded prefix of a retained member: field counts and, per position, the longest value, empty and distinct counts, uniqueness, and which types every value parses as. |
| `fec_propose_table` | `record_evidence` | Checks a proposed definition against the latest retained documentation for the archive's dataset and up to 100,000 rows of the archive. Records the definition and the check, whether it passes or not. |
| `fec_publish_table` | `write_dataset` | Appends a revision (snapshot) under a validated definition, gated by `policies/local-datasets.star`. |
| `dataset_catalog` | `read_source` | Lists published revisions and saved links, including their IDs, coverage, counts, and each link's fields, datasets, and cycle. With `revision`, it returns one revision's columns, the links that can join it, and how to query it. |
| `dataset_query` | `query_dataset` | Runs one read-only DuckDB SELECT over a published revision or saved result, optionally joined through a recorded link to its reference revision. See [Dataset queries and run inspection](queries.md#linked-sources). |
| `table_link` | `record_evidence` | Checks and records a many-to-one link from a field of one revision to the key of another revision of the same cycle. |
| `table_join` | `read_source` | Returns a page of left-joined rows with both source lines. Set `verify` to recompute the full result digest. `dataset_query {"revision": N, "link": L}` now reads the same join with SQL; `table_join` is kept until the launcher and runbooks move ([decision 0019](../../decisions/0019-pinned-links-as-query-sources.md)). |
| `fec_source_lines` | `read_source` | Reopens physical lines of a retained archive by SHA-256 and line number. |

The older `fec_import` tool was removed. See [fec-indiv.md](fec-indiv.md#the-retired-fec_import-tool) for reading what it recorded.

## Running the workflow

Ask Wallace in the desktop (`./run-grundyoke.py`). For example: "Find and retain the official FEC documentation and archive for committee_master for the cycle ending in 1980. Profile up to 100 rows, propose and validate the table with CMTE_ID as its key, publish it with fec_publish_table, and report the revision ID, row count and DuckDB table name." Then do the same for `individual_contributions` with `SUB_ID`, and ask Wallace to link the two revisions on `CMTE_ID`. A full publication needs the server's `--allow-full-import`, or the operator's approval of the recorded import request (`grundyoke imports`, then `imports approve N`, then ask again). Every run is listed in the desktop and opens with `grundyoke inspect RUN --summary`. The former `run-fec.py` script, which hard-coded this sequence, was removed on 2026-12-24.

A human runs the same steps with `grundyoke call`. Build as in the [workspace setup](../../../README.md#development). Each call is its own run.

```sh
C="cargo run --locked -p grundyoke -- --max-download-mib 32"
$C call fec_documentation '{"dataset":"committee_master"}'
$C call fec_download '{"dataset":"committee_master","cycle":1980}'
$C call fec_profile '{"cycle":1980,"sha256":"5a51d65f…"}'
$C call fec_propose_table '{"cycle":1980,"sha256":"5a51d65f…","key":"CMTE_ID","fields":[
  {"name":"CMTE_ID","type":"text","max_length":9,"required":true}, …one entry per header field…]}'
$C --allow-full-import call fec_publish_table '{"definition":DEF,"cycle":1980,"sha256":"5a51d65f…","full":true}'
$C call fec_publish_table '{"definition":DEF2,"cycle":1980,"sha256":"a670edc1…","max_rows":25}'
$C call table_link '{"left_revision":REV_INDIV,"left_field":"CMTE_ID","right_revision":REV_CM80,"right_field":"CMTE_ID"}'
$C call table_join '{"link":LINK,"left_fields":["NAME","TRANSACTION_AMT"],"right_fields":["CMTE_ID","CMTE_NM"]}'
$C call fec_source_lines '{"sha256":"5a51d65f…","line":2267}'
cargo run --locked -p grundyoke -- artifact get blake3:…   # a retained description page or header
```

### Writing a proposal

Each documented header field gets one entry, in order. The checks accept exactly what the documentation implies:

| Documented | Proposal |
| --- | --- |
| `VARCHAR2(n)`, or `VARCHAR2(a) or VARCHAR2(b)` | `"type":"text","max_length":n` (any documented width) |
| `NUMBER(p)` | `"type":"integer","max_length":p` |
| `NUMBER(p,s)` with `s > 0` | `"type":"decimal","max_length":p,"scale":s` |
| `DATE` with `(MMDDYYYY)` in the field name | `"type":"date_mmddyyyy","max_length":8` |
| Null `N` / `Y` | `"required":true` / `false` |

A key must be required, `text` or `integer`, and unique and nonempty in the profiled rows. A rejected proposal returns its problems, for example `CMTE_ID: documented VARCHAR2(9) requires type text`. The rejected check stays on record.

## Data and provenance

| Record | Table | Holds |
| --- | --- | --- |
| Documentation | `fec_documentation`, `artifacts` | URLs and BLAKE3 digests of the retained page and header. Bytes are at `<state>/artifacts/blake3/<hex>`. |
| Definition | `table_definitions` | Name, SHA-256, and canonical JSON. Immutable. |
| Check | `definition_checks` | The actor, the pinned documentation and source, and for every field its claim, documented value, and measurement. Also the key's measured uniqueness and the profile bound. |
| Revision (receipt) | `dataset_revisions` | Definition, cycle, source SHA-256, URL, and member, normalizer revision, coverage, rows, distinct keys, and the dataset policy's digest and decision. |
| Rows | `datasets.duckdb` | One named, typed table per publication. The SQLite revision receipt lists the table name, source archive, and member. Each row retains its one-based physical `source_line`. |
| Link | `table_links` | Both pinned revisions and fields, counts, unmatched keys (up to 20), and the result digest. |

Use `grundyoke inspect RUN_ID --summary` to read the attempt statuses, decisions, revision receipts, and recorded link counts. Full `inspect` includes the original tool inputs and outputs. For a fresh check against the pinned tables, run `grundyoke call table_join '{"link":1,"limit":1,"verify":true}'`.

Open the analytical database from the same state directory with the DuckDB CLI in read-only mode. Use the physical names from the revision receipts. For example, if revisions 1 and 2 are the 1980 committee and contribution snapshots:

```bash
duckdb -readonly .grundyoke/datasets.duckdb
```

```sql
SELECT i.source_line AS contribution_line,
       c.source_line AS committee_line,
       i.CMTE_ID, i.TRANSACTION_AMT, c.CMTE_NM
FROM fec_individual_contributions_r2 AS i
LEFT JOIN fec_committee_master_r1 AS c USING (CMTE_ID)
ORDER BY i.source_line
LIMIT 5;
```

## Control flow and failure modes

- **Documentation** is fetched before any transaction and parsed from the fetched bytes. The bytes are stored by digest, and then the artifact rows and `fec_documentation` row commit with the attempt. A header and description that disagree on names or order fail the attempt.
- **Proposal** parses the *retained* documentation again, so the evidence a check cites is the evidence it used. The check runs inside the attempt's transaction and is committed whether or not it passes.
- **Publication**: (1) the FEC policy admits the attempt; (2) CPM resolves the definition, source, and normalizer, and evaluates the dataset policy, and a denial marks the attempt `denied` with the evaluated facts; (3) an identical publication returns its receipt. A new publication stages its receipt, checks and streams the rows into DuckDB, commits the typed table, and seals the SQLite receipt. A malformed record, duplicate key, or empty member fails the attempt before either store publishes it.
- **Link** refuses a right field that is not the right definition's key and revisions from different cycles. Unmatched and empty references are counted, not dropped. A recorded link is also a query source: `dataset_query` with `link` reads its left revision, or a result read from it, joined to the right revision ([Linked sources](queries.md#linked-sources)).
- **Network**: the FEC host sometimes resets connections. The attempt fails with the error, and the call can be repeated.
- Publication holds CPM's database lock for the whole import. `inspect` reads the committed WAL snapshot meanwhile.

## Extending, replacing, or removing

- **Another FEC dataset**: add a `sact::Dataset` variant and its `Spec` in `cruntime/src/fec/archive.rs`. Documentation, profile, proposal, and publication work unchanged.
- **Another source**: implement its own acquisition, documentation checks, and record stream, and call `cpm::datasets::{record_check, authorize, publish}`. Nothing in `datasets.rs` is FEC-specific.
- **A different normalizer** (such as the 0003 Vact release): pass its revision and its record stream to `publish`. Existing revisions keep their normalizer, and a republication appends.
- **Backup and migration**. Back up both databases and their retained archives together with the writer stopped. See [decision 0006](../../decisions/0038-datasets-queries-and-results.md) for the older-revision migration and failure handling.

## Verification

The launcher was run with the local Qwen model against a separate test state. The default run matched all 25 contributions. A second invocation from outside the checkout used `--full-indiv`, reused both committee revisions, and retained all 308,696 contributions with 10 unmatched. Both runs verified the pinned 1980 join after the 1982 append.

See [work item 0004](../../plans/completed/0004-fec-committee-history.md#verification) for the recorded runs.
