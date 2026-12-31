<script>
  // Wallace's conversation pane, adapted from Vux's WallacePaneView. Each
  // question is its own Grundyoke run; the main process reports progress, and
  // every outcome and receipt shown here is read back from CPM.
  import { onMount } from 'svelte';
  import WallaceMarkdown from './WallaceMarkdown.svelte';
  import ViewsPane from './ViewsPane.svelte';
  import TimelinePane from './TimelinePane.svelte';
  import DiagnosticsView from './DiagnosticsView.svelte';
  import { elapsed, recordedTime, OUTCOME_LABELS } from './format.js';

  const bridge = typeof window !== 'undefined' ? window.grundyoke : undefined;
  const suggestions = [
    'Which saved FEC links do you have? Give the link ID, both revisions, and the match counts.',
    'How many contributions matched in the saved 1980 link? Give me the coverage and link ID.',
    'Which datasets have been published so far, and what is the coverage of each?'
  ];

  let status = $state(null);
  let waking = $state(false);
  let loading = $state(true);
  let messages = $state([]);
  let draft = $state('');
  let working = $state(null);
  let now = $state(Date.now());
  let error = $state('');
  let runEntry = $state('');
  let opening = $state(false);
  let openError = $state('');
  let serverRuns = $state([]);
  let loadingRuns = $state(false);
  let runsError = $state('');
  let selected = $state(null);
  let viewsOpen = $state(false);
  let diagnosticsOpen = $state(false);
  let drawer = $state('');
  let threads = $state([]);
  let count = $state(0);
  let report = $state(null);
  let unthreaded = $state(false);
  let changing = $state(false);
  let saving = $state(false);
  let submitting = $state(false);
  let generation = 0;
  const busy = $derived(Boolean(working || changing || saving || submitting || loading));
  let requestedView = $state(null);
  let reducedMotion = $state(false);
  let transcript;

  const isRemote = $derived(status?.mode === 'remote');
  import PromptContext from './PromptContext.svelte';
  import Notepad from './Notepad.svelte';
  import ThreadSettings from './ThreadSettings.svelte';
  import ThreadsSidebar from './ThreadsSidebar.svelte';
  import { directory, timeline, conversation } from './threads.js';
  import ImportRequests from './ImportRequests.svelte';

  // Read on every run start as well as on change: browsers dispatch the
  // change event only while the window is rendering frames.
  const motion = typeof window !== 'undefined' ? window.matchMedia('(prefers-reduced-motion: reduce)') : null;

  onMount(() => {
    reducedMotion = motion.matches;
    const onMotion = () => { reducedMotion = motion.matches; };
    motion.addEventListener('change', onMotion);
    const stop = bridge?.onProgress(onProgress);
    void refresh();
    return () => { stop?.(); motion.removeEventListener('change', onMotion); };
  });

  $effect(() => {
    if (!working) return;
    now = Date.now();
    const timer = setInterval(() => { now = Date.now(); }, 1000);
    return () => clearInterval(timer);
  });

  $effect(() => {
    if (messages.length || working) transcript?.scrollTo({ top: transcript.scrollHeight, behavior: reducedMotion ? 'auto' : 'smooth' });
  });

  async function loadRuns(restore = false) {
    if (!status?.ready) return;
    const request = ++generation;
    loadingRuns = true;
    runsError = '';
    try {
      const id = status.thread;
      const listing = await directory(bridge);
      if (request !== generation) return;
      threads = listing.threads;
      count = listing.count;
      const data = id ? await timeline(bridge, id) : null;
      if (request !== generation) return;
      report = data;
      if (unthreaded) {
        const older = [];
        let page;
        do {
          page = await bridge.listRuns(page?.next_before);
          older.push(...page.runs.filter(run => run.thread_id == null));
        } while (page.next_before);
        if (request === generation) serverRuns = older;
      }
      if (restore && data) {
        const records = [];
        for (const run of data.runs) {
          if (run.run_id !== working?.runId) records.push(await bridge.openRun(run.run_id));
          if (request !== generation) return;
        }
        messages = conversation(records);
        if (working) messages.push({ id: crypto.randomUUID(), role: 'user', text: working.question, at: working.startedAt });
      }
    } catch (cause) {
      if (request === generation) runsError = message(cause);
    } finally {
      if (request === generation) loadingRuns = false;
    }
  }

  async function choose(id, older = false) {
    if (busy) return;
    changing = true;
    try {
      status.thread = await bridge.selectThread(id);
      unthreaded = older;
      drawer = older ? 'runs' : '';
      messages = [];
      serverRuns = [];
      report = selected = null;
      runEntry = draft = error = openError = '';
      viewsOpen = false;
      await loadRuns(true);
    } catch (cause) { error = message(cause); }
    finally { changing = false; }
  }

  async function updateThread(changes) {
    changing = true;
    try {
      const header = await bridge.changeThread(report.thread_id, changes);
      report = { ...report, ...header };
      await loadRuns();
    } catch (cause) {
      throw new Error(message(cause));
    } finally { changing = false; }
  }

  async function save(chart, title) {
    saving = true;
    openError = '';
    try {
      const view = await bridge.saveThreadView(status.thread, chart, title);
      showViews(view.view_id);
      return true;
    } catch (cause) {
      openError = message(cause);
      return false;
    } finally {
      await loadRuns(true);
      saving = false;
    }
  }

  async function refresh() {
    error = '';
    try {
      if (!bridge) return;
      status = await bridge.status();
      // A reloaded or reopened window picks up a run that is still active.
      if (status.active && !working) {
        working = { ...status.active };
        messages = [...messages, { id: crypto.randomUUID(), role: 'user', text: status.active.question, at: status.active.startedAt }];
      }
      if (status.ready) {
        await loadRuns(true);
      }
    } catch (cause) { error = message(cause); }
    finally { loading = false; }
  }

  function message(cause) {
    return String(cause?.message ?? cause).replace(/^Error invoking remote method '[^']+': (Error: )?/, '');
  }

  function onProgress(event) {
    // A suspended runtime host is being woken (decision 0025).
    if (event.type === 'waking' || event.type === 'awake') {
      waking = event.type === 'waking';
      return;
    }
    if (event.type === 'unconfirmed') {
      // A submission's reply was lost (decision 0029): show what was recorded
      // before the person decides to send it again.
      void refresh();
      return;
    }
    if (event.type === 'thread') {
      // The window's prompts form one thread (decision 0018).
      if (status) status = { ...status, thread: event.threadId };
      void loadRuns();
      return;
    }
    if (event.type === 'started') {
      reducedMotion = motion?.matches ?? false;
      working = { question: event.question, startedAt: event.startedAt, runId: null, activity: null, cancelling: false };
    } else if (event.type === 'finished') {
      working = null;
      messages = [...messages, {
        id: crypto.randomUUID(),
        role: 'assistant',
        at: event.finishedAt,
        runId: event.runId,
        status: event.status,
        text: event.answer,
        error: event.error,
        took: event.finishedAt - event.startedAt,
        receipt: event.receipt
      }];
      if (event.receipt) selected = event.receipt;
      void loadRuns();
    } else if (!working) {
      return;
    } else if (event.type === 'run') {
      working.runId = event.runId;
      void loadRuns();
    } else if (event.type === 'activity') {
      working.activity = event.attempt;
    } else if (event.type === 'cancelling') {
      working.cancelling = true;
    }
  }

  async function addNote(text, supersedes) {
    changing = true;
    try {
      await bridge.note(report.thread_id, text, supersedes);
      await loadRuns();
    } catch (cause) { throw new Error(message(cause)); }
    finally { changing = false; }
  }

  async function send(replay = null) {
    const text = replay?.objective ?? draft.trim();
    if (!text || busy || !bridge || !status?.ready) return;
    error = '';
    submitting = true;
    unthreaded = false;
    const sent = { id: crypto.randomUUID(), role: 'user', text, at: Date.now() };
    messages = [...messages, sent];
    if (!replay) draft = '';
    try {
      if (replay) await bridge.rerun(replay.runId);
      else await bridge.ask(text);
    } catch (cause) {
      error = message(cause);
      messages = messages.filter((item) => item.id !== sent.id);
      if (!replay) draft = text;
    } finally { submitting = false; }
  }

  async function cancel() {
    if (!working || working.cancelling) return;
    try { await bridge.cancel(); }
    catch (cause) { error = message(cause); }
  }

  async function openRun(id = runEntry) {
    openError = '';
    opening = true;
    try {
      const receipt = await bridge.openRun(String(id).trim());
      selected = receipt;
      runEntry = String(receipt.runId);
      if (!working && (receipt.threadId === status.thread || !status.thread)) messages = conversation([receipt]);
    } catch (cause) { openError = message(cause); }
    finally { opening = false; }
  }

  async function showReceipt(runId) {
    openError = '';
    viewsOpen = false;
    drawer = 'runs';
    try {
      selected = await bridge.openRun(String(runId));
      document.querySelector('.activity')?.scrollIntoView({ block: 'start' });
    }
    catch (cause) { openError = message(cause); }
  }

  function showViews(viewId = null) {
    requestedView = viewId;
    viewsOpen = true; diagnosticsOpen = false;
    drawer = '';
  }

  function messageTime(at) {
    const date = typeof at === 'number' ? new Date(at) : new Date(`${String(at).replace(' ', 'T')}Z`);
    return Number.isNaN(date.getTime()) ? '' : date.toLocaleTimeString([], { hour: '2-digit', minute: '2-digit' });
  }

  const toolCount = (receipt) => receipt?.attempts.length ?? 0;
  // Attempt errors that only repeat the run's recorded error are not listed twice.
  const problems = (receipt) => receipt?.attempts.filter((attempt) => attempt.error && attempt.error !== receipt.error) ?? [];
</script>

<div class="wallace-pane">
  <header class="pane-header">
    <div class="heading"><span class="wallace-symbol">◉</span><div><h1>Wallace</h1><p>Grundyoke <span> / {report?.profile.document.model ?? status?.model ?? '…'}</span>{#if status?.thread}<span class="thread-chip" title="This window's prompts are prompt runs of one thread">Thread {status.thread}</span>{/if}</p></div></div>
    <div class="header-actions">
      <span class="state-path" title={status?.state}>{status?.state ?? ''}</span>
      <span class="connection" class:online={status?.ready}><i></i>{waking ? 'Waking Smackstation…' : loading ? 'Checking Grundyoke' : status?.ready ? (isRemote ? 'Remote runtime ready' : 'Local runtime ready') : 'Grundyoke not available'}</span>
      {#each ['threads','runs'] as side}
        <button class="quiet toggle" aria-pressed={drawer === side} onclick={() => drawer = drawer === side ? '' : side}>{side}</button>
      {/each}
      <button class="quiet" aria-pressed={diagnosticsOpen} disabled={!status?.ready} onclick={() => { diagnosticsOpen = !diagnosticsOpen; viewsOpen = false; }}>{diagnosticsOpen ? 'Conversation' : 'Diagnostics'}</button>
      <button class="quiet" aria-pressed={viewsOpen} disabled={!status?.ready} onclick={() => viewsOpen ? (viewsOpen = false) : showViews()}>{viewsOpen ? 'Conversation' : 'Views'}</button>
    </div>
  </header>
  <div class="wallace-body">
    <aside class="directory" class:visible={drawer === 'threads'}>
      <ThreadsSidebar {threads} current={status?.thread} {unthreaded} {count} busy={busy || !status?.ready} {choose} />
    </aside>
    {#if diagnosticsOpen}
      {#key status?.thread}
        <DiagnosticsView {bridge} thread={status?.thread ?? null} />
      {/key}
    {/if}
    {#if viewsOpen}
      {#key requestedView}
        <ViewsPane {bridge} current={status?.thread ?? null} initialView={requestedView} onReceipt={showReceipt} />
      {/key}
    {/if}
    <section class="conversation" class:concealed={viewsOpen || diagnosticsOpen} aria-label="Conversation with Wallace">
      <div class="transcript" bind:this={transcript} role="log" aria-busy={Boolean(working)}>
        {#if !messages.length && !working}
          <div class="welcome-message">
            <div class="face" role="img" aria-label="Wallace's monochrome face"><span class="lens"></span><span class="brow left"></span><span class="brow right"></span><span class="eye left"></span><span class="eye right"></span><span class="mouth"></span></div>
            <span class="eyebrow">LOCAL RESEARCH, ON THE RECORD</span>
            <h2>Let’s work through it.</h2>
            <p>Ask about retained data, saved links, or official FEC and SEC sources. Each question becomes a Grundyoke run you can reopen.</p>
            <div class="suggestions">{#each suggestions as suggestion}<button onclick={() => { draft = suggestion; }}>{suggestion}<span>↗</span></button>{/each}</div>
          </div>
        {/if}
        {#each messages as item (item.id)}
          <article class="message" class:user={item.role === 'user'} class:failed={item.role === 'assistant' && item.status !== 'completed'}>
            <div class="message-meta">
              <strong>{item.role === 'user' ? 'You' : item.receipt?.actor === 'human' ? 'Human action' : 'Wallace'}</strong>
              <time>{messageTime(item.at)}</time>
              {#if item.reopened && item.role === 'user'}<span class="reopened">Reopened run {item.reopened}</span>{/if}
            </div>
            {#if item.role === 'user'}
              <div class="message-text">{item.text}</div>
            {:else if item.status === 'completed'}
              <WallaceMarkdown text={item.text || '_The run completed without an answer._'} />
            {:else}
              <div class="outcome" role={item.reopened ? undefined : 'alert'}>
                <strong>{item.runId ? `Run ${item.runId} ${OUTCOME_LABELS[item.status] ?? item.status}` : 'Grundyoke could not start'}</strong>
                {#if item.error}<pre>{item.error}</pre>{/if}
                {#each problems(item.receipt) as attempt (attempt.id)}
                  <span><code>{attempt.capability}</code> · attempt {attempt.id} · {attempt.status}: {attempt.error}</span>
                {/each}
              </div>
            {/if}
            {#if item.role === 'assistant' && item.status === 'completed' && item.receipt?.coverage}
              <div class="answer-coverage" aria-label="What this answer covers">
                <strong>Coverage</strong>
                {#each item.receipt.coverage as line (line.text)}
                  <span class:partial={line.partial}>{line.text}</span>
                {:else}
                  <span class="none">This run read no rows or document text.</span>
                {/each}
              </div>
            {/if}
            {#if item.role === 'assistant' && item.runId}
              <div class="run-receipt" aria-label="Run receipt">
                <span>Run <strong>{item.runId}</strong>{#if item.receipt?.model}{' · '}<code>{item.receipt.model}</code>{/if} · {OUTCOME_LABELS[item.status] ?? item.status} · {toolCount(item.receipt)} tool call{toolCount(item.receipt) === 1 ? '' : 's'}{#if item.took !== undefined}{' · '}{elapsed(item.took)}{/if}</span>
                <button class="receipt-open" onclick={() => showReceipt(item.runId)}>Open receipt ↗</button>
                {#if item.receipt?.input && item.receipt.threadId === status?.thread && item.status !== 'running'}
                  <button class="receipt-open" disabled={busy} onclick={() => send(item.receipt)}>Rerun #{item.runId}</button>
                  {#if item.receipt.input.rerun_of}<span>Rerun of #{item.receipt.input.rerun_of}</span>{/if}
                  {#if item.receipt.input.leaving.length}<span>Context rolling · {item.receipt.input.notes_written.length} notes written</span>{/if}
                {/if}
                {#each item.receipt?.views ?? [] as view (view.view_id)}
                  <button class="receipt-open" onclick={() => showViews(view.view_id)}>Open {view.title} ↗</button>
                {/each}
              </div>
            {/if}
          </article>
        {/each}
        {#if working}
          <div class="working" class:static={reducedMotion}>
            <div class="working-line">
              {#if !reducedMotion}<span class="dots" aria-hidden="true"><i></i><i></i><i></i></span>{:else}<span class="static-mark" aria-hidden="true">●</span>{/if}
              <strong role="status">{working.cancelling ? 'Cancelling…' : reducedMotion ? 'Wallace is working…' : 'Wallace is working'}</strong>
              <time class="elapsed" aria-label="Elapsed time">{elapsed(now - working.startedAt)}</time>
              <span class="run-chip" class:pending={!working.runId}>{working.runId ? `Run ${working.runId}` : 'Starting run'}</span>
              <button class="cancel" onclick={cancel} disabled={working.cancelling}>{working.cancelling ? 'Cancelling' : 'Cancel'}</button>
            </div>
            <div class="activity-line">
              {#if working.activity}Tool <code>{working.activity.capability}</code> · attempt {working.activity.id} · {working.activity.status}
              {:else if working.runId}Thinking. No tool attempt is active.
              {:else}Starting Grundyoke.{/if}
            </div>
          </div>
        {/if}
      </div>
      <div class="composer-area">
        {#if error}<div class="error" role="alert">{error}</div>{/if}
        {#if status?.ready}<ImportRequests {bridge} stamp={messages.length} busy={Boolean(working)} />{/if}
        {#if !loading && !status?.ready}<div class="connection-notice">{status?.error || (bridge ? 'Grundyoke is not available. Start the desktop with ./run-grundyoke.py.' : 'Open this page through ./run-grundyoke.py to connect to Grundyoke.')}<button onclick={() => void refresh()}>Check again</button></div>{/if}
        <form class="composer" onsubmit={(event) => { event.preventDefault(); void send(); }}>
          <label class="sr-only" for="wallace-message">Message Wallace</label>
          <textarea id="wallace-message" bind:value={draft} maxlength="12000" placeholder="Ask Wallace…" rows="3" onkeydown={(event) => { if (event.key === 'Enter' && !event.shiftKey && !event.isComposing) { event.preventDefault(); void send(); } }}></textarea>
          <div class="composer-bottom"><span>{status?.thread ? `Each question is a prompt run of thread ${status.thread}` : 'The first question starts a thread'}<span class="keyboard-hint">{' · Shift + Enter for a new line'}</span></span><button class="send" disabled={busy || !draft.trim() || !status?.ready}>{working ? 'Working…' : 'Send ↑'}</button></div>
        </form>
        <p class="composer-note">{isRemote && !status?.threadContext ? 'This server does not carry context between prompts.' : 'Wallace uses recent prompts and notes in this thread. Open a receipt to see which earlier prompts and notes were included.'}</p>
        <p class="composer-note">{isRemote ? 'Remote runs continue on the server if you close this window; use Cancel to stop a run.' : 'Answers and receipts are read from Grundyoke’s run record.'}</p>
      </div>
    </section>
    <aside class="context-panel" class:concealed={diagnosticsOpen} class:visible={drawer === 'runs'} aria-label="Runs and activity">
      {#if openError}<p class="open-error" role="alert">{openError}</p>{/if}
      {#if runsError}<p class="open-error" role="alert">{runsError}</p>{/if}
      {#if report}
        {#key report.thread_id}
          <ThreadSettings {report} {busy} update={updateThread} />
          {#if report.notepad}<Notepad {report} {busy} {addNote} />{/if}
          <TimelinePane {report} {busy} onReceipt={showReceipt} onView={showViews} {save} />
        {/key}
      {/if}
      <section>
        <div class="section-head">
          <h2>{unthreaded ? 'Unthreaded' : 'Open a run'}</h2>
          {#if bridge?.listRuns}
            <button class="quiet tiny" disabled={loadingRuns || !status?.ready} onclick={() => void loadRuns(!busy)}>{loadingRuns ? '…' : 'Refresh'}</button>
          {/if}
        </div>
        <form class="run-picker" onsubmit={(event) => { event.preventDefault(); void openRun(); }}>
          <label class="sr-only" for="run-id">Run ID</label>
          <input id="run-id" bind:value={runEntry} inputmode="numeric" placeholder="Run ID" />
          <button class="quiet" disabled={opening || !runEntry.trim() || !status?.ready}>{opening ? 'Opening' : 'Open'}</button>
        </form>
        {#if serverRuns.length}
          <ul class="run-list" aria-label="Recorded runs">
            {#each serverRuns as run (run.run_id)}
              <li>
                <button onclick={() => void openRun(run.run_id)} class:current={selected?.runId === run.run_id} title={run.objective}>
                  <span class="run-item-label"><strong>Run {run.run_id}</strong><small>{run.objective}</small></span>
                  <span class="chip {run.status}">{run.status}</span>
                </button>
              </li>
            {/each}
          </ul>
        {/if}
      </section>
      <section class="activity" aria-live="polite">
        <h2>Activity</h2>
        {#if selected}
          <div class="activity-head">
            <strong>Run {selected.runId}</strong><span class="chip {selected.status}">{selected.status}</span>
          </div>
          <p class="objective">{selected.objective}</p>
          {#if selected.input}
            <PromptContext input={selected.input} />
          {/if}
          <dl>
            <dt>Started</dt><dd>{recordedTime(selected.startedAt)}</dd>
            {#if selected.finishedAt}<dt>Finished</dt><dd>{recordedTime(selected.finishedAt)}</dd>{/if}
          </dl>
          {#if selected.error}<pre class="recorded-error">{selected.error}</pre>{/if}
          <ol class="attempts">
            {#each selected.attempts as attempt (attempt.id)}
              <li class={attempt.status}>
                <div><code>{attempt.capability}</code><span class="chip {attempt.status}">{attempt.status}</span><small>#{attempt.id}</small></div>
                {#if attempt.arguments && attempt.arguments !== '{}'}<small class="arguments">{attempt.arguments}</small>{/if}
                {#if attempt.decision}<small class="arguments">Policy · {attempt.decision}</small>{/if}
                {#each attempt.evidence ?? [] as item}
                  <small class="attempt-evidence" title={item.digest || item.detail || item.value}><strong>{item.label}:</strong> <code>{item.value}</code></small>
                {/each}
                {#if attempt.error}<small class="attempt-error">{attempt.error}</small>{/if}
              </li>
            {:else}
              <li class="empty">No tool attempts recorded.</li>
            {/each}
          </ol>
          {#each selected.revisions as revision (revision.id)}
            <p class="evidence">Revision {revision.id} · {revision.table} · cycle {revision.cycle} · {revision.rows?.toLocaleString()} rows · {revision.coverage}</p>
          {/each}
          {#each selected.links as link (link.id)}
            <p class="evidence">Link {link.id} · revision {link.left} → {link.right} on {link.field} · {link.matched?.toLocaleString()} matched, {link.unmatched?.toLocaleString()} unmatched · <code title={link.digest}>{link.digest.slice(0, 12)}…</code></p>
          {/each}
        {:else}
          <p class="context-help">The tool attempts of a finished or reopened run appear here.</p>
        {/if}
      </section>
    </aside>
  </div>
</div>

<style>
  .wallace-pane{height:100%;min-height:0;display:flex;flex-direction:column;background:radial-gradient(ellipse at 25% 0,#31233c38,transparent 50%),#0a0f17;color:#e4eaf4;container-type:inline-size}
  .pane-header{display:flex;align-items:center;justify-content:space-between;gap:16px;padding:21px 27px;border-bottom:1px solid #263244;background:#101723b3}
  .heading{display:flex;gap:13px;align-items:center}
  .wallace-symbol{display:grid;place-items:center;width:37px;height:37px;border:1px solid #6e5b85;border-radius:11px;color:#cbb2ed;background:#30233e}
  h1{font:normal 25px Georgia,serif;margin:0 0 4px}
  .heading p{font-size:10px;color:#b0baca;margin:0}.heading p span{color:#7c90a8}
  .header-actions{display:flex;align-items:center;gap:15px;min-width:0}
  .state-path{font:9px ui-monospace,monospace;color:#6f829c;overflow:hidden;text-overflow:ellipsis;white-space:nowrap;max-width:320px}
  .connection{display:flex;align-items:center;gap:6px;font-size:10px;color:#8c9eb4;white-space:nowrap}
  .connection i{display:inline-block;width:6px;height:6px;border-radius:50%;background:#607087}
  .connection.online{color:#a7d2bd}.connection.online i{background:#77bb99}
  .quiet{border:1px solid #36465c;border-radius:6px;background:#152032;color:#b4c3d7;padding:7px 9px;font-size:10px;cursor:pointer}
  button:disabled{opacity:.4;cursor:default}
  button:focus-visible,textarea:focus-visible,input:focus-visible{outline:2px solid #b397db;outline-offset:3px}
  .wallace-body{display:grid;position:relative;grid-template-columns:clamp(190px,19%,260px) minmax(0,1fr) 288px;flex:1;min-height:0}
  .conversation.concealed,.context-panel.concealed{display:none}
  .conversation{display:flex;flex-direction:column;min-height:0;min-width:0}
  .transcript{overflow:auto;flex:1;min-height:0;padding:24px clamp(20px,4vw,62px);scrollbar-gutter:stable}
  .welcome-message{max-width:600px;margin:clamp(20px,5vh,65px) auto 20px;text-align:center}
  .eyebrow{display:block;font-size:9px;letter-spacing:.19em;color:#a18abf;margin-top:24px}
  h2{font:normal 31px Georgia,serif;margin:13px 0}
  .welcome-message p{font-size:13px;line-height:1.8;color:#93a5bb;max-width:440px;margin:0 auto}
  .face{position:relative;width:82px;height:67px;border:2px solid #abb3bb;border-radius:13px;margin:0 auto;background:#141a21;box-shadow:0 0 35px #b8c1d00b}
  .lens{position:absolute;width:9px;height:9px;border:2px solid #bbc6cf;border-radius:50%;top:5px;left:34px}
  .eye{position:absolute;top:31px;width:14px;height:12px;background:#e0e5e8;border-radius:50%}
  .left{left:17px}.right{right:17px}
  .brow{position:absolute;top:24px;width:17px;height:3px;background:#dce2e7}.brow.left{transform:rotate(12deg)}.brow.right{transform:rotate(-12deg)}
  .mouth{position:absolute;bottom:10px;left:29px;width:24px;height:3px;border-radius:2px;background:#aab7c2}
  .suggestions{display:grid;gap:8px;margin:28px auto 0;max-width:480px}
  .suggestions button{display:flex;align-items:center;justify-content:space-between;gap:13px;text-align:left;border:1px solid #2b3548;background:#141b28;border-radius:8px;padding:13px 15px;color:#b5c2d4;font-size:11px;line-height:1.5;cursor:pointer}
  .suggestions button:hover{border-color:#79618f;background:#201c2d}.suggestions span{color:#9b81b8}
  .message{max-width:760px;padding:19px 0;border-bottom:1px solid #222c3b;margin:0 auto}
  .message.user{padding:16px 18px;margin-bottom:10px;background:#1d2030;border:1px solid #38334d;border-radius:9px}
  .message-meta{display:flex;gap:12px;align-items:center;margin-bottom:9px;font-size:11px}
  .message-meta strong{color:#d0b9ed}.user .message-meta strong{color:#bbc7d9}
  .message-meta time{font-size:9px;color:#6f829c}
  .reopened{font-size:9px;color:#a18abf;letter-spacing:.06em}
  .message-text{white-space:pre-wrap;overflow-wrap:anywhere;font-size:13px;line-height:1.8;color:#d1dbe9}
  .outcome{display:grid;gap:5px;border:1px solid #725148;background:#35201e;color:#e8b4a5;padding:10px 12px;border-radius:7px;font-size:11px;line-height:1.6}
  .outcome strong{font-size:12px;color:#f1c4b6}
  .outcome pre{margin:0;white-space:pre-wrap;overflow-wrap:anywhere;font:11px/1.55 ui-monospace,monospace;color:#f0cfc4}
  .outcome code,.activity-line code{font:10px ui-monospace,monospace}
  .answer-coverage{display:grid;gap:3px;margin-top:10px;padding:0 10px;font-size:10px;line-height:1.5;color:#93a5bb;overflow-wrap:anywhere}
  .answer-coverage strong{font-size:9px;letter-spacing:.14em;text-transform:uppercase;color:#7c90a8}
  .answer-coverage .partial{color:#e0c07a}
  .run-receipt{display:flex;flex-wrap:wrap;align-items:center;justify-content:space-between;gap:10px;margin-top:10px;padding:8px 10px;border:1px solid #2f4a3d;border-radius:6px;background:#0f1a16;font-size:10px;line-height:1.5;color:#a9c7b5}
  .failed .run-receipt{border-color:#4d3b3a;background:#1a1314;color:#cfb3ab}
  .receipt-open{background:#16251e;border:1px solid #3e6552;border-radius:5px;color:#bfe0cc;padding:4px 8px;font-size:10px;cursor:pointer;white-space:nowrap}
  .working{max-width:760px;margin:16px auto;padding:12px 14px;border:1px solid #38334d;border-radius:9px;background:#141826}
  .working-line{display:flex;gap:10px;align-items:center;font-size:12px;color:#d7c6ef;flex-wrap:wrap}
  .working-line strong{font-weight:600}
  .dots{display:inline-flex;gap:4px;align-items:center}
  .dots i{width:6px;height:6px;border-radius:50%;background:#bfa2dd;animation:pulse 1.2s ease-in-out infinite}
  .dots i:nth-child(2){animation-delay:.2s}.dots i:nth-child(3){animation-delay:.4s}
  @keyframes pulse{0%,80%,100%{opacity:.25;transform:translateY(0)}40%{opacity:1;transform:translateY(-3px)}}
  .static-mark{color:#bfa2dd;font-size:9px}
  .elapsed{font:11px ui-monospace,monospace;color:#acbad0;font-variant-numeric:tabular-nums}
  .run-chip{font:10px ui-monospace,monospace;color:#cfe3d6;border:1px solid #2f4a3d;background:#0f1a16;border-radius:5px;padding:2px 6px}
  .thread-chip{margin-left:8px;font:10px ui-monospace,monospace;color:#cdbfe6;border:1px solid #4a3d63;background:#1a1527;border-radius:5px;padding:1px 6px}
  .run-chip.pending{color:#8c9eb4;border-color:#36465c;background:#152032}
  .cancel{margin-left:auto;border:1px solid #8a5a52;border-radius:6px;background:#35201e;color:#f1c4b6;padding:5px 10px;font-size:11px;cursor:pointer}
  .activity-line{margin-top:7px;font-size:11px;color:#93a5bb}
  @media (prefers-reduced-motion: reduce){.dots i{animation:none;opacity:.8}}
  .composer-area{padding:13px clamp(20px,4vw,62px) 15px;border-top:1px solid #202c3e}
  .composer{border:1px solid #51435f;border-radius:10px;background:#111925;overflow:hidden}
  textarea{display:block;resize:vertical;width:100%;max-height:180px;min-height:70px;box-sizing:border-box;background:transparent;color:#e7eaf4;border:0;padding:15px;font:13px/1.6 system-ui}
  textarea:focus{outline:none}
  .composer:focus-within{border-color:#aa87cc;box-shadow:0 0 0 1px #aa87cc35}
  .composer-bottom{display:flex;justify-content:space-between;align-items:center;gap:10px;padding:0 11px 11px}
  .composer-bottom>span{font-size:9px;color:#8b9bb2}.keyboard-hint{color:#64758d}
  .send{border:1px solid #a17ac3;border-radius:6px;background:#745293;color:#fff;padding:8px 13px;cursor:pointer;font-size:11px;font-weight:600}
  .composer-note{font-size:10px;line-height:1.5;color:var(--text-soft);text-align:center;margin:9px 0 0}
  .context-panel{border-left:1px solid #263244;background:#0e1520;padding:8px 19px;overflow:auto;min-height:0}
  .context-panel section{padding:19px 0;border-bottom:1px solid #233044}
  .section-head{display:flex;align-items:center;justify-content:space-between;gap:8px;margin-bottom:13px}
  .context-panel h2{font:600 10px system-ui;text-transform:uppercase;letter-spacing:.1em;color:#a7b5c8;margin:0}
  .quiet.tiny{padding:3px 7px;font-size:9px}
  .run-picker{display:flex;gap:7px}
  .run-picker input{flex:1;min-width:0;border:1px solid #36465c;border-radius:6px;background:#111925;color:#e7eaf4;padding:7px 9px;font-size:11px}
  .open-error{font-size:10px;color:#e8b4a5;margin:8px 0 0}
  .run-list{list-style:none;padding:0;margin:12px 0 0;display:grid;gap:5px;max-height:220px;overflow:auto}
  .run-list button{display:flex;justify-content:space-between;align-items:center;gap:8px;width:100%;border:1px solid #2b3548;background:#141b28;border-radius:6px;padding:6px 8px;font-size:10px;color:#b5c2d4;cursor:pointer;text-align:left}
  .run-list button.current{border-color:#79618f;background:#201c2d}
  .run-item-label{display:grid;gap:2px;min-width:0;flex:1}
  .run-item-label strong{font-weight:600;color:#d6e0ee}
  .run-item-label small{font-size:9px;color:#7f93ab;white-space:nowrap;overflow:hidden;text-overflow:ellipsis}
  .chip{font-size:9px;border-radius:4px;padding:1px 5px;border:1px solid #36465c;color:#a6b8cf}
  .chip.completed{border-color:#3e6552;color:#a7d2bd}
  .chip.failed,.chip.denied{border-color:#8a5a52;color:#f0b4a5}
  .chip.cancelled,.chip.interrupted,.chip.stopped{border-color:#7a6740;color:#e5cf96}
  .chip.running,.chip.queued{border-color:#6e5b85;color:#cbb2ed}
  .activity-head{display:flex;gap:8px;align-items:center;font-size:12px}
  .objective{font-size:11px;line-height:1.6;color:#c4cfdf;margin:8px 0;overflow-wrap:anywhere}
  dl{display:grid;grid-template-columns:auto 1fr;gap:2px 10px;font-size:10px;color:#879bb3;margin:0 0 8px}
  dt{color:#6f829c}dd{margin:0}
  .recorded-error{white-space:pre-wrap;overflow-wrap:anywhere;font:10px/1.5 ui-monospace,monospace;color:#f0cfc4;background:#35201e;border:1px solid #725148;border-radius:6px;padding:8px;margin:0 0 10px}
  .attempts{list-style:none;padding:0;margin:0;display:grid;gap:6px}
  .attempts li{border:1px solid #233044;border-radius:6px;padding:6px 8px;display:grid;gap:3px;background:#101826}
  .attempts li div{display:flex;gap:6px;align-items:center}
  .attempts code{font:10px ui-monospace,monospace;color:#dbe4f2}
  .attempts small{font-size:9px;color:#6f829c}
  .attempts .arguments{font:9px/1.45 ui-monospace,monospace;color:#7f93ab;overflow-wrap:anywhere}
  .attempts .attempt-evidence{font-size:9px;line-height:1.5;color:#a9c7b5;overflow-wrap:anywhere}
  .attempts .attempt-evidence strong{color:#8eb59f;font-weight:600}
  .attempts .attempt-evidence code{font:9px ui-monospace,monospace;color:#cfe3d6}
  .attempts .attempt-error{font-size:10px;line-height:1.5;color:#f0b4a5;overflow-wrap:anywhere}
  .attempts .empty{font-size:10px;color:#7288a3}
  .evidence{font-size:10px;line-height:1.6;color:#a9c7b5;margin:8px 0 0;overflow-wrap:anywhere}
  .evidence code{font:9px ui-monospace,monospace}
  .context-help{font-size:10px;line-height:1.8;color:#879bb3;margin:0}
  .error,.connection-notice{border:1px solid #725148;background:#35201e;color:#e8b4a5;padding:10px;border-radius:7px;margin-bottom:10px;font-size:11px;line-height:1.6}
  .connection-notice{border-color:#3a4a62;background:#141e2d;color:#a6b8cf}
  .connection-notice button{background:transparent;border:0;color:#c9b0e9;text-decoration:underline;cursor:pointer;font-size:10px;margin-left:8px}
  .sr-only{position:absolute;width:1px;height:1px;overflow:hidden;clip-path:inset(50%)}
  .directory{overflow:auto;background:#0e1520;border-right:1px solid #263244}
  .toggle{display:none;text-transform:capitalize}
  @container(max-width:1000px){
    .wallace-body{grid-template-columns:minmax(0,1fr)}
    .state-path,.connection,.directory,.context-panel{display:none}
    .toggle{display:block}
    .visible{display:block;position:absolute;inset:0 auto 0 0;width:280px;z-index:2;box-shadow:0 0 24px #05080d}
    .context-panel.visible{left:auto;right:0}
    .transcript{padding:18px}.composer-area{padding:12px 18px}
  }
</style>
