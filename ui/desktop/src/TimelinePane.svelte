<script>
  import RunAnalytics from './RunAnalytics.svelte';
  import { elapsed } from './format.js';
  let { report, busy, onReceipt, onView, save } = $props();
  let filter = $state(null);
  let editing = $state(false);
  let chart = $state('status');
  const titles = { status: 'runs by status', model: 'runs by model', tool: 'attempts by tool' };
  let title = $derived('Thread ' + report.thread_id + ' — ' + titles[chart]);
  const runs = $derived(report.runs.filter(run => {
    if (!filter) return true;
    if (filter.kind === 'tool') return run.tools.includes(filter.name);
    return (run[filter.kind] ?? 'unrecorded') === filter.name;
  }).reverse());

  function toggle(kind, name) {
    filter = filter?.kind === kind && filter.name === name ? null : { kind, name };
  }
</script>

<h2>Thread {report.thread_id} · {report.analytics.runs} {report.analytics.runs === 1 ? 'run' : 'runs'}</h2>
<RunAnalytics analytics={report.analytics} {filter} {toggle} />
<p>{report.analytics.recorded_tool_seconds}s recorded tool time</p>
{#if editing}
  <form onsubmit={async event => { event.preventDefault(); if (await save(chart, title)) editing = false; }}>
    <select aria-label="Summary chart" bind:value={chart}>
      {#each Object.entries(titles) as [key, name]}<option value={key}>{name}</option>{/each}
    </select>
    <input aria-label="View title" bind:value={title} maxlength="89" required />
    <small>“as of” and the UTC save time will be appended.</small>
    <button disabled={busy || !title.trim()}>Confirm save</button>
    <button type="button" onclick={() => editing = false}>Cancel</button>
  </form>
{:else}
  <button disabled={busy} onclick={() => editing = true}>Save as view</button>
{/if}
<h2>Runs {#if filter}<button onclick={() => filter = null}>{filter.name} ×</button>{/if}</h2>
{#each runs as run (run.run_id)}
  <article>
    <button class="run" onclick={() => onReceipt(run.run_id)}>
      <strong>#{run.run_id} · {run.status} {run.elapsed_seconds == null ? '' : '· ' + elapsed(run.elapsed_seconds * 1000)}</strong>
      <small>{run.model || run.actor}</small>
      <span>{run.actor === 'human' && run.outcome?.answer || run.prompt}</span>
    </button>
    {#each run.views as view}<button onclick={() => onView(view.view_id)}>View {view.view_id} ↗</button>{/each}
  </article>
{/each}
<style>
  h2{font-size:13px;margin:18px 0 8px}
  p,small{font-size:10px;color:var(--text-soft)}
  small{display:block;margin:5px 0}
  button,input,select{border:1px solid var(--line-strong);background:var(--ink-raised);font-size:11px;padding:7px;border-radius:5px;cursor:pointer;overflow-wrap:anywhere}
  input,select,.run{width:100%;text-align:left;margin:3px 0}
  button:disabled{opacity:.45}
  button:hover{border-color:#ac90d2}
  article{margin:6px 0}
  span{display:-webkit-box;-webkit-box-orient:vertical;-webkit-line-clamp:2;overflow:hidden;line-height:1.5}
</style>
