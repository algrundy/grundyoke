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
    && (!filter.unsourced || attempt.unsourced > 0)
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

/** A local calendar date, moved by `days`, as the UTC bound CPM compares with. */
export function utcBound(date, days = 0) {
  const [year, month, day] = String(date ?? '').split('-').map(Number);
  if (!year || !month || !day) return undefined;
  return new Date(year, month - 1, day + days).toISOString().slice(0, 19).replace('T', ' ');
}

/** What "copy for review" covers: the ticked calls; else a whole chosen run
 * when nothing else narrows the list; else the calls shown. */
export function reviewSelection(picked, shown, filter) {
  if (picked.length) return { attempts: picked };
  const narrowed = ['tool', 'status', 'outcome', 'class', 'unsourced'].some((key) => filter[key]);
  if (filter.run != null && !narrowed) return { run: filter.run };
  return { attempts: shown.map((attempt) => attempt.attempt_id) };
}

/** Curves from the bar of the call that returned a value to the bar of each
 * call that used it, for the calls listed together. `boxes` maps an attempt ID
 * to its track's position. */
export function lineagePaths(rows, boxes) {
  const lanes = new Map(rows.map((lane) => [lane.attempt.attempt_id, lane]));
  const paths = [];
  for (const lane of rows) {
    const to = lane.attempt.attempt_id;
    const sources = new Set((lane.attempt.lineage ?? []).map((entry) => entry.from));
    for (const from of sources) {
      const source = lanes.get(from);
      const a = boxes.get(from);
      const b = boxes.get(to);
      if (!source || !a || !b) continue;
      const x1 = a.left + ((source.left + source.width) / 100) * a.width;
      const y1 = a.top + a.height / 2;
      const x2 = b.left + (lane.left / 100) * b.width;
      const y2 = b.top + b.height / 2;
      paths.push({ from, to, d: `M ${x1} ${y1} C ${x1 + 24} ${y1}, ${x2 - 24} ${y2}, ${x2} ${y2}` });
    }
  }
  return paths;
}
