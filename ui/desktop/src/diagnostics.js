// Pure layout and filtering for the diagnostics view. Counts and classes come
// from CPM; nothing here decides what an attempt was.

/** SQLite UTC timestamp to milliseconds. */
const stamp = (text) => Date.parse(`${String(text).replace(' ', 'T')}Z`);

/** Bars for one run, as percentages of that run's own window, in attempt order.
 * Attempts recorded before millisecond times are marked approximate. */
export function lanes(attempts) {
  const spans = attempts.map((attempt) => {
    const exact = Number.isFinite(attempt.started_ms) && Number.isFinite(attempt.finished_ms);
    const start = exact ? attempt.started_ms : stamp(attempt.started_at);
    const end = exact ? attempt.finished_ms : stamp(attempt.finished_at ?? attempt.started_at);
    return { attempt, start, end: Math.max(end, start), exact };
  });
  const from = Math.min(...spans.map((span) => span.start));
  const window = Math.max(1, Math.max(...spans.map((span) => span.end)) - from);
  return spans.map(({ attempt, start, end, exact }) => {
    const left = Math.min(99, ((start - from) / window) * 100);
    return {
      attempt,
      exact,
      left,
      width: Math.min(100 - left, Math.max(1, ((end - start) / window) * 100)),
      took: end - start
    };
  });
}

export function duration({ took, exact }) {
  if (!exact) return took ? `~${Math.round(took / 1000)} s` : '<1 s';
  return took < 1000 ? `${took} ms` : `${(took / 1000).toFixed(1)} s`;
}

/** Whether an attempt passes the view's filter (the same fields CPM exports by). */
export function matches(attempt, filter) {
  return (filter.run == null || attempt.run_id === filter.run)
    && ['tool', 'status', 'outcome', 'class'].every((key) => !filter[key] || attempt[key] === filter[key]);
}

export function totals(tools) {
  const sum = { calls: 0, violations: 0, outcomes: {} };
  for (const tool of tools) {
    sum.calls += tool.calls.length;
    sum.violations += tool.violations.length;
    for (const [outcome, ids] of Object.entries(tool.outcomes)) {
      sum.outcomes[outcome] = (sum.outcomes[outcome] ?? 0) + ids.length;
    }
  }
  return sum;
}
