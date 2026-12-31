<script>
  // Operator diagnostics (plan 0032) for one thread or all of them: runs,
  // attempts on a timeline with value lineage, per-tool counts, search, whole
  // attempt detail, review copies and JSON Lines export. Read-only; CPM
  // classifies, counts, searches and traces.
  import { onMount } from 'svelte';
  import { lanes, duration, matches, totals, utcBound, reviewSelection } from './diagnostics.js';
  import LineageLines from './LineageLines.svelte';
  import { zonedTime } from './format.js';

  let { bridge, thread } = $props();
  let report = $state(null);
  let filter = $state({});
  // What CPM narrows before counting. 'here' is the open thread.
  let scope = $state({ threads: 'here', model: '', from: '', to: '', search: '' });
  let picked = $state([]);
  let detail = $state(null);
  let error = $state('');
  let notice = $state('');
  let loading = $state(false);
  let request = 0;
  let loads = 0;

  onMount(() => {
    if (!thread) scope.threads = 'all';
    void load();
  });

  function scoped() {
    const chosen = scope.threads === 'here' ? thread : scope.threads === 'all' ? null : Number(scope.threads);
    const wanted = {
      thread: chosen, model: scope.model, since: utcBound(scope.from),
      before: utcBound(scope.to, 1), search: scope.search.trim()
    };
    return Object.fromEntries(Object.entries(wanted).filter(([, value]) => value));
  }

  async function load() {
    const turn = ++loads;
    loading = true;
    error = notice = '';
    try {
      const next = await bridge.diagnostics(scoped());
      if (turn !== loads) return;
      report = next;
      picked = [];
      filter = {};
    } catch (cause) { if (turn === loads) error = cause?.message ?? String(cause); }
    finally { if (turn === loads) loading = false; }
  }

  async function open(id) {
    const turn = ++request;
    error = '';
    try {
      const record = await bridge.attempt(id);
      if (turn === request) detail = record;
    } catch (cause) { error = cause?.message ?? String(cause); }
  }

  async function save() {
    error = notice = '';
    try {
      const view = $state.snapshot(filter);
      const saved = await bridge.exportDiagnostics({ ...scoped(), ...view });
      if (saved) notice = `Saved ${saved.rows} attempts to ${saved.path}`;
    } catch (cause) { error = cause?.message ?? String(cause); }
  }

  async function review(to) {
    error = notice = '';
    try {
      const done = await bridge.review($state.snapshot(selection), to);
      if (done) notice = done.path ? `Saved the review to ${done.path}` : `Copied ${done.characters} characters for review`;
    } catch (cause) { error = cause?.message ?? String(cause); }
  }

  const pick = (id) => { picked = picked.includes(id) ? picked.filter((other) => other !== id) : [...picked, id]; };

  async function copy(value) {
    await bridge.copy(typeof value === 'string' ? value : JSON.stringify(value, null, 2));
    notice = 'Copied';
  }

  const narrow = (changes) => { picked = []; filter = { ...(filter.run != null ? { run: filter.run } : {}), ...changes }; };
  const chooseRun = (run) => { picked = []; filter = run == null ? { ...filter, run: undefined } : { ...filter, run }; };

  const all = $derived(report?.runs.flatMap((run) => run.attempts) ?? []);
  const sum = $derived(totals(report?.tools ?? []));
  const shown = $derived(all.filter((attempt) => matches(attempt, filter)));
  const groups = $derived((report?.runs ?? [])
    .filter((run) => filter.run == null || run.run_id === filter.run)
    .map((run) => ({ run, lanes: run.attempts.length ? lanes(run.attempts).filter((lane) => matches(lane.attempt, filter)) : [] }))
    // Across threads, runs with nothing to show would bury the ones with calls.
    .filter((group) => group.lanes.length || report.thread_id != null));
  const unsourced = $derived(all.filter((attempt) => attempt.unsourced > 0).length);
  const selection = $derived(reviewSelection(picked, shown, filter));
  const reviewing = $derived(selection.run != null ? `run ${selection.run}` : `${selection.attempts.length} calls`);
  const tool = $derived(report?.tools.find((entry) => entry.tool === filter.tool));
  const text = (value) => typeof value === 'string' ? value : JSON.stringify(value, null, 2);
  const tokens = (count) => count == null ? 'not reported' : count.toLocaleString();
</script>

<section class="diagnostics" aria-label="Run diagnostics">
  <header>
    <div>
      <h2>{report?.thread_id != null ? `Thread ${report.thread_id}` : report ? 'All threads' : 'Diagnostics'}</h2>
      {#if report}
        <p>{report.runs.length} runs · {sum.calls} of {report.total} recorded calls · as of {zonedTime(report.as_of)}</p>
      {/if}
    </div>
    <div class="actions">
      <button onclick={() => void load()} disabled={loading}>{loading ? 'Loading' : 'Refresh'}</button>
      <button onclick={() => void review('clipboard')} disabled={!shown.length && !picked.length}>Copy {reviewing} for review</button>
      <button onclick={() => void review('file')} disabled={!shown.length && !picked.length}>Save review</button>
      <button onclick={() => void save()} disabled={!shown.length}>Export {shown.length} (JSONL)</button>
    </div>
  </header>
  <form class="scope" onsubmit={(event) => { event.preventDefault(); void load(); }}>
    <select aria-label="Threads" bind:value={scope.threads} onchange={() => void load()}>
      {#if thread}<option value="here">This thread</option>{/if}
      <option value="all">All threads</option>
      {#each report?.threads ?? [] as id (id)}{#if id !== thread}<option value={String(id)}>Thread {id}</option>{/if}{/each}
    </select>
    <select aria-label="Model" bind:value={scope.model} onchange={() => void load()}>
      <option value="">Any model</option>
      {#each report?.models ?? [] as model (model)}<option value={model}>{model}</option>{/each}
    </select>
    <label>From <input type="date" bind:value={scope.from} onchange={() => void load()} /></label>
    <label>To <input type="date" bind:value={scope.to} onchange={() => void load()} /></label>
    <input class="search" type="search" placeholder="Search objectives, arguments, results, errors" aria-label="Search" bind:value={scope.search} />
    <button type="submit" disabled={loading}>Search</button>
  </form>
  {#if error}<p class="error" role="alert">{error}</p>{/if}
  {#if notice}<p class="notice" role="status">{notice}</p>{/if}

  {#if report}
    <div class="cards" role="list" aria-label="Runs">
      {#each report.runs as run (run.run_id)}
        <button class="card" class:current={filter.run === run.run_id} onclick={() => chooseRun(filter.run === run.run_id ? null : run.run_id)} title={run.objective}>
          <strong>Run {run.run_id} <span class="chip">{run.status}</span></strong>
          <small>{run.objective}</small>
          <span class="strip" aria-hidden="true">{#each run.attempts as attempt (attempt.attempt_id)}<i class={attempt.outcome ?? 'running'}></i>{/each}</span>
        </button>
      {/each}
    </div>

    <div class="counts">
      <button class:current={!filter.tool && !filter.outcome && !filter.status && !filter.class && !filter.unsourced} onclick={() => narrow({})}>All {sum.calls}</button>
      {#each Object.entries(sum.outcomes) as [outcome, count] (outcome)}
        <button class={outcome} class:current={!filter.tool && filter.outcome === outcome} onclick={() => narrow({ outcome })}>{outcome} {count}/{sum.calls}</button>
      {/each}
      <button class="denied" class:current={!filter.tool && filter.status === 'denied'} onclick={() => narrow({ status: 'denied' })}>violations {sum.violations}/{sum.calls}</button>
      <button class:current={filter.unsourced} onclick={() => narrow({ unsourced: true })} title="Calls using a value with no recorded source. A flag to review, not a finding.">unsourced values {unsourced}/{sum.calls}</button>
    </div>
    <div class="counts tools" aria-label="Tools">
      {#each report.tools as entry (entry.tool)}
        <button class:current={filter.tool === entry.tool} onclick={() => narrow(filter.tool === entry.tool ? {} : { tool: entry.tool })}>{entry.tool} <span>{entry.calls.length}</span></button>
      {/each}
    </div>

    {#if tool}
      <div class="summary" aria-label="Tool summary">
        <strong>{tool.tool} {report.thread_id != null ? 'in this thread' : 'across threads'}</strong>
        <div class="counts">
          {#each Object.entries(tool.outcomes) as [outcome, ids] (outcome)}
            <button class={outcome} class:current={filter.outcome === outcome} onclick={() => narrow({ tool: tool.tool, outcome })}>{outcome} {ids.length}/{tool.calls.length}</button>
          {/each}
          <button class="denied" class:current={filter.status === 'denied'} onclick={() => narrow({ tool: tool.tool, status: 'denied' })}>violations {tool.violations.length}/{tool.calls.length}</button>
          {#each Object.entries(tool.classes) as [name, ids] (name)}
            <button class:current={filter.class === name} onclick={() => narrow({ tool: tool.tool, class: name })}>{name.replace('_', ' ')} {ids.length}/{tool.calls.length}</button>
          {/each}
        </div>
      </div>
    {/if}

    <div class="split">
      <div class="timeline">
        {#each groups as { run, lanes: rows } (run.run_id)}
          <h3>{run.thread_id != null ? `Thread ${run.thread_id} › ` : ''}Run {run.run_id}<small>{run.model ?? ''}{run.profile_sha256 ? ` · profile ${run.profile_sha256.slice(0, 8)}` : ''} · {zonedTime(run.started_at)}</small></h3>
          {#if report.thread_id == null}<p class="objective" title={run.objective}>{run.objective}</p>{/if}
          {#if run.turns?.length}
            <p class="caveat" title="What the model server reported for each turn. If it cut the prompt to fit, the count is of what was left.">Tokens in / out by turn: {run.turns.map((turn) => `${turn.turn}: ${tokens(turn.input_tokens)} / ${tokens(turn.output_tokens)}${turn.finish_reason && turn.finish_reason !== 'completed' ? ` (${turn.finish_reason.replaceAll('_', ' ')})` : ''}`).join(' · ')}</p>
          {/if}
          <LineageLines {rows} selected={detail?.attempt_id}>
            {#each rows as lane (lane.attempt.attempt_id)}
              <div class="row">
                <input type="checkbox" aria-label="Select attempt {lane.attempt.attempt_id} for review" checked={picked.includes(lane.attempt.attempt_id)} onchange={() => pick(lane.attempt.attempt_id)} />
                <button class="lane" class:current={detail?.attempt_id === lane.attempt.attempt_id} onclick={() => void open(lane.attempt.attempt_id)} title={lane.attempt.error ?? ''}>
                  <span class="name">#{lane.attempt.attempt_id} {lane.attempt.tool}</span>
                  <span class="track" data-track={lane.attempt.attempt_id}><i class="{lane.attempt.outcome ?? 'running'}" class:approximate={!lane.exact} style="left:{lane.left}%;width:{lane.width}%"></i></span>
                  <span class="took">{duration(lane)}</span>
                  <span class="verdict {lane.attempt.outcome}">{lane.attempt.status} · {lane.attempt.class?.replace('_', ' ') ?? lane.attempt.outcome ?? ''}{lane.attempt.unsourced ? ` · ${lane.attempt.unsourced} unsourced` : ''}</span>
                  {#if lane.attempt.error}<span class="why">{lane.attempt.error}{lane.attempt.error_clipped ? ' … (shortened)' : ''}</span>{/if}
                </button>
              </div>
            {:else}
              <p class="empty">No calls match in this run.</p>
            {/each}
          </LineageLines>
        {:else}
          <p class="empty">Nothing matches.</p>
        {/each}
        <p class="caveat">Each run has its own time scale. A line shows that a later call used a value an earlier one returned, within one run. It does not establish causality. Hatched bars have whole-second times only.</p>
      </div>

      <aside class="detail" aria-label="Attempt detail">
        {#if detail}
          <h3>Attempt {detail.attempt_id} · {detail.tool}<button onclick={() => void copy(detail)}>Copy all</button></h3>
          <p class="path">Thread {detail.thread_id ?? '—'} › <button class="link" onclick={() => chooseRun(detail.run_id)}>Run {detail.run_id}</button></p>
          <p class="objective">{detail.objective}</p>
          <dl>
            <dt>Status</dt><dd>{detail.status}</dd>
            <dt>Outcome</dt><dd>{detail.outcome ?? '—'}</dd>
            <dt>Class</dt><dd>{detail.class ?? '—'}</dd>
            <dt>Decision</dt><dd>{detail.decision ?? '—'}</dd>
            <dt>Model</dt><dd>{detail.model ?? '—'}</dd>
            <dt>Started</dt><dd>{zonedTime(detail.started_at)}</dd>
            <dt>Finished</dt><dd>{zonedTime(detail.finished_at) || '—'}</dd>
            {#if detail.phases?.length}<dt>Phases</dt><dd>{detail.phases.map((phase) => `${phase.name} ${phase.ms} ms`).join(' · ')}</dd>{/if}
            {#if detail.output?.component}
              {@const part = detail.output.component}
              <dt>Component</dt><dd>{part.component_id} {part.version}{part.source ? ` from ${part.source}` : ''}</dd>
              <dt>Failure</dt><dd>{part.kind}</dd>
              <dt>Remedy</dt><dd>{part.remedy}</dd>
            {/if}
          </dl>
          {#if detail.lineage?.length}
            <h4>Where its values came from</h4>
            <ul class="sources">
              {#each detail.lineage as entry (entry.value)}
                <li class:flag={!entry.source}>
                  <code>{entry.value.slice(0, 24)}…</code>
                  {#if entry.from}<button class="link" onclick={() => void open(entry.from)}>returned by #{entry.from}</button>
                  {:else if entry.source === 'prompt'}in the prompt
                  {:else if entry.source === 'context'}in the thread context
                  {:else if entry.source === 'registry'}a registered artifact
                  {:else}no recorded source, review it{/if}
                </li>
              {/each}
            </ul>
          {/if}
          {#each [['Arguments', detail.arguments], ['Output', detail.output]] as [label, value] (label)}
            <h4>{label}<button onclick={() => void copy(value)}>Copy</button></h4>
            <pre>{value == null ? 'Nothing recorded' : text(value)}</pre>
          {/each}
          {#if detail.policy}<details><summary>Policy source</summary><pre>{detail.policy}</pre></details>{/if}
          {#if detail.digests.length}<h4>Digests</h4><pre>{detail.digests.join('\n')}</pre>{/if}
        {:else}
          <p class="empty">Select a call to see its arguments, output and policy decision.</p>
        {/if}
      </aside>
    </div>
  {/if}
</section>

<style>
  .diagnostics{grid-column:2/-1;display:flex;flex-direction:column;min-width:0;min-height:0;padding:14px 18px;gap:10px;background:var(--black-raised)}
  header{display:flex;justify-content:space-between;align-items:center;gap:12px}
  h2{margin:0;font-size:16px}header p{margin:3px 0 0;font-size:11px;color:var(--muted)}
  .actions,.counts{display:flex;flex-wrap:wrap;gap:6px}
  button{border:1px solid var(--line-strong);border-radius:6px;background:var(--ink);color:var(--text-soft);padding:5px 9px;font-size:11px;cursor:pointer;text-align:left}
  button:disabled{opacity:.5;cursor:default}
  button.current{border-color:var(--neon-indigo);background:var(--ink-raised);color:var(--text)}
  .cards{display:flex;gap:8px;overflow-x:auto;flex:none}
  .card{display:grid;gap:5px;width:220px;flex:none}
  .card small{white-space:nowrap;overflow:hidden;text-overflow:ellipsis;color:var(--muted)}
  .chip{font-weight:400;color:var(--muted);margin-left:6px}
  .strip{display:flex;gap:2px;height:5px}.strip i{flex:1;max-width:14px;border-radius:2px}
  .tools span{color:var(--muted)}
  .summary{display:grid;gap:6px;border:1px solid var(--line);border-radius:8px;padding:8px 10px;font-size:12px}
  .split{display:grid;grid-template-columns:minmax(0,1fr) minmax(240px,36%);gap:12px;flex:1;min-height:0}
  .timeline,.detail{overflow:auto;border:1px solid var(--line);border-radius:8px;padding:10px;min-height:0}
  h3{display:flex;justify-content:space-between;align-items:center;gap:8px;font-size:12px;margin:8px 0}
  h3 small{font-weight:400;color:var(--muted)}
  .scope{display:flex;flex-wrap:wrap;gap:6px;align-items:center;font-size:11px;color:var(--muted)}
  select,input[type="date"],input[type="search"]{border:1px solid var(--line-strong);border-radius:6px;background:var(--ink);color:var(--text);padding:4px 7px;font-size:11px;color-scheme:dark}
  .search{flex:1;min-width:180px}
  .row{display:flex;gap:6px;align-items:flex-start}.row .lane{flex:1;min-width:0}
  .sources{list-style:none;padding:0;margin:0;font-size:11px;display:grid;gap:3px}
  .flag{color:var(--status-warning)}
  .lane{display:grid;grid-template-columns:minmax(120px,30%) minmax(0,1fr) 52px;gap:2px 8px;align-items:center;width:100%;margin-bottom:3px}
  .name{font-family:ui-monospace,monospace;overflow:hidden;text-overflow:ellipsis;white-space:nowrap;color:var(--text)}
  .track{position:relative;height:11px;background:var(--black);border-radius:3px}
  .track i{position:absolute;top:0;bottom:0;border-radius:3px}
  .took{font:10px ui-monospace,monospace;text-align:right;color:var(--muted)}
  .verdict{grid-column:1;font-size:10px;color:var(--muted)}
  .why{grid-column:2/-1;font-size:10px;overflow:hidden;text-overflow:ellipsis;white-space:nowrap;color:var(--text-soft)}
  i.accepted{background:var(--status-good)}
  i.rejected{background:var(--status-warning)}
  i.error{background:var(--status-critical)}
  i.denied{background:var(--palette-orange)}
  i.unclassified{background:var(--muted-low)}
  i.running{background:var(--neon-blue)}
  i.approximate{background-image:repeating-linear-gradient(135deg,transparent 0 3px,#0008 3px 6px)}
  button.rejected{border-color:var(--status-warning)}
  button.error{border-color:var(--status-critical)}
  button.denied{border-color:var(--palette-orange)}
  .verdict.error{color:var(--palette-coral)}.verdict.rejected{color:var(--status-warning)}
  .caveat,.empty{font-size:10px;color:var(--muted)}
  .path,.objective{font-size:11px;margin:4px 0;overflow-wrap:anywhere;color:var(--text-soft)}
  .link{border:0;background:none;padding:0;text-decoration:underline}
  dl{display:grid;grid-template-columns:auto 1fr;gap:3px 10px;font-size:11px}dt{color:var(--muted)}dd{margin:0;overflow-wrap:anywhere}
  h4{display:flex;justify-content:space-between;align-items:center;font-size:11px;margin:10px 0 4px}
  pre{white-space:pre-wrap;overflow-wrap:anywhere;font:11px/1.5 ui-monospace,monospace;background:var(--black);border-radius:6px;padding:8px;margin:0;user-select:text}
  summary{font-size:11px;cursor:pointer;margin-top:10px}
  .error{color:var(--palette-coral);font-size:11px;margin:0}.notice{font-size:11px;margin:0;color:var(--text-soft);overflow-wrap:anywhere}
  @container(max-width:1000px){.diagnostics{grid-column:1}.split{grid-template-columns:minmax(0,1fr);overflow:auto}.timeline,.detail{overflow:visible}}
</style>
