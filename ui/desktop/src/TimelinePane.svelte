<script>
  import RunAnalytics from './RunAnalytics.svelte';
  import { elapsed, OUTCOME_LABELS, recordedDuration, recordedTime } from './format.js';

  let { bridge, working, runs, model, onReceipt, onView, onCancel } = $props();
  let liveReceipt = $state(null);
  let readError = $state('');
  let filter = $state(null);

  // Observe the committed run through the same read-only call as Activity.
  // Wait for each read before polling again, and discard reads on detach.
  $effect(() => {
    const id = working?.runId;
    liveReceipt = null;
    readError = '';
    if (!id || !bridge?.openRun) return;
    let stopped = false;
    let timer;

    async function refresh() {
      try {
        const receipt = await bridge.openRun(id);
        if (stopped) return;
        liveReceipt = receipt;
        readError = '';
      } catch (error) {
        if (stopped) return;
        readError = String(error?.message ?? error);
      }
      if (!stopped) timer = setTimeout(refresh, 3000);
    }

    void refresh();
    return () => {
      stopped = true;
      clearTimeout(timer);
    };
  });

  function orderedReceipts(entries, active) {
    const byId = new Map();
    for (const item of entries) {
      if (item.receipt) byId.set(item.runId, item.receipt);
    }
    if (active) byId.set(active.runId, active);
    return [...byId.values()].sort((left, right) =>
      String(left.startedAt ?? '').localeCompare(String(right.startedAt ?? '')) || left.runId - right.runId);
  }

  const activeReceipt = $derived(liveReceipt?.runId === working?.runId ? liveReceipt : null);
  const receipts = $derived(orderedReceipts(runs, activeReceipt));
  const attemptCount = $derived(receipts.reduce((total, run) => total + run.attempts.length, 0));
  const visibleRuns = $derived(receipts.filter((run) => {
    if (filter?.kind === 'status') return run.status === filter.value;
    if (filter?.kind === 'tool') return run.attempts.some((attempt) => attempt.capability === filter.value);
    return true;
  }));

  function selectFilter(kind, value) {
    filter = filter?.kind === kind && filter.value === value ? null : { kind, value };
  }
</script>

<section class="timeline" aria-label="Run analytics">
  <header>
    <h2>Run analytics</h2>
    <p>Runs started or opened in this window.</p>
  </header>

  <dl class="summary">
    <div><dt>Recorded runs</dt><dd>{receipts.length}</dd></div>
    <div><dt>Tool attempts</dt><dd>{attemptCount}</dd></div>
    <div><dt>Model for new runs</dt><dd>{model || 'Unavailable'}</dd></div>
  </dl>

  {#if working}
    <div class="live">
      <span role="status">
        {#if working.runId}Following run {working.runId}{:else}Waiting for Grundyoke to record the run{/if}
        {#if working.activity} · <code>{working.activity.capability}</code> · {working.activity.status}{/if}
      </span>
      <button disabled={working.cancelling} onclick={onCancel}>{working.cancelling ? 'Cancelling…' : 'Cancel run'}</button>
    </div>
  {/if}
  {#if readError}<p class="read-error" role="status">Live receipt unavailable. Showing the last recorded results. {readError}</p>{/if}

  {#if receipts.length}
    <RunAnalytics {receipts} {filter} onFilter={selectFilter} />
    <div class="timeline-heading">
      <div><h3>Timeline</h3><p>Showing {visibleRuns.length} of {receipts.length} runs, oldest first.</p></div>
      {#if filter}
        <button onclick={() => { filter = null; }}>Clear {filter.kind === 'tool' ? filter.value : (OUTCOME_LABELS[filter.value] ?? filter.value)} filter</button>
      {/if}
    </div>
    {#if visibleRuns.length}
      <ol class="runs">
      {#each visibleRuns as run (run.runId)}
        {@const duration = recordedDuration(run.startedAt, run.finishedAt)}
        <li>
          <article>
            <div class="run-heading">
              <div><strong>Run {run.runId}</strong> <span class:good={run.status === 'completed'} class:problem={['failed', 'interrupted', 'cancelled'].includes(run.status)}>{OUTCOME_LABELS[run.status] ?? run.status}</span></div>
              <time>{recordedTime(run.startedAt)}{#if duration !== null} · {elapsed(duration)} elapsed{/if}</time>
            </div>
            <h3>{run.objective}</h3>
            {#if run.attempts.length}
              <ol class="tools" aria-label="Tool attempts">
                {#each run.attempts as attempt (attempt.id)}
                  <li>
                    <code>{attempt.capability}</code>
                    <span>{attempt.status}</span>
                    <time>{recordedTime(attempt.startedAt)}</time>
                  </li>
                {/each}
              </ol>
            {:else}
              <p>No tool attempts recorded.</p>
            {/if}
            {#if run.error}<pre>{run.error}</pre>{/if}
            <div class="actions">
              <button onclick={() => onReceipt(run.runId)}>Open receipt</button>
              {#each run.views as view (view.view_id)}
                <button onclick={() => onView(view.view_id)}>Open {view.title}</button>
              {/each}
            </div>
          </article>
        </li>
      {/each}
      </ol>
    {/if}
  {:else if !working}
    <p>Open a recorded run from the sidebar or ask Wallace a question in Conversation.</p>
  {/if}
</section>

<style>
  .timeline{min-width:0;min-height:0;overflow:auto;padding:24px clamp(16px,4vw,48px);scrollbar-gutter:stable}
  h2{font:normal 30px Georgia,serif;margin:0 0 7px;color:#e4eaf4}
  p,time{color:#a1b1c9;font-size:12px;line-height:1.6}
  p{margin:0 0 12px}
  .summary{display:grid;grid-template-columns:repeat(3,minmax(0,1fr));gap:1px;background:#28354a;border:1px solid #28354a;border-radius:8px;overflow:hidden;margin:20px 0}
  .summary div{min-width:0;background:#131d2b;padding:11px 12px}
  dt{color:#a1b1c9;font-size:11px}
  dd{margin:5px 0 0;font-size:15px;font-weight:600;overflow-wrap:anywhere;color:#ddc8f5}
  .live,.run-heading,.actions{display:flex;align-items:center;flex-wrap:wrap;gap:8px 14px}
  .live,.run-heading{justify-content:space-between}
  .timeline-heading{display:flex;align-items:center;justify-content:space-between;flex-wrap:wrap;gap:8px;margin:22px 0 9px}
  .timeline-heading h3{margin:0}
  .timeline-heading p{margin:4px 0 0}
  .timeline-heading button{max-width:100%;font-size:12px;overflow-wrap:anywhere}
  .live{color:#d5c2ec;font-size:12px;padding:10px 12px;background:#211c30;border:1px solid #4b3b65;border-radius:7px;margin-bottom:12px}
  .runs,.tools{list-style:none;margin:0;padding:0}
  .runs{display:grid;gap:12px;border-left:1px solid #4a3b62;margin-left:5px;padding-left:14px}
  article{position:relative;background:#111925;border:1px solid #28354a;border-radius:8px;padding:12px 14px;font-size:12px}
  article::before{content:'';position:absolute;left:-20px;top:17px;width:8px;height:8px;background:#b392d9;border:1px solid #30233e;border-radius:50%}
  .run-heading span{margin-left:5px;color:#bca9d1}
  .run-heading .good{color:#a9cdbb}
  .run-heading .problem,.read-error,pre{color:#e8b4a5}
  h3{font-size:14px;font-weight:550;line-height:1.5;margin:9px 0;overflow-wrap:anywhere;white-space:pre-wrap}
  .tools{display:grid;gap:5px;margin-bottom:12px}
  .tools li{display:flex;align-items:baseline;flex-wrap:wrap;gap:3px 10px;padding:5px 7px;background:#172233;border-radius:4px;color:#b4c3d7}
  .tools code,pre{overflow-wrap:anywhere}
  .tools time{margin-left:auto;font-size:10px}
  pre{font-size:11px;line-height:1.55;white-space:pre-wrap;margin:8px 0 12px}
  button{border:1px solid #45506c;border-radius:5px;padding:5px 8px;background:#192439;color:#d6def0;cursor:pointer;font:inherit}
  button:disabled{opacity:.55;cursor:default}
  button:focus-visible{outline:2px solid #cbb2ed;outline-offset:2px}
</style>
