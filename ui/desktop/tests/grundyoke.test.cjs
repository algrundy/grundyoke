const assert = require('node:assert/strict');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const test = require('node:test');
const { GrundyokeRuns, validQuestion, validRunId } = require('../electron/grundyoke.cjs');
const { fileForRequest } = require('../electron/assets.cjs');

const binary = path.join(__dirname, 'fixtures', 'fake-grundyoke.cjs');

function harness(options = {}) {
  const state = fs.mkdtempSync(path.join(os.tmpdir(), 'grundyoke-desktop-'));
  const events = [];
  let resolveFinished;
  const finished = new Promise((resolve) => { resolveFinished = resolve; });
  const waiters = [];
  const runs = new GrundyokeRuns({ binary, state, model: 'test-model', fullImport: false }, (event) => {
    events.push(event);
    if (event.type === 'finished') resolveFinished(event);
    for (const waiter of waiters.splice(0)) waiter();
  }, { pollMs: 40, graceMs: 300, ...options });
  const until = async (predicate) => {
    while (!predicate()) await new Promise((resolve) => waiters.push(resolve));
  };
  return { runs, events, finished, until };
}

test('a question reports its run, the active tool, and the recorded answer', async () => {
  const { runs, events, finished } = harness();
  runs.ask('answer');
  assert.throws(() => runs.ask('again'), /already working/);
  const done = await finished;
  assert.deepEqual(events[0].type, 'started');
  assert.ok(events.some((event) => event.type === 'run' && event.runId === 7));
  const tools = events.filter((event) => event.type === 'activity' && event.attempt).map((event) => event.attempt.capability);
  assert.ok(tools.includes('dataset_catalog'), `saw ${tools}`);
  assert.equal(done.status, 'completed');
  assert.equal(done.runId, 7);
  assert.equal(done.answer, 'Link **2** matched 25 of 25.');
  assert.equal(done.receipt.attempts.length, 2);
  assert.equal(done.receipt.attempts[0].arguments, '{"link":2}');
  assert.equal(done.receipt.links[0].digest, 'f4116d7f9af171c0add4d1d2');
  assert.equal(runs.active, null);
});

test('a window keeps its questions in one thread', async () => {
  const { runs, events, until } = harness();
  const finishedCount = () => events.filter((event) => event.type === 'finished').length;
  assert.equal(runs.status().thread, null);
  runs.ask('answer');
  await until(() => finishedCount() === 1);
  let args = JSON.parse(fs.readFileSync(path.join(runs.config.state, 'last-args.json'), 'utf8'));
  assert.deepEqual(args.slice(-4), ['--model', 'test-model', '--', 'answer']);
  assert.ok(events.some((event) => event.type === 'thread' && event.threadId === 3));
  assert.equal(runs.status().thread, 3);
  const first = events.find((event) => event.type === 'finished');
  assert.equal(first.receipt.threadId, 3);
  assert.equal(first.receipt.model, 'test-model');

  runs.ask('answer');
  await until(() => finishedCount() === 2);
  args = JSON.parse(fs.readFileSync(path.join(runs.config.state, 'last-args.json'), 'utf8'));
  assert.deepEqual(args.slice(-4), ['--thread', '3', '--', 'answer']);
  assert.equal(args.includes('--model'), false, 'a joined run uses the thread profile');
  const second = events.filter((event) => event.type === 'finished')[1];
  assert.equal(second.receipt.threadId, 3);
  assert.equal(second.receipt.model, 'thread-model');
});

test('cancel stops the run and shows the outcome CPM recorded', async () => {
  const { runs, events, finished, until } = harness();
  runs.ask('hang');
  await until(() => events.some((event) => event.type === 'activity'));
  assert.equal(runs.cancel(), true);
  const done = await finished;
  assert.ok(events.some((event) => event.type === 'cancelling'));
  assert.equal(done.status, 'cancelled');
  assert.equal(done.error, 'cancelled by the operator (SIGTERM)');
  assert.equal(done.receipt.attempts[0].status, 'cancelled');
  assert.equal(runs.cancel(), false);
});

test('a failure surfaces the recorded error, the failed attempt, and the run ID', async () => {
  const { runs, finished } = harness();
  runs.ask('fail');
  const done = await finished;
  assert.equal(done.status, 'failed');
  assert.equal(done.runId, 7);
  assert.match(done.error, /ended without a final report/);
  assert.match(done.receipt.attempts[0].error, /fec-indiv\.component\.wasm/);
});

test('a process that never starts a run reports Grundyoke\'s error', async () => {
  const { runs, finished } = harness();
  runs.ask('nostart');
  const done = await finished;
  assert.equal(done.status, 'failed');
  assert.equal(done.runId, null);
  assert.match(done.error, /another Grundyoke process/);
});

test('a run that ignores cancellation is killed and reported as unrecorded', async () => {
  const { runs, events, finished, until } = harness();
  runs.ask('stubborn');
  await until(() => events.some((event) => event.type === 'run'));
  runs.cancel();
  const done = await finished;
  assert.equal(done.status, 'stopped');
  assert.match(done.error, /records run 7 as interrupted/);
});

test('reopening reads the run from the record', async () => {
  const { runs, finished } = harness();
  runs.ask('answer');
  await finished;
  const receipt = await runs.open('7');
  assert.equal(receipt.status, 'completed');
  assert.equal(receipt.answer, 'Link **2** matched 25 of 25.');
  assert.equal(receipt.objective, 'answer');
  await assert.rejects(runs.open(99), /find run by ID/);
});

test('an interrupted run explains its missing outcome', () => {
  const { receipt } = require('../electron/grundyoke.cjs');
  const recorded = receipt({ run: { id: 2, objective: 'q', status: 'interrupted', result: null }, attempts: [], datasets: {} });
  assert.match(recorded.error, /stopped without recording an outcome/);
});

test('inputs are validated before reaching Grundyoke', () => {
  assert.throws(() => validQuestion('   '), /Type a question/);
  assert.throws(() => validQuestion('x'.repeat(12001)), /limited/);
  assert.throws(() => validQuestion({}), /text/);
  assert.equal(validRunId(' 12 '), 12);
  for (const bad of ['0', '-1', '1.5', 'abc', '', 1.5, null, '1; rm']) assert.throws(() => validRunId(bad), /positive run ID/);
});

test('the protocol serves only files inside the bundle', () => {
  const root = fs.mkdtempSync(path.join(os.tmpdir(), 'grundyoke-bundle-'));
  fs.writeFileSync(path.join(root, 'index.html'), '<!doctype html>');
  fs.mkdirSync(path.join(root, 'assets'));
  fs.writeFileSync(path.join(root, 'assets', 'app.js'), '');
  assert.equal(fileForRequest(root, 'grundyoke://app/'), path.join(root, 'index.html'));
  assert.equal(fileForRequest(root, 'grundyoke://app/assets/app.js'), path.join(root, 'assets', 'app.js'));
  assert.equal(fileForRequest(root, 'grundyoke://app/assets/missing.js'), null);
  // Dot segments are normalized by the URL parser and stay inside the bundle.
  assert.equal(fileForRequest(root, 'grundyoke://app/%2e%2e/%2e%2e/etc/passwd'), path.join(root, 'index.html'));
  // An encoded slash would escape after decoding, so it is refused.
  assert.equal(fileForRequest(root, 'grundyoke://app/..%2f..%2fetc%2fpasswd'), null);
  assert.equal(fileForRequest(root, 'grundyoke://other/index.html'), null);
  assert.equal(fileForRequest(root, 'file:///etc/passwd'), null);
});

test('select and continue a saved thread and save its summary', async () => {
  const { runs, finished } = harness();
  const id = (await runs.listThreads()).threads[0].thread_id;
  assert.equal((await runs.openThread(id)).thread_id, 8);
  runs.selectThread(id);
  runs.ask('answer');
  assert.equal((await finished).receipt.threadId, 8);
  assert.deepEqual(await runs.listViews(9, id), { before: 9, thread: 8 });
  assert.deepEqual(await runs.saveThreadView(id, 'tool'), { chart: 'tool', thread_id: 8 });
  assert.equal(runs.selectThread(null), null);
});

test('directory and timeline follow cursors, restore failures and group by owner', async () => {
  const { directory, timeline, conversation, groupedViews } = await import('../src/threads.js');
  const bridge = {
    listThreads: async before => ({
      threads: [{ thread_id: before ? 1 : 2, last_activity: before ? '2026-12-23' : '2026-12-22' }],
      unthreaded: { runs: 16 }, next_before: before ? null : 2
    }),
    openThread: async (id, offset) => ({ runs: [offset], next_run_offset: offset ? null : 1 })
  };
  assert.equal((await directory(bridge)).threads[0].thread_id, 1);
  assert.deepEqual((await timeline(bridge, 1)).runs, [0, 1]);
  const messages = conversation([{ runId: 1, objective: 'prompt', status: 'failed', error: 'failure' }]);
  assert.equal(messages[0].text, 'prompt');
  assert.equal(messages[1].error, 'failure');
  assert.deepEqual(groupedViews([{ thread_id: null }, { thread_id: 2 }], 2).map(([id]) => id), [2, null]);
});

test('edit only changed profile fields and labels with literal CLI arguments', async () => {
  const { threadChanges } = await import('../src/threads.js');
  const { validateChange } = require('../electron/thread-change.cjs');
  const report = { title: 'Title', profile: { document: { model: 'old' } }, labels: ['one, two', 'remove'] };
  assert.deepEqual(threadChanges(report, 'Title', 'old', 'one, two\nremove'), {});
  const changes = threadChanges(report, '-title', 'qwen3:32b-8k', 'one, two\n-label\n-label');
  const { runs } = harness();
  assert.deepEqual(await runs.changeThread(8, validateChange(changes)), [
    '8', '--title=-title', '--model=qwen3:32b-8k', '--add-label=-label', '--remove-label=remove'
  ]);
  for (const bad of [{}, { model: '--help' }, { model: 'x y' }, { title: '' }, { add_labels: 'x' }, { actor: 'wallace' }]) {
    assert.throws(() => validateChange(bad));
  }
});

test('notes and profiles stay literal and a rerun sends only its source ID', async () => {
  const { runs, finished } = harness();
  const { validateChange } = require('../electron/thread-change.cjs');
  const budgets = { full: 0, reduced: 500, notes: 600 };
  const temperament = 'version = 1\nalpha = 2.0';
  assert.throws(() => validateChange({ budgets: { ...budgets, notes: -1 } }));
  assert.throws(() => validateChange({ temperament: 'a\0b' }));
  assert.deepEqual(await runs.changeThread(8, validateChange({ budgets, temperament })),
    ['8', '--budgets=' + JSON.stringify(budgets), '--temperament-toml=' + temperament]);
  assert.deepEqual(await runs.note(8, '--literal', 4), ['8', '--supersedes', '4', '--', '--literal']);
  runs.ask('original', 3);
  await finished;
  const args = JSON.parse(fs.readFileSync(path.join(runs.config.state, 'last-args.json')));
  assert.deepEqual(args.slice(2), ['wallace', '--rerun', '3']);
});
