const assert = require('node:assert/strict');
const fs = require('node:fs');
const http = require('node:http');
const os = require('node:os');
const path = require('node:path');
const test = require('node:test');
const { RemoteGrundyokeRuns, validateRemoteUrl, loadBearerToken } = require('../electron/remote.cjs');
const { receipt } = require('../electron/grundyoke.cjs');

const TOKEN = 'a'.repeat(64);

function makeTokenFile(mode = 0o600) {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'grundyoke-remote-test-'));
  const file = path.join(dir, 'serve.token');
  fs.writeFileSync(file, `${TOKEN}\n`, { mode });
  fs.chmodSync(file, mode);
  return file;
}

function createFakeServer() {
  const state = {
    activeRunId: null,
    activeState: null,
    cancelRequests: [],
    runs: new Map(),
    sseClients: new Set(),
    bodies: [],
    nextId: 1
  };

  function sendSse(res, event, data) {
    res.write(`event: ${event}\ndata: ${JSON.stringify(data)}\n\n`);
  }

  function broadcast(event, data) {
    for (const res of [...state.sseClients]) {
      sendSse(res, event, data);
      if (event === 'terminal') {
        res.end();
        state.sseClients.delete(res);
      }
    }
  }

  const server = http.createServer((req, res) => {
    if (req.headers.authorization !== `Bearer ${TOKEN}`) {
      res.writeHead(401, { 'Content-Type': 'application/json' });
      res.end(JSON.stringify({ code: 'unauthorized', error: 'missing or invalid bearer token' }));
      return;
    }

    const url = new URL(req.url, 'http://127.0.0.1');

    if (req.method === 'GET' && url.pathname === '/health') {
      res.writeHead(200, { 'Content-Type': 'application/json' });
      res.end(JSON.stringify({
        status: 'ok',
        draining: false,
        model: 'qwen3.5:9b',
        allow_full_import: false,
        busy: state.activeRunId !== null,
        active_run_id: state.activeRunId,
        active_state: state.activeState
      }));
      return;
    }

    if (req.method === 'GET' && url.pathname === '/runs') {
      const runs = [...state.runs.values()].reverse().map((r) => ({
        run_id: r.run.id,
        actor: 'wallace',
        status: r.run.status,
        objective: r.run.objective,
        started_at: r.run.started_at,
        finished_at: r.run.finished_at,
        attempts: r.attempts.length,
        latest_attempt: null
      }));
      res.writeHead(200, { 'Content-Type': 'application/json' });
      res.end(JSON.stringify({ as_of: '2026-12-22 21:00:00', timezone: 'UTC', runs, next_before: null }));
      return;
    }

    if (url.pathname.startsWith('/threads') || url.pathname === '/views') {
      let raw = '';
      req.on('data', chunk => { raw += chunk; });
      req.on('end', () => {
        res.writeHead(200, { 'Content-Type': 'application/json' });
        res.end(JSON.stringify({ path: req.url, args: raw ? JSON.parse(raw) : null }));
      });
      return;
    }
    if (req.method === 'POST' && url.pathname === '/runs') {
      let raw = '';
      req.on('data', (chunk) => { raw += chunk; });
      req.on('end', () => {
        if (state.activeRunId !== null) {
          res.writeHead(409, { 'Content-Type': 'application/json' });
          res.end(JSON.stringify({
            code: 'busy',
            error: `run ${state.activeRunId} is already running on this runtime`,
            active_run_id: state.activeRunId,
            active_state: state.activeState
          }));
          return;
        }
        const body = JSON.parse(raw);
        state.bodies.push(body);
        const id = state.nextId++;
        const report = {
          run: {
            id,
            actor: 'wallace',
            objective: body.objective,
            full_granted: false,
            status: 'running',
            result: null,
            started_at: '2026-12-22 21:00:00',
            finished_at: null,
            thread_id: body.thread ?? 5,
            model: body.model ?? 'qwen3.5:9b'
          },
          attempts: [],
          datasets: { revisions: [], links: [] }
        };
        state.runs.set(id, report);
        state.activeRunId = id;
        state.activeState = 'running';
        res.writeHead(201, { 'Content-Type': 'application/json' });
        res.end(JSON.stringify({ run_id: id, status: 'running', snapshot: report }));
      });
      return;
    }

    const eventsMatch = /^\/runs\/(\d+)\/events$/.exec(url.pathname);
    if (req.method === 'GET' && eventsMatch) {
      const id = Number(eventsMatch[1]);
      const report = state.runs.get(id);
      if (!report) {
        res.writeHead(404, { 'Content-Type': 'application/json' });
        res.end(JSON.stringify({ code: 'not_found', error: `no run ${id}` }));
        return;
      }
      res.writeHead(200, { 'Content-Type': 'text/event-stream', 'Cache-Control': 'no-cache' });
      const activeAttempt = report.attempts.find((a) => a.status === 'running') || null;
      const payload = {
        run_id: id,
        status: report.run.status,
        cancelling: state.activeState === 'cancelling',
        active_attempt: activeAttempt && { id: activeAttempt.id, capability: activeAttempt.capability, status: activeAttempt.status },
        attempt_count: report.attempts.length,
        report
      };
      sendSse(res, 'snapshot', payload);
      if (report.run.status !== 'running') {
        sendSse(res, 'terminal', payload);
        res.end();
        return;
      }
      state.sseClients.add(res);
      req.on('close', () => state.sseClients.delete(res));
      return;
    }

    const cancelMatch = /^\/runs\/(\d+)\/cancel$/.exec(url.pathname);
    if (req.method === 'POST' && cancelMatch) {
      const id = Number(cancelMatch[1]);
      state.cancelRequests.push(id);
      state.activeState = 'cancelling';
      res.writeHead(202, { 'Content-Type': 'application/json' });
      res.end(JSON.stringify({ run_id: id, status: 'cancelling', accepted: true }));
      const report = state.runs.get(id);
      broadcast('cancelling', { run_id: id, status: 'running', cancelling: true, active_attempt: null, attempt_count: report.attempts.length, report });
      setTimeout(() => {
        report.run.status = 'cancelled';
        report.run.result = 'cancelled by the operator (SIGTERM)';
        report.run.finished_at = '2026-12-22 21:00:05';
        state.activeRunId = null;
        state.activeState = null;
        broadcast('terminal', { run_id: id, status: 'cancelled', cancelling: false, active_attempt: null, attempt_count: report.attempts.length, report });
      }, 30);
      return;
    }

    const getMatch = /^\/runs\/(\d+)$/.exec(url.pathname);
    if (req.method === 'GET' && getMatch) {
      const id = Number(getMatch[1]);
      const report = state.runs.get(id);
      if (!report) {
        res.writeHead(404, { 'Content-Type': 'application/json' });
        res.end(JSON.stringify({ code: 'not_found', error: `no run ${id}` }));
        return;
      }
      res.writeHead(200, { 'Content-Type': 'application/json' });
      res.end(JSON.stringify(report));
      return;
    }

    res.writeHead(404);
    res.end();
  });

  return new Promise((resolve) => {
    server.listen(0, '127.0.0.1', () => {
      const { port } = server.address();
      resolve({
        url: `http://127.0.0.1:${port}`,
        state,
        broadcast,
        close: () => new Promise((done) => server.close(done))
      });
    });
  });
}

test('validateRemoteUrl enforces loopback HTTP or HTTPS and forbids embedded credentials', () => {
  assert.equal(validateRemoteUrl('http://127.0.0.1:4810/'), 'http://127.0.0.1:4810');
  assert.equal(validateRemoteUrl('http://[::1]:4810'), 'http://[::1]:4810');
  assert.equal(validateRemoteUrl('https://grundyoke.example.test/api/'), 'https://grundyoke.example.test/api');
  assert.throws(() => validateRemoteUrl('http://192.168.0.73:4810'), /loopback/);
  assert.throws(() => validateRemoteUrl('http://user:pass@127.0.0.1:4810'), /credentials/);
  assert.throws(() => validateRemoteUrl('not-a-url'), /invalid/);
});

test('loadBearerToken rejects group/world-readable files and accepts mode 0600', () => {
  const loose = makeTokenFile(0o644);
  assert.throws(() => loadBearerToken({ remoteTokenFile: loose }), /0600/);
  const strict = makeTokenFile(0o600);
  assert.equal(loadBearerToken({ remoteTokenFile: strict }), TOKEN);
});

test('remote disconnect does not cancel the run; reopening attaches and sees completion and receipts', async () => {
  const fake = await createFakeServer();
  const tokenFile = makeTokenFile(0o600);
  try {
    const eventsA = [];
    const clientA = new RemoteGrundyokeRuns(
      { mode: 'remote', remoteUrl: fake.url, remoteTokenFile: tokenFile, model: '' },
      (event) => eventsA.push(event),
      { reconnectMs: 50 }
    );

    const statusA = await clientA.status();
    assert.equal(statusA.ready, true);
    assert.equal(statusA.mode, 'remote');
    assert.equal(statusA.model, 'qwen3.5:9b');
    assert.equal(JSON.stringify(statusA).includes(TOKEN), false, 'token must never leak in status()');

    // Submit run 1 from Client A.
    const started = await clientA.ask('Convert CSV artifact');
    assert.equal(started.runId, 1);

    // Wait briefly for SSE connect.
    await new Promise((r) => setTimeout(r, 40));

    // Close Client A mid-run: MUST NOT cancel run 1 on the server.
    await clientA.shutdown();
    assert.deepEqual(fake.state.cancelRequests, []);
    assert.equal(fake.state.activeRunId, 1);

    // Reopen as Client B while run 1 is still active.
    const eventsB = [];
    let resolveDone;
    const donePromise = new Promise((r) => { resolveDone = r; });
    const clientB = new RemoteGrundyokeRuns(
      { mode: 'remote', remoteUrl: fake.url, remoteTokenFile: tokenFile, model: '' },
      (event) => {
        eventsB.push(event);
        if (event.type === 'finished') resolveDone(event);
      },
      { reconnectMs: 50 }
    );

    const statusB = await clientB.status();
    assert.equal(statusB.active.runId, 1);
    assert.equal(statusB.active.question, 'Convert CSV artifact');

    // A second submission while active receives a clear busy error.
    await assert.rejects(() => clientB.ask('Second overlapping question'), /already working/);

    // Complete run 1 on server with a component receipt.
    const report = fake.state.runs.get(1);
    report.attempts.push({
      id: 1,
      capability: 'virgil_csv-to-json',
      status: 'completed',
      arguments: { input: 'blake3:decd180d5b6ad807aebaee4465d9c48c4203e9ef2641fbbd77e32a428064e06c' },
      decision: 'allowed',
      output: {
        attempt_id: 1,
        receipt: {
          release: { component_id: 'virgil.csv-to-json', version: '0.2.0', abi: 'grundy:capability@1.0.0' },
          input: { digest: 'blake3:decd180d5b6ad807aebaee4465d9c48c4203e9ef2641fbbd77e32a428064e06c', contract: 'records.csv' },
          outputs: [{ digest: 'blake3:06cd4767', contract: 'records.csv.json', emitted_records: 2, bytes: 42 }],
          fuel_consumed: 17870
        }
      },
      started_at: '2026-12-22 21:00:01',
      finished_at: '2026-12-22 21:00:02'
    });
    report.run.status = 'completed';
    report.run.result = JSON.stringify({ answer: 'Converted to blake3:06cd4767 (2 records).' });
    report.run.finished_at = '2026-12-22 21:00:03';
    fake.state.activeRunId = null;
    fake.state.activeState = null;

    await new Promise((r) => setTimeout(r, 40));
    fake.broadcast('terminal', { run_id: 1, status: 'completed', cancelling: false, active_attempt: null, attempt_count: 1, report });

    const done = await donePromise;
    assert.equal(done.status, 'completed');
    assert.equal(done.runId, 1);
    assert.match(done.answer, /blake3:06cd4767/);
    assert.ok(done.receipt.attempts[0].evidence.some((e) => e.label === 'Output' && e.digest === 'blake3:06cd4767'));

    // Listing runs and reopening by ID work after completion.
    const listed = await clientB.listRuns();
    assert.equal(listed.runs.length, 1);
    assert.equal(listed.runs[0].run_id, 1);
    const reopened = await clientB.open(1);
    assert.equal(reopened.status, 'completed');
    assert.equal(reopened.attempts[0].evidence[0].label, 'Release');

    await clientB.shutdown();
  } finally {
    await fake.close();
  }
});

test('explicit remote cancel sends POST /runs/{id}/cancel and receives terminal cancelled state', async () => {
  const fake = await createFakeServer();
  const tokenFile = makeTokenFile(0o600);
  try {
    let resolveDone;
    const donePromise = new Promise((r) => { resolveDone = r; });
    const events = [];
    const client = new RemoteGrundyokeRuns(
      { mode: 'remote', remoteUrl: fake.url, remoteTokenFile: tokenFile, model: '' },
      (event) => {
        events.push(event);
        if (event.type === 'finished') resolveDone(event);
      },
      { reconnectMs: 50 }
    );

    await client.ask('Run to cancel');
    await new Promise((r) => setTimeout(r, 40));
    const accepted = await client.cancel();
    assert.equal(accepted, true);
    assert.deepEqual(fake.state.cancelRequests, [1]);

    const done = await donePromise;
    assert.equal(done.status, 'cancelled');
    assert.match(done.error, /cancelled by the operator/);
    assert.ok(events.some((e) => e.type === 'cancelling'));
    await client.shutdown();
  } finally {
    await fake.close();
  }
});

test('receipt extracts component errors when output.error is a structured object', () => {
  const rec = receipt({
    run: { id: 9, objective: 'x', status: 'failed', result: 'boom' },
    attempts: [{
      id: 3,
      capability: 'virgil_csv-to-json',
      status: 'failed',
      arguments: {},
      output: { error: { code: 'fuel_exhausted', message: 'out of fuel', retryable: false } }
    }],
    datasets: {}
  });
  assert.equal(rec.attempts[0].error, 'fuel_exhausted: out of fuel');
});

test('remote questions from one window join the thread the first one started', async () => {
  const fake = await createFakeServer();
  const tokenFile = makeTokenFile(0o600);
  try {
    const events = [];
    const client = new RemoteGrundyokeRuns(
      { mode: 'remote', remoteUrl: fake.url, remoteTokenFile: tokenFile, model: 'chosen-model' },
      (event) => events.push(event),
      { reconnectMs: 50 }
    );
    await client.ask('first');
    assert.deepEqual(fake.state.bodies[0], { objective: 'first', model: 'chosen-model' });
    assert.ok(events.some((event) => event.type === 'thread' && event.threadId === 5));
    assert.equal((await client.status()).thread, 5);
    // Finish run 1 the way the server does, then ask again.
    const report = fake.state.runs.get(1);
    report.run.status = 'completed';
    report.run.result = JSON.stringify({ answer: 'done' });
    report.run.finished_at = '2026-12-22 21:00:03';
    fake.state.activeRunId = null;
    fake.state.activeState = null;
    await new Promise((r) => setTimeout(r, 40));
    const finished = new Promise((resolve) => {
      const check = setInterval(() => {
        if (events.some((event) => event.type === 'finished')) { clearInterval(check); resolve(); }
      }, 10);
    });
    fake.broadcast('terminal', { run_id: 1, status: 'completed', cancelling: false, active_attempt: null, attempt_count: 0, report });
    await finished;
    await client.ask('second');
    assert.deepEqual(fake.state.bodies[1], { objective: 'second', thread: 5 });
    const second = fake.state.runs.get(2);
    second.run.status = 'completed';
    second.run.finished_at = '2026-12-22 21:00:05';
    fake.state.activeRunId = null;
    await new Promise((r) => setTimeout(r, 40));
    fake.broadcast('terminal', { run_id: 2, status: 'completed', cancelling: false, active_attempt: null, attempt_count: 0, report: second });
    await client.shutdown();
  } finally {
    await fake.close();
  }
});

test('remote thread selection, continuation and summary routes', async () => {
  const fake = await createFakeServer();
  const tokenFile = makeTokenFile(0o600);
  const client = new RemoteGrundyokeRuns({ remoteUrl: fake.url, remoteTokenFile: tokenFile }, () => {});
  try {
    assert.equal((await client.listThreads()).path, '/threads');
    assert.equal((await client.openThread(8)).path, '/threads/8?run_offset=0');
    client.selectThread(8);
    const changes = { model: 'qwen3:32b-8k', title: 'Analysis', add_labels: ['test'], remove_labels: ['old'] };
    assert.deepEqual(await client.changeThread(8, changes), { path: '/threads/8/events', args: changes });
    assert.equal((await client.listViews(9, 8)).path, '/views?before=9&thread=8');
    assert.deepEqual(await client.saveThreadView(8, 'tool'), { path: '/threads/8/views', args: { chart: 'tool' } });
    await client.ask('continue');
    assert.equal(fake.state.bodies[0].thread, 8);
  } finally {
    await client.shutdown();
    await fake.close();
  }
});

test('remote note correction and snapshot replay', async () => {
  const fake = await createFakeServer();
  const client = new RemoteGrundyokeRuns({ remoteUrl: fake.url, remoteTokenFile: makeTokenFile(0o600) }, () => {});
  try {
    client.selectThread(8);
    assert.deepEqual(await client.note(8, 'corrected', 3),
      { path: '/threads/8/notes', args: { text: 'corrected', supersedes: 3 } });
    await client.ask('original', 7);
    assert.deepEqual(fake.state.bodies[0], { rerun_of: 7 });
  } finally {
    await client.shutdown();
    await fake.close();
  }
});
