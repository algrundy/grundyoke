// Main-process HTTP/SSE transport for a remote `grundyoke serve` instance.
//
// In remote mode, run lifetime belongs to the server, not to this Electron
// window. Closing the window releases SSE subscriptions without cancelling the
// active run. Only an explicit Cancel request sends `POST /runs/{id}/cancel`.
// Bearer credentials stay exclusively in the main process and are never
// exposed to the renderer.

const fs = require('node:fs');
const http = require('node:http');
const https = require('node:https');
const { activeAttempt, receipt, validQuestion, validRunId } = require('./grundyoke.cjs');
const { Waker, wakeConfig } = require('./wake.cjs');

const MAX_RESPONSE_BYTES = 64 * 1024 * 1024;
const REQUEST_TIMEOUT_MS = 30000;

function isLoopbackHost(hostname) {
  const host = hostname.replace(/^\[|\]$/g, '').toLowerCase();
  return host === 'localhost' || host === '127.0.0.1' || host === '::1';
}

function validateRemoteUrl(raw) {
  let url;
  try {
    url = new URL(raw);
  } catch {
    throw new Error('Remote Grundyoke URL is invalid');
  }
  if (url.username || url.password) {
    throw new Error('Remote Grundyoke URL must not embed credentials');
  }
  if (url.protocol === 'https:') {
    // Allowed.
  } else if (url.protocol === 'http:' && isLoopbackHost(url.hostname)) {
    // Loopback HTTP over SSH port forwarding.
  } else {
    throw new Error('Remote Grundyoke URL must be https:// or loopback http:// (over SSH port forwarding)');
  }
  return url.toString().replace(/\/+$/, '');
}

function loadBearerToken(config) {
  if (config.remoteTokenFile) {
    const stat = fs.statSync(config.remoteTokenFile);
    if (!stat.isFile()) {
      throw new Error(`Remote auth token path is not a file: ${config.remoteTokenFile}`);
    }
    if (process.platform !== 'win32' && (stat.mode & 0o077) !== 0) {
      throw new Error(`Remote auth token file ${config.remoteTokenFile} must have 0600 permissions`);
    }
    const token = fs.readFileSync(config.remoteTokenFile, 'utf8').replace(/\r?\n$/, '');
    if (!token) throw new Error(`Remote auth token file ${config.remoteTokenFile} is empty`);
    return token;
  }
  if (config.remoteToken) {
    return config.remoteToken;
  }
  throw new Error('Remote mode requires GRUNDYOKE_DESKTOP_REMOTE_TOKEN_FILE or GRUNDYOKE_DESKTOP_REMOTE_TOKEN');
}

function parseTimestampMs(value) {
  if (typeof value === 'number' && Number.isFinite(value)) return value;
  if (typeof value !== 'string' || !value.trim()) return Date.now();
  const normalized = value.includes('T') ? value : `${value.replace(' ', 'T')}Z`;
  const parsed = Date.parse(normalized);
  return Number.isNaN(parsed) ? Date.now() : parsed;
}

/** A mutation whose reply was lost: the server may or may not have it. */
function unknownOutcome(cause) {
  const error = new Error(
    'The connection was lost after this was sent, so Grundyoke may already have it. '
    + `Check the runs and the thread before sending it again. (${cause.message})`
  );
  error.outcomeUnknown = true;
  return error;
}

/** Validated filter fields as a query string. */
function query(filter) {
  const params = new URLSearchParams(filter);
  return params.size ? `?${params}` : '';
}

class RemoteGrundyokeRuns {
  /**
   * @param config From configFromEnvironment (with remoteUrl + remoteTokenFile/remoteToken).
   * @param publish Receives progress events for the window.
   */
  constructor(config, publish, {
    reconnectMs = 1000, timeoutMs = REQUEST_TIMEOUT_MS, waker = undefined, tunnelWaitMs = 60000
  } = {}) {
    this.mode = 'remote';
    this.config = config;
    this.publish = publish;
    this.reconnectMs = reconnectMs;
    this.timeoutMs = timeoutMs;
    this.active = null;
    this.closed = false;
    // The window's thread (decision 0018), started by its first question.
    this.thread = null;
    this.serverModel = config.model || '';
    this.configError = '';
    this.baseUrl = '';
    this.token = '';
    try {
      this.baseUrl = validateRemoteUrl(config.remoteUrl);
      this.token = loadBearerToken(config);
    } catch (error) {
      this.configError = error.message;
    }
    // Wake a suspended host on demand (decision 0025). A bad wake setting
    // disables wake without disabling the window.
    this.waker = waker ?? null;
    this.tunnelWaitMs = tunnelWaitMs;
    if (waker === undefined) {
      try {
        const wake = wakeConfig(config.wake);
        this.waker = wake ? new Waker(wake) : null;
      } catch (error) {
        console.error(`Grundyoke: wake disabled: ${error.message}`);
      }
    }
  }

  /**
   * Sends one request. When it cannot reach the server and the host does not
   * answer on SSH, the host is asleep: wake it, wait for the launcher to
   * restore the tunnel, and send the request once more. A failure while the
   * host answers is reported as it is.
   *
   * Only a request that cannot repeat work is sent again (decision 0029 §2):
   * a read, or a mutation whose connection never opened. Once a connection
   * opened, the server may have accepted the mutation before the reply was
   * lost, and a sleeping host does not show otherwise. That is reported as an
   * unknown outcome for the person to check.
   */
  async requestJson(method, routePath, body = undefined) {
    try {
      return await this.requestOnce(method, routePath, body);
    } catch (error) {
      this.refuseReplay(method, error);
      if (!error.unreachable || !this.waker || !(await this.waker.asleep())) throw error;
    }
    this.publish({ type: 'waking' });
    try {
      await this.waker.wake();
      await this.waitForServer();
    } finally {
      this.publish({ type: 'awake' });
    }
    try {
      return await this.requestOnce(method, routePath, body);
    } catch (error) {
      this.refuseReplay(method, error);
      throw error;
    }
  }

  /** Throws when the server may already have this mutation, and has the window reload its records. */
  refuseReplay(method, error) {
    if (method === 'GET' || !error.unreachable || !error.connected) return;
    this.publish({ type: 'unconfirmed' });
    throw unknownOutcome(error);
  }

  /** Polls /health until the restored tunnel reaches the server. */
  async waitForServer() {
    const deadline = Date.now() + this.tunnelWaitMs;
    for (;;) {
      try {
        await this.requestOnce('GET', '/health');
        return;
      } catch (error) {
        if (!error.unreachable || Date.now() >= deadline) throw error;
        await new Promise((resolve) => setTimeout(resolve, 1000));
      }
    }
  }

  requestOnce(method, routePath, body = undefined) {
    if (this.configError) return Promise.reject(new Error(this.configError));
    const url = new URL(`${this.baseUrl}${routePath}`);
    const transport = url.protocol === 'https:' ? https : http;
    const payload = body === undefined ? null : Buffer.from(JSON.stringify(body), 'utf8');
    const headers = {
      Authorization: `Bearer ${this.token}`,
      Accept: 'application/json'
    };
    if (payload !== null) {
      headers['Content-Type'] = 'application/json';
      headers['Content-Length'] = String(payload.length);
    }
    return new Promise((resolve, reject) => {
      // Whether a connection opened, so the server may have the request.
      let connected = false;
      const lost = (error) => {
        const failure = new Error(error.timedOut ? error.message : `Could not reach Grundyoke server: ${error.message}`);
        failure.unreachable = true;
        failure.connected = connected;
        reject(failure);
      };
      const req = transport.request(url, { method, headers, timeout: this.timeoutMs }, (res) => {
        // A reply cut off partway is reported here, not on the request.
        res.on('error', lost);
        const chunks = [];
        let total = 0;
        res.on('data', (chunk) => {
          total += chunk.length;
          if (total > MAX_RESPONSE_BYTES) {
            req.destroy(new Error('Grundyoke server response exceeded size limit'));
            return;
          }
          chunks.push(chunk);
        });
        res.on('end', () => {
          const text = Buffer.concat(chunks).toString('utf8');
          let parsed = null;
          try {
            parsed = text ? JSON.parse(text) : null;
          } catch {
            parsed = null;
          }
          if (res.statusCode >= 200 && res.statusCode < 300) {
            if (parsed === null) {
              reject(new Error('Grundyoke server returned an unreadable record'));
            } else {
              resolve({ status: res.statusCode, body: parsed });
            }
            return;
          }
          const detail = parsed?.error || text.trim() || `HTTP ${res.statusCode}`;
          const error = new Error(detail);
          error.statusCode = res.statusCode;
          error.code = parsed?.code || '';
          error.body = parsed;
          reject(error);
        });
      });
      req.on('timeout', () => req.destroy(Object.assign(new Error('Timed out waiting for Grundyoke server'), { timedOut: true })));
      req.on('socket', (socket) => {
        // A kept-alive socket is already open when it is assigned.
        if (!socket.connecting) connected = true;
        else socket.once('connect', () => { connected = true; });
      });
      req.on('error', lost);
      if (payload !== null) req.write(payload);
      req.end();
    });
  }

  activeSummary() {
    return this.active && {
      question: this.active.question,
      startedAt: this.active.startedAt,
      runId: this.active.runId,
      activity: this.active.activity,
      cancelling: this.active.cancelling
    };
  }

  async status() {
    if (this.configError) {
      return {
        ready: false,
        mode: 'remote',
        model: this.config.model || '…',
        state: this.config.remoteUrl || '',
        active: null,
        error: this.configError
      };
    }
    try {
      const { body: health } = await this.requestJson('GET', '/health');
      if (health.model) this.serverModel = health.model;
      if (health.active_run_id && (!this.active || this.active.runId !== health.active_run_id)) {
        await this.attach(health.active_run_id, health.active_state === 'cancelling');
      } else if (!health.active_run_id && this.active && !this.active.request) {
        this.active = null;
      }
      return {
        ready: true,
        mode: 'remote',
        model: this.config.model || this.serverModel || '…',
        state: this.baseUrl,
        thread: this.thread,
        active: this.activeSummary(),
        threadContext: Boolean(health.thread_context),
        busy: Boolean(health.busy),
        draining: Boolean(health.draining),
        error: ''
      };
    } catch (error) {
      return {
        ready: false,
        mode: 'remote',
        model: this.config.model || this.serverModel || '…',
        state: this.baseUrl,
        active: this.activeSummary(),
        error: error.message
      };
    }
  }

  async attach(runId, cancelling = false) {
    const id = validRunId(runId);
    const { body: report } = await this.requestJson('GET', `/runs/${id}`);
    if (this.closed) return null;
    if (this.active && this.active.runId === id) return this.active;
    this.detachCurrent();
    this.thread = report?.run?.thread_id ?? null;
    const active = {
      runId: id,
      question: report?.run?.objective || `Run ${id}`,
      startedAt: parseTimestampMs(report?.run?.started_at),
      activity: activeAttempt(report),
      cancelling: Boolean(cancelling),
      request: null,
      reconnectTimer: null
    };
    this.active = active;
    // Defer subscribing until after the IPC status() promise resolves so the
    // renderer sets `working` before any immediate SSE frame arrives.
    setImmediate(() => this.subscribe(active));
    return active;
  }

  async ask(question, rerun = null) {
    const text = validQuestion(question);
    if (this.active) throw new Error('Wallace is already working on a question');
    // Later questions join the window's thread and run on its profile.
    const payload = rerun == null ? { objective: text } : { rerun_of: validRunId(rerun) };
    if (rerun == null && this.thread) payload.thread = this.thread;
    else if (rerun == null && this.config.model) payload.model = this.config.model;
    const { body } = await this.requestJson('POST', '/runs', payload);
    const runId = body.run_id;
    const snapshot = body.snapshot;
    if (!this.thread && Number.isSafeInteger(snapshot?.run?.thread_id)) {
      this.thread = snapshot.run.thread_id;
      this.publish({ type: 'thread', threadId: this.thread });
    }
    const active = {
      runId,
      question: text,
      startedAt: parseTimestampMs(snapshot?.run?.started_at),
      activity: activeAttempt(snapshot),
      cancelling: false,
      request: null,
      reconnectTimer: null
    };
    this.active = active;
    this.publish({ type: 'started', question: text, startedAt: active.startedAt });
    this.publish({ type: 'run', runId });
    if (active.activity) {
      this.publish({ type: 'activity', runId, attempt: active.activity });
    }
    this.subscribe(active);
    return { startedAt: active.startedAt, runId };
  }

  subscribe(active) {
    if (this.closed || this.active !== active) return;
    if (active.reconnectTimer) {
      clearTimeout(active.reconnectTimer);
      active.reconnectTimer = null;
    }
    const url = new URL(`${this.baseUrl}/runs/${active.runId}/events`);
    const transport = url.protocol === 'https:' ? https : http;
    const req = transport.request(
      url,
      {
        method: 'GET',
        headers: {
          Authorization: `Bearer ${this.token}`,
          Accept: 'text/event-stream',
          'Cache-Control': 'no-cache'
        }
      },
      (res) => {
        if (res.statusCode !== 200) {
          res.resume();
          this.scheduleReconnect(active);
          return;
        }
        res.setEncoding('utf8');
        let buffer = '';
        res.on('data', (chunk) => {
          if (this.closed || this.active !== active) return;
          buffer += chunk.replace(/\r\n/g, '\n');
          let boundary;
          while ((boundary = buffer.indexOf('\n\n')) !== -1) {
            const raw = buffer.slice(0, boundary);
            buffer = buffer.slice(boundary + 2);
            this.handleSseFrame(active, raw);
            if (this.active !== active) return;
          }
        });
        res.on('end', () => {
          if (active.request === req) active.request = null;
          if (!this.closed && this.active === active) {
            this.scheduleReconnect(active);
          }
        });
        res.on('error', () => {
          if (active.request === req) active.request = null;
          if (!this.closed && this.active === active) {
            this.scheduleReconnect(active);
          }
        });
      }
    );
    req.on('error', () => {
      if (active.request === req) active.request = null;
      if (!this.closed && this.active === active) {
        this.scheduleReconnect(active);
      }
    });
    active.request = req;
    req.end();
  }

  scheduleReconnect(active) {
    if (this.closed || this.active !== active || active.reconnectTimer) return;
    active.reconnectTimer = setTimeout(() => {
      active.reconnectTimer = null;
      this.subscribe(active);
    }, this.reconnectMs);
  }

  handleSseFrame(active, raw) {
    let eventName = 'message';
    const dataLines = [];
    for (const line of raw.split('\n')) {
      if (!line || line.startsWith(':')) continue;
      if (line.startsWith('event:')) {
        eventName = line.slice(6).trim();
      } else if (line.startsWith('data:')) {
        dataLines.push(line.slice(5).trimStart());
      }
    }
    if (!dataLines.length) return;
    let payload;
    try {
      payload = JSON.parse(dataLines.join('\n'));
    } catch {
      return;
    }

    if (eventName === 'terminal') {
      this.finishActive(active, payload.report);
      return;
    }

    const cancelling = Boolean(payload.cancelling) || eventName === 'cancelling';
    if (cancelling && !active.cancelling) {
      active.cancelling = true;
      this.publish({ type: 'cancelling', runId: active.runId });
    }
    const attempt = payload.active_attempt ?? activeAttempt(payload.report);
    if (JSON.stringify(attempt) !== JSON.stringify(active.activity)) {
      active.activity = attempt;
      this.publish({ type: 'activity', runId: active.runId, attempt });
    }
  }

  finishActive(active, report) {
    if (this.active !== active) return;
    this.detachCurrent();
    const recorded = receipt(report);
    this.publish({
      type: 'finished',
      question: active.question,
      startedAt: active.startedAt,
      finishedAt: parseTimestampMs(recorded.finishedAt),
      status: recorded.status,
      runId: recorded.runId,
      answer: recorded.answer,
      error: recorded.error,
      receipt: recorded
    });
  }

  async cancel() {
    const active = this.active;
    if (!active || !active.runId) return false;
    await this.requestJson('POST', `/runs/${active.runId}/cancel`);
    if (this.active === active && !active.cancelling) {
      active.cancelling = true;
      this.publish({ type: 'cancelling', runId: active.runId });
    }
    return true;
  }

  async listRuns(before) {
    const query = before == null ? '?limit=20' : `?limit=20&before=${validRunId(before, 'run')}`;
    const { body } = await this.requestJson('GET', `/runs${query}`);
    return body;
  }

  async open(runId) {
    const id = validRunId(runId);
    const { body } = await this.requestJson('GET', `/runs/${id}`);
    return receipt(body);
  }

  selectThread(thread) {
    if (this.active) throw new Error('A run is active');
    this.thread = thread == null ? null : validRunId(thread, 'thread');
    return this.thread;
  }

  async listThreads(before) {
    const query = before == null ? '' : '?before=' + validRunId(before, 'thread');
    return (await this.requestJson('GET', '/threads' + query)).body;
  }

  async openThread(thread, offset = 0) {
    return (await this.requestJson('GET', `/threads/${validRunId(thread, 'thread')}?run_offset=${offset}`)).body;
  }

  async diagnostics(filter) {
    return (await this.requestJson('GET', `/diagnostics${query(filter)}`)).body;
  }

  async attempt(id) {
    return (await this.requestJson('GET', `/attempts/${validRunId(id, 'attempt')}`)).body;
  }

  async exportDiagnostics(filter) {
    return (await this.requestJson('GET', `/diagnostics/export${query(filter)}`)).body;
  }

  async review(selection) {
    return (await this.requestJson('POST', '/diagnostics/review', selection)).body;
  }

  async note(thread, text, supersedes) {
    return (await this.requestJson('POST', `/threads/${validRunId(thread, 'thread')}/notes`, { text, supersedes })).body;
  }

  async changeThread(thread, changes) {
    return (await this.requestJson('POST', `/threads/${validRunId(thread, 'thread')}/events`, changes)).body;
  }

  async listImports() {
    return (await this.requestJson('GET', '/imports')).body;
  }

  async decideImport(request, approve) {
    return (await this.requestJson('POST', `/imports/${validRunId(request, 'import request')}`, { approve })).body;
  }

  async saveThreadView(thread, chart, title) {
    return (await this.requestJson('POST', `/threads/${validRunId(thread, 'thread')}/views`, { chart, title })).body;
  }

  async listViews(before, thread) {
    const params = new URLSearchParams();
    if (before != null) params.set('before', validRunId(before, 'view'));
    if (thread != null) params.set('thread', validRunId(thread, 'thread'));
    const query = params.size ? '?' + params : '';
    const { body } = await this.requestJson('GET', `/views${query}`);
    return body;
  }

  async openView(viewId) {
    const id = validRunId(viewId, 'view');
    const { body } = await this.requestJson('GET', `/views/${id}`);
    return body;
  }

  detachCurrent() {
    const active = this.active;
    if (!active) return;
    if (active.reconnectTimer) clearTimeout(active.reconnectTimer);
    if (active.request) active.request.destroy();
    active.reconnectTimer = null;
    active.request = null;
    this.active = null;
  }

  /**
   * Releases client-side subscriptions without cancelling the server-side run.
   * Run lifetime belongs to `grundyoke serve`.
   */
  shutdown() {
    this.closed = true;
    this.detachCurrent();
    return Promise.resolve();
  }
}

module.exports = { RemoteGrundyokeRuns, validateRemoteUrl, loadBearerToken, parseTimestampMs };
