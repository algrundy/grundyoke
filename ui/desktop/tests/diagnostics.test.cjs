const assert = require('node:assert/strict');
const test = require('node:test');
const { validateFilter } = require('../electron/diagnostics-filter.cjs');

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
