// Filtering and ordering for the table view. It only hides and reorders rows of
// the saved result; it never computes new values.

const number = (value) => (value === null || value === '' ? NaN : Number(value));
const COMPARE = /^\s*(<=|>=|<|>|=)\s*(-?\d+(?:\.\d+)?)\s*$/;

/** Whether one cell passes one filter: a comparison for numbers, else a substring. */
export function matches(value, filter) {
  if (!filter.trim()) return true;
  const comparison = COMPARE.exec(filter);
  if (comparison) {
    const [, operator, wanted] = comparison;
    const found = number(value);
    if (Number.isNaN(found)) return false;
    const limit = Number(wanted);
    return { '<': found < limit, '<=': found <= limit, '>': found > limit, '>=': found >= limit, '=': found === limit }[operator];
  }
  return String(value ?? '').toLowerCase().includes(filter.trim().toLowerCase());
}

/** Rows that match the search (any column) and every column filter. */
export function filterRows(rows, search, filters) {
  const wanted = search.trim().toLowerCase();
  return rows.filter((row) =>
    (!wanted || row.some((value) => String(value ?? '').toLowerCase().includes(wanted))) &&
    row.every((value, column) => matches(value, filters[column] ?? '')));
}

/** A sorted copy. Empty values stay last in both directions. */
export function sortRows(rows, column, descending) {
  if (column == null) return rows;
  const direction = descending ? -1 : 1;
  return [...rows].sort((a, b) => {
    const left = a[column], right = b[column];
    if (left == null || right == null) return (left == null) - (right == null);
    const x = number(left), y = number(right);
    if (!Number.isNaN(x) && !Number.isNaN(y)) return direction * (x - y);
    return direction * String(left).localeCompare(String(right));
  });
}

/** `[source, target, detail]` rows for a graph; rows missing an end are left out. */
export function edges(rows, source, target, detail) {
  return rows
    .map((row) => [row[source], row[target], detail == null ? undefined : row[detail]])
    .filter(([from, to]) => from != null && to != null);
}
