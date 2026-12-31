'use strict';
const assert = require('node:assert/strict');
const test = require('node:test');

const load = () => import('../src/table.js');
const rows = [['ACE', 'MN', '100.50'], ['bolt', 'IA', '-3'], ['Cat', null, '2000']];

test('filters match text, numbers and every column at once', async () => {
  const { filterRows } = await load();
  const names = (search, filters = []) => filterRows(rows, search, filters).map((row) => row[0]);
  assert.deepEqual(names('mn'), ['ACE']);
  assert.deepEqual(names('', ['', '', '> 100']), ['ACE', 'Cat']);
  assert.deepEqual(names('', ['a', '', '<= 100.5']), ['ACE']);
  assert.deepEqual(names('', ['', '', '-3']), ['bolt']);
});

test('sorting is numeric where it can be and keeps empty values last', async () => {
  const { sortRows } = await load();
  assert.deepEqual(sortRows(rows, 2, false).map((row) => row[2]), ['-3', '100.50', '2000']);
  assert.deepEqual(sortRows(rows, 1, true).map((row) => row[1]), ['MN', 'IA', null]);
  assert.equal(sortRows(rows, null, false), rows);
});

test('graph rows need both ends', async () => {
  const { edges } = await load();
  assert.deepEqual(edges(rows, 0, 1, 2), [['ACE', 'MN', '100.50'], ['bolt', 'IA', '-3']]);
});
