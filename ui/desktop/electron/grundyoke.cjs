// Owns the Grundyoke child process for one desktop window.
//
// Each question runs `grundyoke wallace` as its own CPM run. Grundyoke prints
// `Grundyoke run N` on stderr once the run is recorded; from then on this module
// polls the read-only `grundyoke inspect N --summary` for the active tool
// attempt. When the child exits, the full `grundyoke inspect N` is the outcome:
// CPM, not this process, is the authoritative run history.
//
// Cancel sends SIGTERM. Grundyoke records the run and its unfinished attempts as
// `cancelled` and exits. If it has not exited after the grace period, it gets
// SIGKILL and the next Grundyoke process records the run as `interrupted`.

const { spawn, execFile } = require('node:child_process');
const fs = require('node:fs');
const { coverage } = require('./coverage.cjs');

const MAX_QUESTION_CHARS = 12000;
const MAX_STDOUT_BYTES = 8 * 1024 * 1024;
const STDERR_TAIL_CHARS = 16 * 1024;
const MAX_REPORT_BYTES = 64 * 1024 * 1024;
const INSPECT_TIMEOUT_MS = 30000;

function configFromEnvironment(env) {
  const remoteUrl = (env.GRUNDYOKE_DESKTOP_REMOTE_URL || '').trim();
  return {
    mode: remoteUrl ? 'remote' : 'local',
    remoteUrl,
    remoteTokenFile: (env.GRUNDYOKE_DESKTOP_REMOTE_TOKEN_FILE || '').trim(),
    remoteToken: (env.GRUNDYOKE_DESKTOP_REMOTE_TOKEN || '').trim(),
    binary: env.GRUNDYOKE_DESKTOP_BINARY || '',
    state: env.GRUNDYOKE_DESKTOP_STATE || '',
    model: env.GRUNDYOKE_DESKTOP_MODEL || (remoteUrl ? '' : 'qwen3:32b-16k'),
    fullImport: env.GRUNDYOKE_DESKTOP_FULL_IMPORT === '1',
    // Remote mode only: wake a suspended runtime host (decision 0025).
    wake: {
      host: env.GRUNDYOKE_DESKTOP_WAKE_HOST || '',
      macs: env.GRUNDYOKE_DESKTOP_WAKE_MACS || ''
    }
  };
}

function validQuestion(question) {
  if (typeof question !== 'string') throw new Error('A question must be text');
  const text = question.trim();
  if (!text) throw new Error('Type a question first');
  if (text.length > MAX_QUESTION_CHARS) {
    throw new Error(`Questions are limited to ${MAX_QUESTION_CHARS.toLocaleString()} characters`);
  }
  return text;
}

function validRunId(runId, label = 'run') {
  const id = typeof runId === 'string' && /^\d{1,15}$/.test(runId.trim()) ? Number(runId.trim()) : runId;
  if (!Number.isSafeInteger(id) || id <= 0) throw new Error(`Enter a positive ${label} ID`);
  return id;
}

/** The attempt CPM currently records as unfinished, if any. */
function activeAttempt(report) {
  const attempts = Array.isArray(report?.attempts) ? report.attempts : [];
  for (let i = attempts.length - 1; i >= 0; i -= 1) {
    const attempt = attempts[i];
    if (attempt.status === 'running' || attempt.status === 'queued') {
      return { id: attempt.id, capability: attempt.capability, status: attempt.status };
    }
  }
  return null;
}

function compact(value, limit) {
  if (value === undefined || value === null) return '';
  const text = typeof value === 'string' ? value : JSON.stringify(value);
  return text.length > limit ? `${text.slice(0, limit - 1)}…` : text;
}

function parseResult(text) {
  try {
    const value = JSON.parse(text);
    return value && typeof value === 'object' ? value : null;
  } catch {
    return null;
  }
}

function formatAttemptError(output) {
  if (!output || output.error == null) return '';
  if (typeof output.error === 'string') return output.error;
  if (typeof output.error === 'object') {
    const code = output.error.code ? `${output.error.code}: ` : '';
    const message = output.error.message || JSON.stringify(output.error);
    return `${code}${message}`;
  }
  return String(output.error);
}

/** Extracts compact, inspectable tool receipt facts and artifact/evidence digests. */
function attemptEvidence(attempt) {
  const output = attempt.output;
  if (!output || typeof output !== 'object') return [];
  const items = [];
  const rec = output.receipt;
  if (rec && typeof rec === 'object') {
    if (rec.release) {
      const r = rec.release;
      items.push({
        label: 'Release',
        value: `${r.component_id}@${r.version} (${r.abi})`,
        detail: r.descriptor || ''
      });
    }
    if (rec.service) {
      const s = rec.service;
      items.push({
        label: 'Service',
        value: `${s.id}@${s.version}`,
        detail: s.binding_digest || ''
      });
    }
    if (rec.input?.digest) {
      const contract = rec.input.contract ? ` (${rec.input.contract})` : '';
      items.push({
        label: 'Input',
        value: `${rec.input.digest}${contract}`,
        digest: rec.input.digest
      });
    }
    if (Array.isArray(rec.outputs)) {
      for (const out of rec.outputs) {
        if (!out?.digest) continue;
        const meta = [];
        if (out.contract) meta.push(out.contract);
        if (out.emitted_records != null) meta.push(`${out.emitted_records} records`);
        if (out.bytes != null) meta.push(`${out.bytes} B`);
        items.push({
          label: 'Output',
          value: meta.length ? `${out.digest} (${meta.join(', ')})` : out.digest,
          digest: out.digest
        });
      }
    }
    if (rec.fuel_consumed != null) {
      items.push({
        label: 'Fuel',
        value: Number(rec.fuel_consumed).toLocaleString()
      });
    }
  }
  const res = output.result;
  if (res && typeof res === 'object') {
    if (res.saved?.digest) {
      items.push({
        label: 'Saved result',
        value: `Result ${res.saved.result_id} · ${res.saved.rows} rows · ${res.saved.digest}`,
        digest: res.saved.digest
      });
    }
    if (typeof res.sha256 === 'string') {
      items.push({ label: 'Archive SHA-256', value: res.sha256, digest: res.sha256 });
    }
    if (res.source?.digest) {
      items.push({ label: 'Source', value: res.source.digest, digest: res.source.digest });
    }
    if (Array.isArray(res.archives) && res.archives.length > 0 && res.archives[0]?.url) {
      items.push({ label: 'Catalog URL', value: res.archives[0].url });
    }
    if (res.row_count != null && !res.saved) {
      items.push({ label: 'Rows', value: `${res.row_count} returned` });
    }
  }
  return items;
}

/** Reduces a full `grundyoke inspect` report to what the receipt shows. */
function receipt(report) {
  const run = report.run;
  const attempts = (report.attempts || []).map((attempt) => ({
    id: attempt.id,
    capability: attempt.capability,
    status: attempt.status,
    arguments: compact(attempt.arguments, 160),
    decision: attempt.decision || '',
    error: formatAttemptError(attempt.output),
    evidence: attemptEvidence(attempt),
    startedAt: attempt.started_at,
    finishedAt: attempt.finished_at
  }));
  const revisions = (report.datasets?.revisions || []).map((revision) => ({
    id: revision.revision_id,
    table: revision.storage?.table || revision.table,
    cycle: revision.cycle,
    rows: revision.rows,
    coverage: revision.coverage
  }));
  const links = (report.datasets?.links || []).map((link) => ({
    id: link.link_id,
    left: link.left?.revision,
    right: link.right?.revision,
    field: link.left?.field,
    matched: link.matched,
    unmatched: link.unmatched,
    empty: link.empty,
    digest: link.result_digest || ''
  }));
  const recorded = run.status === 'completed' ? parseResult(run.result) : null;
  return {
    coverage: coverage(report.attempts),
    runId: run.id,
    actor: run.actor,
    input: run.input ?? null,
    threadId: Number.isSafeInteger(run.thread_id) ? run.thread_id : null,
    model: typeof run.model === 'string' ? run.model : '',
    status: run.status,
    objective: run.objective,
    answer: recorded && typeof recorded.answer === 'string' ? recorded.answer : run.actor === 'human' && run.status === 'completed' ? run.result : '',
    error: run.status === 'completed' ? '' : run.result ||
      (run.status === 'interrupted' ? 'The Grundyoke process stopped without recording an outcome; the next Grundyoke process marked this run interrupted.' : ''),
    startedAt: run.started_at,
    finishedAt: run.finished_at,
    attempts,
    revisions,
    links,
    views: (report.attempts || [])
      .filter((attempt) => attempt.capability === 'view_save' && attempt.status === 'completed')
      .map((attempt) => attempt.output?.result)
      .filter((view) => Number.isSafeInteger(view?.view_id))
  };
}

/** Decides what the window shows when a question's child process ends. */
function outcome({ runId, code, signal, stdout, stderrTail, report, reportError }) {
  if (!runId) {
    const reason = stderrTail.trim() || `Grundyoke exited with ${signal || `code ${code}`}.`;
    return { status: 'failed', runId: null, answer: '', error: `Grundyoke did not start a run. ${reason}`, receipt: null };
  }
  if (!report) {
    return {
      status: 'failed',
      runId,
      answer: '',
      error: `Grundyoke exited with ${signal || `code ${code}`}, and run ${runId} could not be read: ${reportError}`,
      receipt: null
    };
  }
  const recorded = receipt(report);
  if (recorded.status === 'running') {
    return {
      status: 'stopped',
      runId,
      answer: '',
      error: `Grundyoke stopped (${signal || `code ${code}`}) before recording an outcome. The next Grundyoke process records run ${runId} as interrupted.`,
      receipt: recorded
    };
  }
  let answer = recorded.answer;
  if (recorded.status === 'completed' && !answer) {
    const printed = parseResult(stdout);
    answer = typeof printed?.output?.answer === 'string' ? printed.output.answer : '';
  }
  const error = recorded.status === 'completed' ? '' : recorded.error || stderrTail.trim();
  return { status: recorded.status, runId, answer, error, receipt: recorded };
}

/** Validated filter fields as `--key=value` arguments. */
const flags = (filter) => Object.entries(filter).map(([key, value]) => `--${key}=${value}`);

class GrundyokeRuns {
  /**
   * @param config From configFromEnvironment.
   * @param publish Receives progress events for the window.
   */
  constructor(config, publish, { env = process.env, pollMs = 1000, graceMs = 10000 } = {}) {
    this.mode = 'local';
    this.config = config;
    this.publish = publish;
    this.env = env;
    this.pollMs = pollMs;
    this.graceMs = graceMs;
    this.active = null;
    // The window's thread (decision 0018). The first question starts it on
    // the configured model; later questions join it and run on its profile.
    this.thread = null;
  }

  ready() {
    try {
      return Boolean(this.config.state) && fs.statSync(this.config.binary).isFile();
    } catch {
      return false;
    }
  }

  status() {
    const active = this.active && {
      question: this.active.question,
      startedAt: this.active.startedAt,
      runId: this.active.runId,
      activity: this.active.activity,
      cancelling: this.active.cancelling
    };
    return { ready: this.ready(), mode: 'local', model: this.config.model, state: this.config.state, thread: this.thread, active };
  }

  stateArgs() {
    return ['--state', this.config.state];
  }

  ask(question, rerun = null) {
    const text = validQuestion(question);
    if (this.active) throw new Error('Wallace is already working on a question');
    if (!this.ready()) throw new Error('Grundyoke is not available. Start the desktop with run-grundyoke.py.');
    const args = [...this.stateArgs()];
    if (this.config.fullImport) args.push('--allow-full-import');
    if (rerun != null) args.push('wallace', '--rerun', String(validRunId(rerun)));
    else if (this.thread) args.push('wallace', '--thread', String(this.thread), '--', text);
    else args.push('wallace', '--model', this.config.model, '--', text);
    const child = spawn(this.config.binary, args, { env: this.env, stdio: ['ignore', 'pipe', 'pipe'] });
    const active = {
      child,
      question: text,
      startedAt: Date.now(),
      runId: null,
      activity: null,
      cancelling: false,
      stdout: [],
      stdoutBytes: 0,
      stderr: '',
      stderrLine: '',
      polling: false,
      timer: null,
      killTimer: null
    };
    this.active = active;
    child.stdout.on('data', (chunk) => {
      if (active.stdoutBytes + chunk.length <= MAX_STDOUT_BYTES) active.stdout.push(chunk);
      active.stdoutBytes += chunk.length;
    });
    child.stderr.setEncoding('utf8');
    child.stderr.on('data', (text) => this.readStderr(active, text));
    child.on('error', (error) => {
      active.stderr += `\n${error.message}`;
    });
    child.on('close', (code, signal) => void this.finish(active, code, signal));
    this.publish({ type: 'started', question: text, startedAt: active.startedAt });
    return { startedAt: active.startedAt };
  }

  readStderr(active, text) {
    active.stderr = (active.stderr + text).slice(-STDERR_TAIL_CHARS);
    const lines = (active.stderrLine + text).split('\n');
    active.stderrLine = lines.pop();
    for (const line of lines) {
      const thread = /^Grundyoke thread (\d+) /.exec(line.trim());
      if (thread && this.active === active) {
        this.thread = Number(thread[1]);
        this.publish({ type: 'thread', threadId: this.thread });
      }
      const match = /^Grundyoke run (\d+)$/.exec(line.trim());
      if (match && active.runId === null) {
        active.runId = Number(match[1]);
        this.publish({ type: 'run', runId: active.runId });
        active.timer = setInterval(() => void this.poll(active), this.pollMs);
        void this.poll(active);
      }
    }
  }

  async poll(active) {
    if (this.active !== active || active.polling) return;
    active.polling = true;
    try {
      const report = await this.inspect(active.runId, true);
      if (this.active !== active) return;
      const attempt = activeAttempt(report);
      const changed = JSON.stringify(attempt) !== JSON.stringify(active.activity);
      active.activity = attempt;
      if (changed) this.publish({ type: 'activity', runId: active.runId, attempt });
    } catch (error) {
      // The next poll retries; the outcome is read again when the run ends.
      console.warn(`Could not read run ${active.runId}:`, error.message);
    } finally {
      active.polling = false;
    }
  }

  cancel() {
    const active = this.active;
    if (!active) return false;
    if (!active.cancelling) {
      active.cancelling = true;
      active.child.kill('SIGTERM');
      active.killTimer = setTimeout(() => active.child.kill('SIGKILL'), this.graceMs);
      this.publish({ type: 'cancelling', runId: active.runId });
    }
    return true;
  }

  async finish(active, code, signal) {
    clearInterval(active.timer);
    clearTimeout(active.killTimer);
    let report = null;
    let reportError = '';
    if (active.runId) {
      try {
        report = await this.inspect(active.runId, false);
      } catch (error) {
        reportError = error.message;
      }
    }
    const result = outcome({
      runId: active.runId,
      code,
      signal,
      stdout: Buffer.concat(active.stdout).toString('utf8'),
      stderrTail: active.stderr,
      report,
      reportError
    });
    if (this.active === active) this.active = null;
    this.publish({ type: 'finished', question: active.question, startedAt: active.startedAt, finishedAt: Date.now(), ...result });
    if (active.onExit) active.onExit();
  }

  inspect(runId, summary) {
    const args = [...this.stateArgs(), 'inspect', String(runId)];
    if (summary) args.push('--summary');
    return this.readJson(args);
  }

  readJson(args) {
    return new Promise((resolve, reject) => {
      execFile(
        this.config.binary,
        args,
        { env: this.env, maxBuffer: MAX_REPORT_BYTES, timeout: INSPECT_TIMEOUT_MS },
        (error, stdout, stderr) => {
          if (error) {
            reject(new Error((stderr || error.message).trim()));
            return;
          }
          try {
            resolve(JSON.parse(stdout));
          } catch {
            reject(new Error('Grundyoke returned an unreadable record'));
          }
        }
      );
    });
  }

  async listRuns(before) {
    if (!this.ready()) throw new Error('Grundyoke is not available. Start the desktop with run-grundyoke.py.');
    const args = [...this.stateArgs(), 'runs', '--limit', '20'];
    if (before != null) args.push('--before', String(validRunId(before, 'run')));
    return this.readJson(args);
  }

  selectThread(thread) {
    if (this.active) throw new Error('A run is active');
    this.thread = thread == null ? null : validRunId(thread, 'thread');
    return this.thread;
  }

  listThreads(before) {
    const args = [...this.stateArgs(), 'thread', 'list'];
    if (before != null) args.push('--before', String(validRunId(before, 'thread')));
    return this.readJson(args);
  }

  openThread(thread, offset = 0) {
    return this.readJson([...this.stateArgs(), 'thread', 'show', String(validRunId(thread, 'thread')), '--run-offset', String(offset)]);
  }

  diagnostics(filter) {
    return this.readJson([...this.stateArgs(), 'diagnostics', 'report', ...flags(filter)]);
  }

  attempt(id) {
    return this.readJson([...this.stateArgs(), 'diagnostics', 'attempt', String(validRunId(id, 'attempt'))]);
  }

  /** JSON Lines and Markdown are not one JSON document, so these do not use readJson. */
  readText(args) {
    return new Promise((resolve, reject) => {
      execFile(this.config.binary, args, { env: this.env, maxBuffer: MAX_REPORT_BYTES, timeout: INSPECT_TIMEOUT_MS },
        (error, stdout, stderr) => error
          ? reject(new Error(stderr.trim() || error.message))
          : resolve(stdout));
    });
  }

  async exportDiagnostics(filter) {
    return { jsonl: await this.readText([...this.stateArgs(), 'diagnostics', 'export', ...flags(filter)]) };
  }

  async review({ attempts, run }) {
    const args = [...this.stateArgs(), 'diagnostics', 'review', ...attempts.map((id) => `--attempt=${id}`)];
    if (run != null) args.push(`--run=${run}`);
    return { markdown: await this.readText(args) };
  }

  note(thread, text, supersedes) {
    const args = [...this.stateArgs(), 'thread', 'note', String(validRunId(thread, 'thread'))];
    if (supersedes != null) args.push('--supersedes', String(validRunId(supersedes, 'note')));
    return this.readJson([...args, '--', text]);
  }

  changeThread(thread, changes) {
    const args = [...this.stateArgs(), 'thread', 'change', String(validRunId(thread, 'thread'))];
    if (changes.title) args.push('--title=' + changes.title);
    if (changes.budgets) args.push('--budgets=' + JSON.stringify(changes.budgets));
    if (changes.temperament) args.push('--temperament-toml=' + changes.temperament);
    if (changes.model) args.push('--model=' + changes.model);
    for (const label of changes.add_labels ?? []) args.push('--add-label=' + label);
    for (const label of changes.remove_labels ?? []) args.push('--remove-label=' + label);
    return this.readJson(args);
  }

  listImports() {
    return this.readJson([...this.stateArgs(), 'imports']);
  }

  decideImport(request, approve) {
    return this.readJson([
      ...this.stateArgs(), 'imports', approve ? 'approve' : 'refuse', String(validRunId(request, 'import request'))
    ]);
  }

  saveThreadView(thread, chart, title) {
    const args = [...this.stateArgs(), 'thread', 'save-view', String(validRunId(thread, 'thread')), '--chart', chart];
    if (title != null) args.push('--title=' + title);
    return this.readJson(args);
  }

  async listViews(before, thread) {
    if (!this.ready()) throw new Error('Grundyoke is not available. Start the desktop with run-grundyoke.py.');
    const args = before == null ? {} : { before: validRunId(before, 'view') };
    if (thread != null) args.thread = validRunId(thread, 'thread');
    return this.readJson([...this.stateArgs(), 'observe', 'view_catalog', JSON.stringify(args)]);
  }

  async openView(viewId) {
    if (!this.ready()) throw new Error('Grundyoke is not available. Start the desktop with run-grundyoke.py.');
    const view = await this.readJson([
      ...this.stateArgs(), 'observe', 'view_catalog', JSON.stringify({ view: validRunId(viewId, 'view') })
    ]);
    let page;
    const rows = [];
    do {
      page = await this.readJson([
        ...this.stateArgs(), 'observe', 'result_page',
        JSON.stringify({ result: view.result_id, offset: rows.length, limit: view.rows - rows.length })
      ]);
      if (page.digest !== view.digest) throw new Error('The result digest differs from the saved view');
      rows.push(...page.rows);
    } while (page.rows.length && rows.length < view.rows && page.next_offset != null);
    return { view, page: { ...page, offset: 0, rows } };
  }

  /** Reads a recorded run, active or not, from CPM. */
  async open(runId) {
    const id = validRunId(runId);
    if (!this.ready()) throw new Error('Grundyoke is not available. Start the desktop with run-grundyoke.py.');
    return receipt(await this.inspect(id, false));
  }

  /** Cancels any active run and resolves once its process has exited. */
  shutdown() {
    const active = this.active;
    if (!active) return Promise.resolve();
    return new Promise((resolve) => {
      active.onExit = resolve;
      this.cancel();
    });
  }
}

module.exports = { GrundyokeRuns, configFromEnvironment, activeAttempt, outcome, receipt, validQuestion, validRunId };
