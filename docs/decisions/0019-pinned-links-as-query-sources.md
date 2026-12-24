# 0019 — Pinned links as query sources

- Status: **Accepted** by the human lead on 2026-12-23 ("lets rock"). The lead reviewed the first draft on 2026-12-23 and set the direction: a pinned link as a `dataset_query` source rather than a separate lookup tool, no row bound of its own, and whole data sets unless the caller narrows them. The rest of the draft was approved in substance. The details below were written by a development agent.
- Date: 2026-12-23
- Decided by: human lead, 2026-12-23
- Builds on [0005](0005-table-definitions-and-dataset-revisions.md) (links) and [0009](0009-saved-results-and-query-executors.md) (saved results), and closes 0009's open item "binding more than one source in one statement". Applies [0020](../plans/completed/0020-transient-data-configurable-tools.md). Work item: [0010](../plans/active/0010-wallace-investigation-views.md#follow-up--committee-names-in-an-existing-result).

## Context

Saved result 1 holds eight contributor-state → committee-ID pairs from the first 100,000 rows of INDIV revision 1 (cycle 2026). View 69 graphs it. The operator wants the same graph with readable committee names. The counts, order, coverage, and provenance must stay the same.

The state already holds what is needed. Committee Master revision 2 (cycle 2026, the first 21,243 rows of `cm.txt`) and link 1 (`revision 1.CMTE_ID → revision 2.CMTE_ID`, 100,000 matched, 0 unmatched) were recorded by run 14. On an isolated copy of that state, the existing tools do the following. Run IDs from 18 on are in that copy; [0010](../plans/active/0010-wallace-investigation-views.md#committee-names-for-result-1-2026-12-23) records how it was made.

| Need | Existing path | Outcome |
| --- | --- | --- |
| Find the reference | `dataset_catalog` | Lists revision 2 with its columns and link 1 with its revisions and counts. It does not list the link's fields or dataset names. |
| Read the names | `dataset_query {revision: 2}` with `WHERE CMTE_ID IN (…)` | Works. Wallace run 27 did this unprompted, reusing revision 2 with no acquisition. The IDs come from `result_page`. |
| Read the names through the link | `table_join {link: 1}` | Pages all 100,000 INDIV rows in source order. It has no key filter, so it is impractical for three IDs. |
| Save result 1 with names | none | `dataset_query` binds one source. The only workaround is retyping result 1's rows as `VALUES` literals over revision 2 (operator run 33, saved result 3 on the copy). The rows look right. The receipt names only revision 2 and states its coverage as "first 21,243 rows of cm.txt". The counts are copied by hand, so nothing links them to result 1 or link 1. That breaks invariants 08, 14, and 15. |
| Refuse a wrong cycle | `table_link` | Refuses 2018 → 2026 (run 30). Only the model protects a lookup query. Asked about a 2018 result, Wallace said the only Committee Master is 2026 and asked before downloading (run 31). In a second run it offered to join the 2026 revision (run 38). |
| Discover the reference unprompted | catalog + preamble | Inconsistent. Starting from result 1, one of two runs resolved the names. Starting from view 69, three of four runs stopped at the IDs, saying a Committee Master join "would be needed". Two runs pointed to or answered from the workaround's result 3 (runs 35 and 37), which shows that a result with a misleading receipt gets reused. |

Saving a labeled graph therefore requires changing the `dataset_query` contract.

Requirements from the request:

- The eight rows keep their state, committee ID, count, and order. The result's coverage is carried forward.
- Unmatched IDs stay visible.
- Two committees with the same name stay distinct.
- The new result's receipt names the original result, the reference revision, and the validated link.
- The join is deterministic and traceable.
- The single-source guard on caller SQL is kept.
- The original result and view are untouched.

## Decision

### A recorded link joins the source to its reference

`dataset_query` gains two arguments, `link` and `on`. `link` takes a recorded link's ID. With it, the relation `dataset` becomes the named source left-joined to the link's right (one-side) revision:

```json
{"revision": 1, "link": 1, "sql": "…"}
{"result": 1, "link": 1, "on": "recipient_committee", "sql": "…"}
```

- **Revision source.** The revision must be the link's left revision. The join key is the link's left field.
- **Result source.** CPM follows `source_result` back to the revision the result was ultimately read from, its *root revision*, and that must be the link's left revision. `on` names the result column that holds the left field's values. It defaults to the left field's name when the result has a column of that name. Its SQL type must match the left field's declared type.

  CPM cannot prove a column was derived from the left field: `recipient_committee` was aliased from `CMTE_ID`. The receipt therefore records the binding as the caller asserted it. The counts below are computed on the result's actual values.
- **Cycle.** Link creation already requires the same cycle and a right-hand key that is unique and complete. Admission also rechecks that the root revision and the reference revision have the same cycle. A 2018 result cannot be read through a 2026 link.
- **No usable link.** Admission fails with an error built from CPM's records: the root revision's dataset and cycle, the datasets that links from the same definition and field resolve to in other cycles, and what is missing. For example: "result 2 derives from revision 3 (`fec_individual_contributions`, cycle 2018). Links from `fec_individual_contributions.CMTE_ID` resolve to `fec_committee_master` (link 1, cycle 2026). No link covers revision 3. A `fec_committee_master` revision for cycle 2018, linked from revision 3, is needed." Nothing is acquired.

### The relation

CPM resolves the tables; the caller names none of them. The executor defines `dataset` in its sandbox before it locks the configuration, then checks the caller's statement with the unchanged guard. The statement may still reference only `dataset`.

- **The source's columns**, unchanged and complete.
- **For a result source, `result_row`**, its 1-based position in saved order. A revision source already has `source_line`.
- **Every column of the reference revision**, prefixed `ref_`, including `ref_source_line`. That line number is the reference record's physical line in its archive, for `fec_source_lines`. An unmatched or empty key leaves the `ref_` columns null.
- **Collisions.** A source column that collides with these names fails admission, and the error names the column.

The link guarantees the right key is unique, so the join keeps exactly one row per source row. `dataset_catalog {link: N}` returns the link's record and the columns of the relation it forms, so Wallace can write a statement without guessing names.

### Whole sources, no new bound

The relation covers every row of its source and the whole reference revision. Nothing is sampled or capped; narrowing is the caller's statement, and the receipt records it. The only bounds are the existing query limits: the timeout, the 1 GB memory limit, the response caps, and the 5,000,000-row and 512 MiB saved-result bounds. A join that exceeds them fails visibly with its code (invariant 16). Changing those limits is a separate decision.

"Whole" means the whole of what is published. A revision published as a prefix stays a prefix, and the existing full-import grant still governs complete publications.

### Receipts and lineage

`output.result.source` holds:

- the source's receipt, as today;
- the link record (ID, both revisions and fields, recorded counts, result digest);
- the reference revision's receipt (cycle, coverage, source SHA-256 and member);
- `on`;
- the relation's counts: rows, matched, unmatched, empty, and up to 20 unmatched keys.

For a revision source these counts are the link's recorded counts, which hold because both revisions are immutable; `table_join {verify: true}` still recomputes its digest. For a result source the executor computes them in the sandbox, in one pass before the statement runs. Unmatched IDs are therefore counted in the receipt whatever the statement does with them.

The coverage note combines both sides, for example: "saved result 1: all 8 rows of a query over first 100,000 rows of itcont.txt (revision 1, cycle 2026); a prefix sample, not the complete cycle; joined by link 1 to first 21,243 rows of cm.txt (revision 2, cycle 2026)".

A saved result records `source_link` in a new nullable `query_results` column, beside `source_revision` or `source_result`. `SavedResult` receipts, `dataset_catalog {result}`, and the result listing show it. A view is then followed to its result, and from there to the input result, the link, the reference revision, and its source lines.

### The graph is inferred, not hard-coded

Wallace writes the statement, the label, and the order. For example:

```sql
SELECT contributor_state, recipient_committee, transaction_count, ref_CMTE_NM,
       coalesce(ref_CMTE_NM || ' (' || recipient_committee || ')',
                recipient_committee || ' (not in revision 2)') AS committee_label
FROM dataset ORDER BY result_row
```

Wallace runs it with `save`, then calls `view_save` with `target: "committee_label"`. The desktop renderer already keys nodes by value and shows the full value in hover text and in the connection table. "NAME (ID)" is therefore unique per committee, and a committee that shares a name with another stays a separate node. `view_save` and the renderer do not change. Result 1 and view 69 are not changed.

### Discovery and the preamble

- **Catalog.** Each link entry in the `dataset_catalog` listing gains its fields, dataset names, and cycle, for example `{"link_id":1, "left":{"revision":1,"dataset":"fec_individual_contributions","field":"CMTE_ID"}, "right":{"revision":2,"dataset":"fec_committee_master","field":"CMTE_ID"}, "cycle":"2026", …}`.
- **Preamble.** It gains facts, not a procedure:
  - a recorded link can be added to a revision or result source to read the revision its key resolves, as `ref_` columns;
  - when no link covers a source, state which dataset and cycle are needed and ask before acquiring it;
  - a source is read whole unless the operator narrows the question.

### Policy

The facts given to `local-queries.star` gain `reference_status`: null without a link, otherwise the reference revision's status, which CPM resolves. `decide` admits a linked query only when that status is `published`. Publication grants are unchanged, and a linked query can neither download nor publish.

## Alternatives considered

- **`result_lookup`, a separate bounded key lookup** (the first draft of this record). It used a fixed CPM-authored join that also composed the label, was capped at 100,000 rows, and saved a new result. Keeping the rows and order held by construction. The human lead chose against it:
  - its fixed statement and label format hard-code what Wallace can infer ([0020](../plans/completed/0020-transient-data-configurable-tools.md));
  - its row cap stops it working over whole data sets;
  - it is a narrower tool than a source that every query, save, and view can use.

  Its guarantees become checks instead. The receipt records the statement and the relation's counts, `result_row` makes order explicit, and verification compares the saved rows with the input.
- **Retype rows as SQL literals** (operator run 33). Rejected. The counts pass through model context, and the receipt names the wrong source and coverage.
- **A key filter on `table_join`.** It makes reading names cheap but saves nothing. It is superseded by `{"revision": N, "link": L}` with a `WHERE` clause.
- **Resolve labels in `view_save` or the renderer.** It puts a join into presentation, gives the desktop a dependency on revisions, and leaves names outside any result Wallace can query.
- **Join a result and a revision in one caller statement.** Rejected. It removes the single-source guard that 0008 and 0009 rely on. Here the join is defined by CPM from a validated link, and the caller still reads one relation.

## Consequences

- Any many-to-one enrichment through a recorded link becomes one ordinary query over the whole source: labels, filtering or grouping by reference fields, and full revisions as well as small results. Saved results and views work on it unchanged.
- **Keeping rows is Wallace's statement, checked rather than enforced.** A statement that drops or reorders rows is visible in its receipt, and the relation's counts are recorded independently. The 0010 verification compares the eight saved rows with result 1.
- A prefix reference leaves IDs unmatched. Those IDs stay in the relation with null `ref_` columns and are counted in the receipt.
- **Contracts that change:**
  - `dataset_query` arguments (`link`, `on`) and its source receipt;
  - `dataset_catalog {link}` detail and the link listing;
  - the executor's `Source`, which gains an optional reference;
  - `query_results.source_link` and its migration;
  - the `reference_status` fact in `local-queries.star`;
  - the preamble.

  `view_save`, `table_link`, and the desktop renderer are unchanged.
- **`table_join` overlaps** `{"revision": N, "link": L}`. Retire it once the launcher and runbooks move (invariant 23); that is a follow-up, not part of this decision.
- **Not covered:**
  - one-to-many reads, for example the donors of a committee;
  - chains of links;
  - the catalog's use of `table` for the dataset name, which models mistake for a SQL table name (runs 14 and 27). The guard's refusal already tells them to read `dataset`.
- **Verification once accepted.** On a fresh isolated copy, repeat the [0010 follow-up](../plans/active/0010-wallace-investigation-views.md#follow-up--committee-names-in-an-existing-result):
  - run the lookup prompt without naming the table, and check that the reference is reused and nothing is acquired;
  - check that the eight counts and their order match result 1;
  - check an unmatched ID, a shared name, and the cycle refusal;
  - run one whole-revision linked query;
  - reopen the new view from the Mac and follow it to its receipt.
