# 0031 — Wallace defines schemas for data nobody prepared

- Status: Accepted
- Date: 2026-12-27
- Decided by: the human lead, 2026-12-27, after the change to what a rejection does (§3). The lead set the direction the same day: Wallace infers a table's schema, looks for documentation when it cannot, and flags for review what it was unsure of; policy lets the operator override; breaking policy is loud; schemas are not hard-coded. The lead then asked that a rejection not lose the data: it is logged as an item to handle, and work can go on under an interim schema. It is a stretch goal, worked out through testing. A development agent wrote the details.
- Subsystems: `sact::table`, `cpm::datasets`, `policies/local-datasets.star`, the desktop, grundy-sim experiments
- Invariants: 07, 08, 09, 11–17, 20, 21, 25, 26
- Builds on: [0005](0005-table-definitions-and-dataset-revisions.md), [0006](0006-duckdb-dataset-storage.md), [0030](0030-source-capabilities-leave-grundyoke.md) §3–4. It relaxes 0005's rule that every proposal must match official documentation.

## Context

Much of this exists. Under 0005 a table definition is data, not code. Wallace proposes one, deterministic code checks it, and CPM records the claim, the documented value and the measurement for every field. In [plan 0004](../plans/completed/0004-fec-committee-history.md) it did this for two FEC files on `qwen3.5:9b`. Its first contribution proposals were rejected twice, and it corrected them.

What stops it working on unfamiliar data is the check. It passes only when every field matches FEC documentation, read by an FEC-specific parser, from a pipe-separated FEC archive. Data with no documentation, or documentation in another shape, cannot pass.

Removing the documentation requirement leaves a real gap. Checking against the data alone cannot catch:

- **A schema that fits today and is wrong.** A ZIP code read as an integer passes until leading zeros matter (0005's own example).
- **An ambiguous value.** 03/04/2025 is a valid date in two layouts.
- **A useless schema.** Calling every field text passes every check.

## Decision

### 1. Every field states its basis

| basis | meaning | what is recorded |
|---|---|---|
| **documented** | a source says so | a citation to the retained document that says it |
| **observed** | the data supports it, and nothing contradicts it | the measurement |
| **inferred** | Wallace's judgment | its reason, and the alternatives it considered |

Checks against the data apply to all three. Code verifies that a citation resolves to a retained document. It cannot verify that Wallace read it correctly, so the citation is shown to the reviewer.

### 2. Three outcomes

- **Validated**: checks pass and every field is documented.
- **Provisional**: checks pass and at least one field is observed or inferred. It can be published and queried. Every revision, query result and answer built on it carries the flag, and it appears in a review list.
- **Rejected**: a check failed. The claim is refused and the data is kept (§3).

### 3. A rejection is work to do, not data lost

When a check fails:

1. **The source stays.** The retained bytes and every row in them are untouched.
2. **A review item opens.** It names the source, the proposed definition, each check that failed with an example, and how many rows it affects. It stays open until a later definition resolves it or the operator dismisses it with a reason. A repeat of the same failure on the same source joins the open item. Closing an item never deletes it (12).
3. **The data can load under an interim schema.** A field that passed keeps its claim. A field that failed is held as text, exactly as received. A row that cannot be split into fields is set aside with its line number, raw text and reason. Rows loaded plus rows set aside equals rows read, and both counts are recorded.
4. **Interim data can be used, and says so.** It can be queried and saved. Every result and answer built on it names the open item, the fields held as text, and the number of rows set aside. It cannot be the reference side of a link, because its key is not proven.
5. **Resolving the item adds a revision.** The interim revision stays readable, and results built on it still point to it.

If nothing can be read from the source at all, the item opens and there is no interim table.

A policy denial is different: a check failing is about the data, and a denial is the operator's decision. A denied publication loads nothing, interim or otherwise. It also opens a review item, so it is seen.

### 4. Policy decides and the operator overrides

The dataset policy decides whether provisional and interim tables may be published, and for which actors. The operator can accept, correct or reject a provisional or interim table. A correction is a new definition; earlier definitions and revisions stay (12). A refused attempt is a recorded denial shown in the run, not a line in a log.

### 5. Fixed checks for known traps

These are general rules about data, not about a source:

- digits with leading zeros are text;
- a date whose day and month could be swapped across the whole sample is flagged with both readings;
- a field that is empty throughout the sample cannot claim a type;
- a definition for a table that already exists is offered as a new version of it, so the same source does not collect near-duplicate tables.

### 6. Searching when unsure

Wallace may look for documentation, within the run's budget, through approved sources only (0030 §3). What it finds is retained before it is cited. When it finds nothing, it says so and marks the field inferred.

### 7. Prove it before relying on it

Hide the documentation for files whose official schema is known, have Wallace propose one, and compare. The FEC files already used are the first test set. Include columns built to trigger the traps in §5, and rows that cannot be split into fields.

- **Primary measure: silent errors**, fields that are wrong and not flagged.
- **Also:** correct types, flags raised on fields that were right, fields held as text, rows set aside, and searches used. A row missing from both counts in §3 is a defect.
- **Floor:** everything as text. **Ceiling:** the official documentation.
- Compare `qwen3.5:9b` with the 32B model on the same files.

Provisional and interim publication stay off by default until these results are reviewed.

### 8. Order

1. **Review items for rejected proposals.** This works on today's FEC path and does not wait. `definition_checks` already keeps every failed proposal, but nothing lists them or tracks whether they were handled.
2. **After 0030 §4** makes definition and publication generic: field basis, provisional and interim tables, and the flag on everything built from them.
3. **The experiment in §7**, then the choice of default.

Slices 2 and 3 cover delimited files only. Nested data and documents each need their own work: a 10-K filing is mostly prose, so it is retained and cited under [0028](0028-retained-document-retrieval.md), while its reported figures can become a table.

## Alternatives

- **Hand-write schemas for each source.** Predictable, but it grows with every source (25) and cannot cover data nobody anticipated.
- **Infer types with DuckDB's CSV reader alone.** Useful as a measurement to check Wallace against. It gives no meaning, key or reason.
- **Stop at a rejection, as today.** Rejected by the lead: the data is still there and useful, and unfamiliar data will fail checks often.
- **Drop the rows or fields that fail and publish the rest.** Rejected: the loss would be invisible to anyone reading the table (16).
- **Publish whatever passes the data checks, with no flag.** Rejected: wrong schemas would look the same as documented ones (14).
- **Require approval for every new schema.** Safe, but Wallace would stop at each unfamiliar file. The policy can still be set this way.

## Consequences

**Easier**
- A new data set needs no code and no prepared schema.
- Uncertainty about a table travels with every answer that uses it.
- One bad field or a few broken rows no longer block the rest of a source.

**Harder**
- The flag has to reach results, saved queries, views and answers, or it protects nothing.
- The review list needs attention, or provisional and interim tables pile up.
- A field held as text cannot be summed or compared as a number until its item is resolved. Wallace has to say so instead of casting it and moving on.
- Proposing schemas uses a lot of context. The successful run in plan 0004 needed 33,379 tokens, and 32,768 was too few.
