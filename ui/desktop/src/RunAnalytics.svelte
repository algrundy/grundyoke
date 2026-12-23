<script>
  let { analytics, filter, toggle } = $props();
  const sections = $derived([
    ['status', 'Runs by status', analytics.runs_by_status],
    ['model', 'Runs by model', analytics.runs_by_model],
    ['tool', 'Attempts by tool', analytics.attempts_by_tool]
  ]);
</script>

{#each sections as [kind, title, counts]}
  {@const total = kind === 'tool' ? analytics.attempts : analytics.runs}
  <h3>{title}</h3>
  {#each Object.entries(counts) as [name, detail]}
    {@const n = detail.total ?? detail}
    <button aria-pressed={filter?.kind === kind && filter.name === name}
      onclick={() => toggle(kind, name)}>
      <span>{name}</span><b>{n}</b>
      <i style:width={100 * n / total + '%'}></i>
      {#if detail.by_status}<small>{Object.entries(detail.by_status).map(([s,v]) => v + ' ' + s).join(' · ')}</small>{/if}
    </button>
  {:else}<small>None recorded</small>{/each}
{/each}
<style>
  h3{font-size:11px;margin:15px 0 5px;color:var(--text-soft)}
  button{display:grid;grid-template-columns:1fr auto;gap:4px;width:100%;background:transparent;border:0;border-radius:5px;text-align:left;padding:6px;cursor:pointer;font-size:11px;overflow-wrap:anywhere}
  button:hover,button[aria-pressed=true]{background:#30233e}
  i,small{grid-column:1/-1}
  i{height:3px;background:#ac90d2;border-radius:2px}
  small{font-size:10px;color:var(--muted)}
</style>
