# 0025 — Wallace defines schemas for data nobody prepared

- Status: **active, stretch goal.** Slice 1 is ready to start. No code yet.
- Owner: development agent (Claude), for the human lead.
- Decision: [0031](../../decisions/0031-wallace-defines-schemas.md) (Accepted 2026-12-27). Slices 2 and 3 need step 4 of [plan 0024](0024-source-capabilities-leave.md).

## Objective

Wallace meets a data set with no prepared tables, works out a schema, and puts the data to use. What he is unsure of is flagged wherever it is used. A schema that fails a check becomes an item to handle, and the data is not lost.

**Out of scope:** nested data, and prose documents such as 10-K filings (0028).

## Slices

### 1. Review items for rejected proposals

Works on today's `fec_propose_table`. `definition_checks` already keeps every failed proposal and cannot be edited or deleted. Nothing lists them or records whether they were handled.

- A failed proposal opens an item, or joins the open item for the same source, table and failed checks.
- A later definition that passes for the same source and table resolves it, and the item records which one.
- The operator can list items and dismiss one with a reason. Wallace can list them and cannot dismiss them (13).
- Items are append-only: opening, resolving and dismissing are separate records (12).
- A denied publication opens an item too.

**Done when** a rejected proposal shows up in the list, a corrected proposal closes it, a dismissal keeps its reason, and all three can be seen through the CLI and MCP.

### 2. Field basis, provisional and interim tables

After plan 0024 step 4.

- Each field records documented, observed or inferred.
- A rejected definition can load as an interim revision: failed fields held as text, broken rows set aside with line, raw text and reason.
- Rows loaded plus rows set aside equals rows read. The test uses a file built with bad values, short rows and a duplicated key.
- The flag reaches query results, saved results, views and answers.
- The dataset policy gates both kinds. Off by default.

### 3. The experiment

Hidden FEC documentation, silent errors as the primary measure, everything-as-text as the floor, official documentation as the ceiling, and the 9B and 32B models compared. The setup goes in [docs/experiments/](../../experiments/README.md) before it is run.

Check the context size first. The successful proposal run in [plan 0004](../completed/0004-fec-committee-history.md) used 33,379 tokens, and the server's default model tag is `qwen3:32b-8k`. If that tag means an 8K context, the comparison would measure the context limit and not the model.

## Affected

`cpm::datasets`, `cpm` schema, `sact::table`, `cruntime::analytical`, `policies/local-datasets.star`, CLI, `ui/desktop`.

Invariants 07, 08, 09, 11–17, 20, 21, 25 and 26. Slice 1 adds a check for 12 and 16.

## Verification

None yet.
