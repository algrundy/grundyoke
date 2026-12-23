#!/usr/bin/env node
// Imitates the parts of the grundyoke CLI the desktop uses: `wallace` prints
// `Grundyoke run N` on stderr and records the run; `inspect` prints the record.
// The question selects the scenario.
const fs = require('node:fs');
const path = require('node:path');

const args = process.argv.slice(2);
const state = args[args.indexOf('--state') + 1];
const recordFile = (id) => path.join(state, `run-${id}.json`);
const save = (record) => fs.writeFileSync(recordFile(record.run.id), JSON.stringify(record));
const attempt = (id, capability, status, output = null) => ({ id, capability, status, arguments: { link: 2 }, output, decision: 'allowed', started_at: '2026-12-12 18:45:08', finished_at: null });

if (args[2] === 'thread' || args[2] === 'observe') {
  const result = args[3] === 'list' ? { threads: [{ thread_id: 8 }] }
    : ['change','note'].includes(args[3]) ? args.slice(4)
    : args[3] === 'show' ? { thread_id: Number(args[4]), runs: [] }
    : args[3] === 'save-view' ? { chart: args[6], thread_id: Number(args[4]) }
    : JSON.parse(args[4]);
  console.log(JSON.stringify(result));
  process.exit(0);
}

if (args.includes('inspect')) {
  const id = args[args.indexOf('inspect') + 1];
  if (!fs.existsSync(recordFile(id))) {
    process.stderr.write('Error: find run by ID\n');
    process.exit(1);
  }
  const record = JSON.parse(fs.readFileSync(recordFile(id), 'utf8'));
  if (args.includes('--summary')) for (const a of record.attempts) delete a.arguments;
  process.stdout.write(JSON.stringify(record));
  process.exit(0);
}

const question = args[args.length - 1];
if (question === 'nostart') {
  process.stderr.write('Error: another Grundyoke process is using this state directory\n');
  process.exit(1);
}
const id = 7;
// A prompt run joins the thread it names, or starts thread 3 on its model.
fs.writeFileSync(path.join(state, 'last-args.json'), JSON.stringify(args));
const threadAt = args.indexOf('--thread');
const thread = threadAt === -1 ? 3 : Number(args[threadAt + 1]);
const model = args.includes('--model') ? args[args.indexOf('--model') + 1] : 'thread-model';
const run = { id, actor: 'wallace', objective: question, status: 'running', result: null, started_at: '2026-12-12 18:45:08', finished_at: null, thread_id: thread, model };
const record = { run, attempts: [attempt(1, 'dataset_catalog', 'running')], datasets: { revisions: [], links: [] } };
save(record);
process.stderr.write(`Grundyoke run ${id}\nGrundyoke thread ${thread} (${threadAt === -1 ? 'new' : 'continued'}), model ${model}\n`);

if (question === 'answer') {
  setTimeout(() => {
    record.attempts[0].status = 'completed';
    record.attempts.push(attempt(2, 'table_join', 'running'));
    save(record);
  }, 150);
  setTimeout(() => {
    record.attempts[1].status = 'completed';
    run.status = 'completed';
    run.result = JSON.stringify({ answer: 'Link **2** matched 25 of 25.' });
    run.finished_at = '2026-12-12 18:45:20';
    record.datasets.links.push({ link_id: 2, left: { revision: 2, field: 'CMTE_ID' }, right: { revision: 1, field: 'CMTE_ID' }, matched: 25, unmatched: 0, empty: 0, result_digest: 'f4116d7f9af171c0add4d1d2' });
    save(record);
    process.stdout.write(JSON.stringify({ run_id: id, output: { answer: 'Link **2** matched 25 of 25.' } }));
    process.exit(0);
  }, 400);
} else if (question === 'fail') {
  record.attempts[0] = attempt(1, 'fec_import', 'failed', { error: 'read FEC component at target/fec-indiv.component.wasm: No such file or directory (os error 2)' });
  run.status = 'failed';
  run.result = 'the model ended without a final report; inspect this run for the work it committed';
  save(record);
  process.stderr.write(`Error: run ${id}\n\nCaused by:\n    ${run.result}\n`);
  process.exit(1);
} else if (question === 'hang') {
  process.on('SIGTERM', () => {
    run.status = 'cancelled';
    run.result = 'cancelled by the operator (SIGTERM)';
    record.attempts[0].status = 'cancelled';
    record.attempts[0].output = { error: run.result };
    save(record);
    process.stderr.write(`Grundyoke run ${id} cancelled\n`);
    process.exit(143);
  });
  setInterval(() => {}, 1000);
} else if (question === 'stubborn') {
  process.on('SIGTERM', () => {});
  setInterval(() => {}, 1000);
}
