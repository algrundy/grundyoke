'use strict';
const assert = require('node:assert/strict');
const test = require('node:test');
const { coverage } = require('../electron/coverage.cjs');
const { receipt } = require('../electron/grundyoke.cjs');

const done = (capability, result) => ({ capability, status: 'completed', output: { attempt_id: 1, result } });
const texts = (attempts) => coverage(attempts).map((line) => line.text);
const sample = 'first 100,000 rows of itcont.txt (revision 1, cycle 2024); a prefix sample, not the complete cycle';

test('a query over a sample says so, and repeated queries say it once', () => {
  const query = done('dataset_query', { coverage_note: sample, truncated: false, row_count: 1 });
  assert.deepEqual(coverage([query, query]), [{ text: sample, partial: true }]);
  const whole = 'all 40 rows of cm.txt (revision 2, cycle 2024)';
  assert.deepEqual(coverage([done('view_save', { coverage_note: whole })]), [{ text: whole, partial: false }]);
});

test('cut output and unmatched rows are partial; a saved result is not cut', () => {
  const cut = { coverage_note: 'all 3 rows', truncated: true, row_count: 100, matches: { unmatched: 2, rows: 9 } };
  assert.deepEqual(texts([done('dataset_query', cut)]), [
    'Query output was cut at 100 rows',
    '2 of 9 rows had no match in the linked table',
    'all 3 rows'
  ]);
  assert.equal(coverage([done('dataset_query', { ...cut, saved: {}, matches: undefined })]).length, 1);
});

test('a page of a saved result names the rows that were read', () => {
  const page = { coverage_note: 'saved result 4: all 80 rows', result_id: 4, offset: 50, next_offset: null, rows_total: 80, rows: Array(30).fill([]) };
  assert.equal(texts([done('result_page', page)])[0], 'Read rows 51–80 of 80 in saved result 4');
});

test('search coverage reports pages that could not be searched', () => {
  const search = { coverage: { documents: 2, pages: 70, pages_without_text: 3 }, has_more: true };
  assert.deepEqual(texts([done('artifact_search', search)]), [
    '3 pages had no text and could not be searched',
    'A search had more matches than it returned',
    'Searched 2 documents (70 pages) extracted in this thread'
  ]);
  assert.match(texts([done('artifact_search', { coverage: { documents: 0, pages: 0 } })])[0], /Searched no documents/);
});

test('page reads collapse to one line per document', () => {
  const read = (page, start, next_offset) => done('artifact_read', { text_digest: 'sha256:abcdef0123456789', page, start, next_offset });
  assert.deepEqual(texts([read(1, 0, null), read(2, 0, 500), read(2, 500, null), read(3, 0, null), read(7, 0, null)]),
    ['Read pages 1–3, 7 of document abcdef01']);
  assert.match(texts([read(4, 0, 4000)])[0], /page 4 of document abcdef01, some only in part/);
});

test('failed, denied and unrelated attempts add nothing', () => {
  assert.deepEqual(coverage([
    { capability: 'dataset_query', status: 'failed', output: { error: 'x' } },
    done('dataset_catalog', { coverage_note: sample }),
    done('toString', { coverage_note: sample })
  ]), []);
});

test('the receipt carries coverage from the report', () => {
  const rec = receipt({
    run: { id: 1, objective: 'q', status: 'completed', result: '{"answer":"a"}' },
    attempts: [{ id: 1, arguments: {}, ...done('dataset_query', { coverage_note: sample }) }],
    datasets: {}
  });
  assert.equal(rec.coverage[0].text, sample);
});
