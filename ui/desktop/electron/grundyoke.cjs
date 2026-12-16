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

const MAX_QUESTION_CHARS = 12000;
const MAX_STDOUT_BYTES = 8 * 1024 * 1024;
const STDERR_TAIL_CHARS = 16 * 1024;
const MAX_REPORT_BYTES = 64 * 1024 * 1024;
const INSPECT_TIMEOUT_MS = 30000;

function configFromEnvironment(env) {
  return {
    binary: env.GRUNDYOKE_DESKTOP_BINARY || '',
    state: env.GRUNDYOKE_DESKTOP_STATE || '',
    model: env.GRUNDYOKE_DESKTOP_MODEL || 'qwen3.5:9b',
    fullImport: env.GRUNDYOKE_DESKTOP_FULL_IMPORT === '1'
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

/** Reduces a full `grundyoke inspect` report to what the receipt shows. */
function receipt(report) {
  const run = report.run;
  const attempts = (report.attempts || []).map((attempt) => ({
    id: attempt.id,
    capability: attempt.capability,
    status: attempt.status,
    arguments: compact(attempt.arguments, 160),
    decision: attempt.decision || '',
    error: attempt.output && typeof attempt.output.error === 'string' ? attempt.output.error : '',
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
    runId: run.id,
    status: run.status,
    objective: run.objective,
    answer: recorded && typeof recorded.answer === 'string' ? recorded.answer : '',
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

class GrundyokeRuns {
  /**
   * @param config From configFromEnvironment.
   * @param publish Receives progress events for the window.
   */
  constructor(config, publish, { env = process.env, pollMs = 1000, graceMs = 10000 } = {}) {
    this.config = config;
    this.publish = publish;
    this.env = env;
    this.pollMs = pollMs;
    this.graceMs = graceMs;
    this.active = null;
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
    return { ready: this.ready(), model: this.config.model, state: this.config.state, active };
  }

  stateArgs() {
    return ['--state', this.config.state];
  }

  ask(question) {
    const text = validQuestion(question);
    if (this.active) throw new Error('Wallace is already working on a question');
    if (!this.ready()) throw new Error('Grundyoke is not available. Start the desktop with run-grundyoke.py.');
    const args = [...this.stateArgs()];
    if (this.config.fullImport) args.push('--allow-full-import');
    args.push('wallace', '--model', this.config.model, '--', text);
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

  async listViews(before) {
    if (!this.ready()) throw new Error('Grundyoke is not available. Start the desktop with run-grundyoke.py.');
    const args = before == null ? {} : { before: validRunId(before, 'view') };
    return this.readJson([...this.stateArgs(), 'observe', 'view_catalog', JSON.stringify(args)]);
  }

  async openView(viewId) {
    if (!this.ready()) throw new Error('Grundyoke is not available. Start the desktop with run-grundyoke.py.');
    const view = await this.readJson([
      ...this.stateArgs(), 'observe', 'view_catalog', JSON.stringify({ view: validRunId(viewId, 'view') })
    ]);
    const page = await this.readJson([
      ...this.stateArgs(), 'observe', 'result_page', JSON.stringify({ result: view.result_id, limit: view.rows })
    ]);
    if (page.digest !== view.digest) throw new Error('The result digest differs from the saved view');
    return { view, page };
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
