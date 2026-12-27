// Decision 0025, slice 2: the desktop wakes a suspended runtime host.
const assert = require('node:assert/strict');
const fs = require('node:fs');
const http = require('node:http');
const net = require('node:net');
const os = require('node:os');
const path = require('node:path');
const test = require('node:test');
const { RemoteGrundyokeRuns } = require('../electron/remote.cjs');
const { Waker, wakeConfig, magicPacket } = require('../electron/wake.cjs');
const { configFromEnvironment } = require('../electron/grundyoke.cjs');

function tokenFile() {
  const file = path.join(fs.mkdtempSync(path.join(os.tmpdir(), 'grundyoke-wake-test-')), 'serve.token');
  fs.writeFileSync(file, `${'a'.repeat(64)}\n`, { mode: 0o600 });
  return file;
}

/** A free loopback port with nothing listening on it (the tunnel is down). */
function closedPort() {
  return new Promise((resolve) => {
    const probe = net.createServer().listen(0, '127.0.0.1', () => {
      const { port } = probe.address();
      probe.close(() => resolve(port));
    });
  });
}

/** Starts a server on `port` that records requests (the restored tunnel). */
function restoreTunnel(port, seen) {
  return new Promise((resolve) => {
    const server = http.createServer((req, res) => {
      seen.push(`${req.method} ${req.url}`);
      res.writeHead(200, { 'Content-Type': 'application/json' });
      res.end(JSON.stringify(req.url === '/health' ? { status: 'ok', busy: false } : { run_id: 9 }));
    });
    server.listen(port, '127.0.0.1', () => resolve(server));
  });
}

function client(port, waker, events) {
  return new RemoteGrundyokeRuns(
    { remoteUrl: `http://127.0.0.1:${port}`, remoteTokenFile: tokenFile() },
    (event) => events.push(event.type),
    { waker, tunnelWaitMs: 5000 }
  );
}

test('a request that finds the host asleep wakes it and is sent once more', async () => {
  const port = await closedPort();
  const seen = [];
  const events = [];
  let server = null;
  const waker = {
    asleep: async () => true,
    // Waking the host lets the launcher restore the tunnel.
    wake: async () => { server = await restoreTunnel(port, seen); }
  };
  try {
    const { body } = await client(port, waker, events).requestJson('POST', '/runs', { objective: 'x' });
    assert.deepEqual(body, { run_id: 9 });
    assert.deepEqual(events, ['waking', 'awake']);
    // The failed POST never reached a server; only the retry did.
    assert.deepEqual(seen.filter((line) => line.startsWith('POST')), ['POST /runs']);
  } finally {
    await new Promise((done) => (server ? server.close(done) : done()));
  }
});

/** Accepts requests, then drops the connection: before any reply, or partway through it. */
function losesReplies(seen, partial = false) {
  return new Promise((resolve) => {
    const server = http.createServer((req, res) => {
      req.resume();
      req.on('end', () => {
        seen.push(`${req.method} ${req.url}`);
        if (!partial) { req.socket.destroy(); return; }
        res.writeHead(200, { 'Content-Type': 'application/json', 'Content-Length': 100 });
        res.write('{"run_id":');
        setTimeout(() => req.socket.destroy(), 20);
      });
    });
    server.listen(0, '127.0.0.1', () => resolve(server));
  });
}

for (const partial of [false, true]) {
  test(`a mutation whose reply was lost ${partial ? 'partway' : 'entirely'} is not sent again`, async () => {
    const seen = [];
    const events = [];
    const server = await losesReplies(seen, partial);
    // The host fell asleep after accepting the request, so a later probe
    // cannot tell that the request arrived.
    let woke = 0;
    const waker = { asleep: async () => true, wake: async () => { woke += 1; } };
    const runs = client(server.address().port, waker, events);
    try {
      await assert.rejects(runs.ask('How many rows?'), (error) => {
        assert.equal(error.outcomeUnknown, true);
        assert.match(error.message, /may already have it/);
        return true;
      });
      await assert.rejects(runs.note(3, 'a note'), /may already have it/);
      assert.deepEqual(seen, ['POST /runs', 'POST /threads/3/notes']);
      assert.equal(woke, 0);
      assert.deepEqual(events, ['unconfirmed', 'unconfirmed']);
    } finally {
      await new Promise((done) => server.close(done));
    }
  });
}

test('a read whose reply was lost still wakes the host and is sent again', async () => {
  const seen = [];
  const server = await losesReplies(seen);
  const { port } = server.address();
  const events = [];
  let restored = null;
  const waker = {
    asleep: async () => true,
    wake: async () => {
      await new Promise((done) => server.close(done));
      restored = await restoreTunnel(port, seen);
    }
  };
  try {
    const { body } = await client(port, waker, events).requestJson('GET', '/runs/9');
    assert.deepEqual(body, { run_id: 9 });
    assert.deepEqual(seen, ['GET /runs/9', 'GET /health', 'GET /runs/9']);
    assert.deepEqual(events, ['waking', 'awake']);
  } finally {
    await new Promise((done) => restored.close(done));
  }
});

test('a failure while the host answers is reported, not retried', async () => {
  const port = await closedPort();
  let woke = false;
  const waker = { asleep: async () => false, wake: async () => { woke = true; } };
  await assert.rejects(client(port, waker, []).requestJson('GET', '/health'), /Could not reach Grundyoke server/);
  assert.equal(woke, false);
});

test('without wake settings a closed tunnel is reported as before', async () => {
  const port = await closedPort();
  const runs = client(port, null, []);
  await assert.rejects(runs.requestJson('GET', '/health'), /Could not reach Grundyoke server/);
});

test('an HTTP error is never treated as sleep', async () => {
  const port = await closedPort();
  const server = await new Promise((resolve) => {
    const s = http.createServer((req, res) => { res.writeHead(409, { 'Content-Type': 'application/json' }); res.end('{"error":"busy","code":"busy"}'); });
    s.listen(port, '127.0.0.1', () => resolve(s));
  });
  let asked = false;
  const waker = { asleep: async () => { asked = true; return true; }, wake: async () => {} };
  try {
    await assert.rejects(client(port, waker, []).requestJson('POST', '/runs', {}), /busy/);
    assert.equal(asked, false);
  } finally {
    await new Promise((done) => server.close(done));
  }
});

test('Waker sends packets until SSH answers, shares one wake, and times out', async () => {
  let clock = 0;
  let sends = 0;
  let answers = [false, false, true];
  const deps = {
    send: async () => { sends += 1; },
    reachable: async () => answers.shift() ?? false,
    sleep: async (ms) => { clock += ms; },
    now: () => clock
  };
  const waker = new Waker({ host: '192.168.0.73', macs: ['9C:6B:00:1D:8F:A7'] }, deps);
  await Promise.all([waker.wake(), waker.wake()]);
  assert.equal(sends, 1);

  answers = [];
  await assert.rejects(waker.wake(30000), /did not wake within 30 s/);
  assert.equal(sends, 1 + 3);
});

test('magic packets and wake settings', () => {
  const packet = magicPacket('9C:6B:00:1D:8F:A7');
  assert.equal(packet.length, 102);
  assert.deepEqual([...packet.subarray(0, 6)], Array(6).fill(0xff));
  assert.equal(packet.subarray(6, 12).toString('hex'), '9c6b001d8fa7');
  assert.equal(packet.subarray(96).toString('hex'), '9c6b001d8fa7');

  assert.equal(wakeConfig({}), null);
  assert.deepEqual(
    wakeConfig({ host: '192.168.0.73', macs: '9C:6B:00:1D:8F:A7, 22:63:A5:16:BE:6B' }),
    { host: '192.168.0.73', macs: ['9C:6B:00:1D:8F:A7', '22:63:A5:16:BE:6B'] }
  );
  assert.throws(() => wakeConfig({ host: 'smackstation.local', macs: '9C:6B:00:1D:8F:A7' }), /IPv4/);
  assert.throws(() => wakeConfig({ host: '192.168.0.73', macs: 'nope' }), /MAC/);

  const config = configFromEnvironment({
    GRUNDYOKE_DESKTOP_REMOTE_URL: 'http://127.0.0.1:1',
    GRUNDYOKE_DESKTOP_WAKE_HOST: '192.168.0.73',
    GRUNDYOKE_DESKTOP_WAKE_MACS: '9C:6B:00:1D:8F:A7'
  });
  assert.deepEqual(config.wake, { host: '192.168.0.73', macs: '9C:6B:00:1D:8F:A7' });
});
