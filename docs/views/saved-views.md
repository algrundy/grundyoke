# Saved views

A view is a picture of a **saved query result**. Wallace runs `dataset_query` with `save`, then `view_save` names the columns to draw. The completed `view_save` attempt is the view. Nothing is recomputed when you open it.

| Kind | Columns | Draws |
|---|---|---|
| `bar` | `label`, `value` (numeric) | One bar per row. Negative values extend left of zero. |
| `connections` | `source`, `target`, optional `detail` | One line per row, plus a table. Equal values in a column are one node. Click a node to filter. |

A result must have 1 to 40 rows (`MAX_VIEW_ROWS`, `crates/sact/src/view.rs`).

## Reading a view

- **Coverage note** (under the title): which rows the result came from. "A prefix sample" means a ranking or total is for those rows only.
- **Open run**: the run that saved it, with the query behind it.
- **"Displaying N of M rows"**: rows with an empty or non-numeric value were left out.

## Limits today

One column per role, two kinds, no table kind. Changes are proposed in [0034](../decisions/0034-gaps-found-dogfooding.md).

## Code

Checks: `crates/cpm/src/views.rs`. Contract: `crates/sact/src/view.rs`. Drawing: `ViewsPane.svelte`, `ConnectionGraph.svelte`. Tool behavior: [queries runbook](../runbooks/components/queries.md#saved-views).
