// Follow CPM's ID cursor before ordering the complete directory by activity.
export async function directory(bridge) {
  const threads = [];
  let page;
  do {
    page = await bridge.listThreads(page?.next_before);
    threads.push(...page.threads);
  } while (page.next_before);
  threads.sort((a, b) => b.last_activity.localeCompare(a.last_activity)
    || (b.latest_run?.run_id ?? 0) - (a.latest_run?.run_id ?? 0) || b.thread_id - a.thread_id);
  return { threads, count: page.unthreaded.runs };
}

export async function timeline(bridge, id) {
  const runs = [];
  let page;
  do {
    page = await bridge.openThread(id, page?.next_run_offset ?? 0);
    runs.push(...page.runs);
  } while (page.next_run_offset != null);
  return { ...page, runs };
}

export function conversation(receipts) {
  return receipts.flatMap(receipt => [
    { id: 'q' + receipt.runId, role: 'user', text: receipt.objective, at: receipt.startedAt },
    { id: 'a' + receipt.runId, role: 'assistant', at: receipt.finishedAt, runId: receipt.runId,
      status: receipt.status, text: receipt.answer, error: receipt.error, receipt, reopened: true }
  ]);
}

export function groupedViews(views, current) {
  const groups = new Map();
  if (current) groups.set(current, []);
  for (const view of views) {
    const id = view.thread_id ?? null;
    if (!groups.has(id)) groups.set(id, []);
    groups.get(id).push(view);
  }
  return [...groups];
}

// Send only differences. CPM rejects redundant events and commits all changes together.
export function threadChanges(report, title, model, labels) {
  const changes = {};
  const next = [...new Set(labels.split('\n').map(label => label.trim()).filter(Boolean))];
  const add = next.filter(label => !report.labels.includes(label));
  const remove = report.labels.filter(label => !next.includes(label));
  if (add.length) changes.add_labels = add;
  if (remove.length) changes.remove_labels = remove;
  if (title.trim() !== (report.title ?? '')) changes.title = title.trim();
  if (model.trim() !== report.profile.document.model) changes.model = model.trim();
  return changes;
}
