const assert = require('node:assert/strict');
const test = require('node:test');
const { validateFilter, validateSelection } = require('../electron/diagnostics-filter.cjs');

test('lanes mark whole-second records as approximate and keep attempt order', async () => {
  const { lanes, duration, matches, totals } = await import('../src/diagnostics.js');
  const [old, timed] = lanes([
    { run_id: 1, tool: 'a', status: 'failed', started_at: '2026-12-27 10:00:00', finished_at: '2026-12-27 10:00:00' },
    { run_id: 1, tool: 'b', status: 'denied', started_at: '2026-12-27 10:00:01', finished_at: '2026-12-27 10:00:01',
      started_ms: Date.parse('2026-12-27T10:00:01.000Z'), finished_ms: Date.parse('2026-12-27T10:00:01.040Z') }
  ]);
  assert.equal(old.exact, false);
  assert.equal(duration(old), '<1 s');
  assert.equal(duration(timed), '40 ms');
  assert.ok(timed.left > old.left && timed.left + timed.width <= 100);
  assert.ok(matches(timed.attempt, { run: 1, status: 'denied' }));
  assert.ok(!matches(old.attempt, { status: 'denied' }));
  assert.deepEqual(totals([{ calls: [1, 2], violations: [2], outcomes: { denied: [2], unclassified: [1] } }]),
    { calls: 2, violations: 1, outcomes: { denied: 1, unclassified: 1 } });
});

test('the export filter accepts only CPM filter fields', () => {
  assert.deepEqual(validateFilter({ run: 2, tool: 'fec_profile', class: '' }), { run: 2, tool: 'fec_profile' });
  assert.throws(() => validateFilter({ state: '/tmp' }));
  assert.deepEqual(validateFilter({ tool: 'functions/run me' }), { tool: 'functions/run me' });
  assert.throws(() => validateFilter({ tool: 'a\nb' }));
  assert.throws(() => validateFilter({ class: 'a b' }));
});

test('lines join only listed calls, and review covers what is ticked, chosen or shown', async () => {
  const { lineagePaths, reviewSelection, utcBound, matches } = await import('../src/diagnostics.js');
  const lane = (id, lineage) => ({ attempt: { attempt_id: id, lineage }, left: 10, width: 20 });
  const boxes = new Map([1, 2].map((id) => [id, { left: 0, top: id * 20, width: 100, height: 10 }]));
  const paths = lineagePaths([lane(1), lane(2, [{ from: 1 }, { from: 1 }, { from: null }, { from: 9 }])], boxes);
  assert.deepEqual(paths.map(({ from, to }) => [from, to]), [[1, 2]]);
  assert.ok(paths[0].d.startsWith('M 30 25 C'));

  const shown = [{ attempt_id: 4 }, { attempt_id: 5 }];
  assert.deepEqual(reviewSelection([7], shown, { run: 2 }), { attempts: [7] });
  assert.deepEqual(reviewSelection([], shown, { run: 2 }), { run: 2 });
  assert.deepEqual(reviewSelection([], shown, { run: 2, class: 'x' }), { attempts: [4, 5] });
  assert.deepEqual(validateSelection({ run: 2 }), { attempts: [], run: 2 });
  assert.throws(() => validateSelection({ attempts: [] }));
  assert.throws(() => validateSelection({ attempts: ['1'] }));

  assert.ok(!matches({ unsourced: 0 }, { unsourced: true }));
  assert.deepEqual(validateFilter({ thread: 3, unsourced: true, search: 'a b', since: '2026-12-29 06:00:00' }),
    { thread: 3, unsourced: true, search: 'a b', since: '2026-12-29 06:00:00' });
  assert.throws(() => validateFilter({ since: 'today' }));
  assert.equal(utcBound(''), undefined);
  assert.equal(Date.parse(`${utcBound('2026-12-29', 1).replace(' ', 'T')}Z`), new Date(2026, 11, 30).getTime());
});
