'use strict';

// What the data behind an answer covered (decision 0034, D2), read from the
// run's recorded tool outputs. The model's prose is never consulted.

const count = (value) => Number(value).toLocaleString('en-US');
const plural = (value, word) => `${count(value)} ${word}${Number(value) === 1 ? '' : 's'}`;
const SAMPLE = /prefix sample/i;

function noteLine(note) {
  return typeof note === 'string' && note ? [{ text: note, partial: SAMPLE.test(note) }] : [];
}

const READERS = {
  dataset_query(result) {
    const lines = noteLine(result.coverage_note);
    // A saved result keeps every row; only an unsaved answer is cut.
    if (result.truncated && !result.saved) {
      lines.push({ text: `Query output was cut at ${plural(result.row_count, 'row')}`, partial: true });
    }
    if (result.matches?.unmatched > 0) {
      lines.push({
        text: `${count(result.matches.unmatched)} of ${plural(result.matches.rows, 'row')} had no match in the linked table`,
        partial: true
      });
    }
    return lines;
  },
  result_page(result) {
    const lines = noteLine(result.coverage_note);
    if (result.offset > 0 || result.next_offset != null) {
      const shown = result.rows?.length ?? 0;
      lines.push({
        text: shown
          ? `Read rows ${count(result.offset + 1)}–${count(result.offset + shown)} of ${count(result.rows_total)} in saved result ${result.result_id}`
          : `Read no rows of saved result ${result.result_id}: the page started past its end`,
        partial: true
      });
    }
    return lines;
  },
  view_save: (result) => noteLine(result.coverage_note),
  view_catalog: (result) => noteLine(result.coverage_note),
  table_join(result) {
    if (!Array.isArray(result.rows)) return [];
    return [{
      text: `Read ${plural(result.rows.length, 'joined row')} of link ${result.link_id}, starting at row ${count((result.offset ?? 0) + 1)} of ${count(result.left_rows)}`,
      partial: result.rows.length < result.left_rows
    }];
  },
  fec_profile(result) {
    if (result.complete !== false) return [];
    return [{ text: `Profiled the first ${plural(result.rows, 'record')} of ${result.member}, not the whole file`, partial: true }];
  },
  fec_source_lines(result) {
    if (!Array.isArray(result.lines)) return [];
    return [{ text: `Read ${plural(result.lines.length, 'source line')} of ${result.member}`, partial: true }];
  },
  sec_company_concept(result) {
    const shown = result.observations?.length ?? 0;
    if (!(result.matched > shown)) return [];
    return [{ text: `SEC had ${count(result.matched)} matching facts; only the first ${count(shown)} were read`, partial: true }];
  },
  artifact_search(result) {
    const scanned = result.coverage;
    if (!scanned) return [];
    const lines = [{
      text: scanned.documents
        ? `Searched ${plural(scanned.documents, 'document')} (${plural(scanned.pages, 'page')}) extracted in this thread`
        : 'Searched no documents: none is extracted in this thread',
      partial: !scanned.documents
    }];
    if (scanned.pages_without_text > 0) {
      lines.push({ text: `${plural(scanned.pages_without_text, 'page')} had no text and could not be searched`, partial: true });
    }
    if (result.has_more) lines.push({ text: 'A search had more matches than it returned', partial: true });
    return lines;
  }
};

/** Pages read per document, so twenty reads become one line each. */
function documentLines(reads) {
  const documents = new Map();
  for (const read of reads) {
    const seen = documents.get(read.text_digest) ?? { pages: new Set(), cut: new Map() };
    seen.pages.add(read.page);
    // A page is read in part until some read reaches its end and another
    // (or the same one) began at its start.
    const page = seen.cut.get(read.page) ?? { start: false, end: false };
    page.start ||= read.start === 0;
    page.end ||= read.next_offset == null;
    seen.cut.set(read.page, page);
    documents.set(read.text_digest, seen);
  }
  return [...documents].map(([digest, seen]) => {
    const pages = [...seen.pages].sort((a, b) => a - b);
    const part = [...seen.cut.values()].some((page) => !(page.start && page.end));
    const id = String(digest).replace(/^sha256:/, '').slice(0, 8);
    return {
      text: `Read ${pages.length === 1 ? 'page' : 'pages'} ${ranges(pages)} of document ${id}${part ? ', some only in part' : ''}`,
      partial: true
    };
  });
}

function ranges(numbers) {
  const out = [];
  for (const number of numbers) {
    const last = out.at(-1);
    if (last && number === last[1] + 1) last[1] = number;
    else out.push([number, number]);
  }
  return out.map(([from, to]) => (from === to ? `${from}` : `${from}–${to}`)).join(', ');
}

/**
 * One line per distinct statement, partial ones first. An empty list means no
 * completed tool in this run read rows or document text.
 */
function coverage(attempts) {
  const lines = [];
  const reads = [];
  for (const attempt of attempts ?? []) {
    const result = attempt.output?.result;
    if (attempt.status !== 'completed' || !result || typeof result !== 'object') continue;
    if (attempt.capability === 'artifact_read') reads.push(result);
    else if (Object.hasOwn(READERS, attempt.capability)) lines.push(...READERS[attempt.capability](result));
  }
  lines.push(...documentLines(reads));
  const distinct = [...new Map(lines.map((line) => [line.text, line])).values()];
  return distinct.sort((a, b) => Number(b.partial) - Number(a.partial));
}

module.exports = { coverage };
