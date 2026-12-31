<script>
  import { onMount } from 'svelte';
  import ConnectionGraph from './ConnectionGraph.svelte';
  import DataTable from './DataTable.svelte';

  import { groupedViews } from './threads.js';
  let { current, bridge, initialView, onReceipt } = $props();
  const KINDS = { bar: 'Bar chart', connections: 'Connections', table: 'Table' };
  let views = $state([]);

  let selected = $state(null);
  let listing = $state(false);
  let opening = $state(false);
  let listError = $state('');
  let error = $state('');
  let openRequest = 0;

  onMount(() => {
    void list();
    if (initialView) void open(initialView);
  });

  async function list() {
    listing = true;
    listError = '';
    try {
      const all = [];
      let page;
      do {
        page = await bridge.listViews(page?.next_before);
        all.push(...page.views);
      } while (page.next_before);
      views = all;
    } catch (cause) {
      listError = cause.message;
    } finally {
      listing = false;
    }
  }

  async function open(id) {
    const request = ++openRequest;
    opening = true;
    error = '';
    selected = null;
    try {
      const reply = await bridge.openView(id);
      if (request === openRequest) selected = reply;
    } catch (cause) {
      if (request === openRequest) error = cause.message;
    } finally {
      if (request === openRequest) opening = false;
    }
  }

  function chartRows(selection) {
    if (!selection) return [];
    const { view, page } = selection;
    const spec = view.spec;
    if (spec.kind === 'table') {
      const at = spec.columns.map((field) => page.columns.findIndex((column) => column.name === field));
      return page.rows.map((row) => at.map((position) => row[position]));
    }
    const bar = spec.kind === 'bar';
    const fields = bar ? [spec.label, spec.value] : [spec.source, spec.target, spec.detail];
    const positions = fields.map((field) => page.columns.findIndex((column) => column.name === field));
    return page.rows
      .map((row) => positions.map((position) => row[position]))
      .filter(([first, second]) => first != null && second != null && (!bar || Number.isFinite(Number(second))));
  }

  const rows = $derived(chartRows(selected));
  const numeric = $derived(selected?.view.spec.kind === 'bar' ? rows.map((row) => Number(row[1])) : []);
  const min = $derived(Math.min(0, ...numeric));
  const span = $derived(Math.max(0, ...numeric) - min || 1);
  const zero = $derived((-min / span) * 100);
</script>

<section class="views" aria-label="Saved views">
  <aside class="rail">
    <header><h2>Views</h2><button disabled={listing} onclick={() => list()}>Refresh</button></header>
    {#if listError}<p role="alert">{listError}</p>{/if}
    {#if !views.length && !listing && !listError}
      <p>Ask Wallace to create a chart or a connection graph.</p>
    {/if}
    {#each groupedViews(views, current) as [id, items] (id)}
      <details open={id === current}>
        <summary>{id ? 'Thread ' + id : 'Unthreaded'} ({items.length})</summary>
    {#each items as view (view.view_id)}
      <button class="entry" class:active={view.view_id === selected?.view.view_id} onclick={() => open(view.view_id)}>
        <strong>{view.title}</strong>
        <span>{KINDS[view.spec.kind] ?? view.spec.kind} · View {view.view_id}</span>
      </button>
    {/each}
    </details>{/each}
    {#if listing}<p role="status">Loading views…</p>{/if}
  </aside>

  <section class="content" aria-label="View detail">
    {#if opening}
      <p role="status">Opening view…</p>
    {:else if error}
      <p role="alert">{error}</p>
    {:else if selected}
      {@const { view, page } = selected}
      <header class="view-title">
        <div>
          <h2>{view.title}</h2>
          <p>View {view.view_id} · Result {view.result_id}</p>
        </div>
        <button onclick={() => onReceipt(view.run_id)}>Open run {view.run_id}</button>
      </header>
      <p class="coverage">{view.coverage_note}</p>
      {#if rows.length !== page.rows_total}
        <p class="coverage" role="status">Displaying {rows.length} of {page.rows_total} saved rows with usable values.</p>
      {/if}
      {#if !rows.length}
        <p>This result has no rows with values for the selected columns.</p>
      {:else if view.spec.kind === 'table'}
        {#key view.view_id}
          <DataTable columns={view.spec.columns} {rows} />
        {/key}
      {:else if view.spec.kind === 'connections'}
        {#key view.view_id}
          <ConnectionGraph {rows} source={view.spec.source} target={view.spec.target} detail={view.spec.detail} />
        {/key}
      {:else}
        <h3>{view.spec.value} by {view.spec.label}</h3>
        <ol class="bars" aria-label={`${view.spec.value} by ${view.spec.label}`}>
          {#each rows as [label, value]}
            {@const number = Number(value)}
            <li>
              <span>{label}</span>
              <div class="scale" aria-hidden="true">
                <i class="zero" style:left={`${zero}%`}></i>
                <i class="bar" class:negative={number < 0} style:left={`${(Math.min(0, number) - min) / span * 100}%`}
                  style:width={`${Math.abs(number) / span * 100}%`}></i>
              </div>
              <strong>{value}</strong>
            </li>
          {/each}
        </ol>
      {/if}
    {:else if views.length}
      <p>Select a saved view.</p>
    {/if}
  </section>
</section>

<style>
  summary{font-size:12px;cursor:pointer;padding:12px 0;color:#d0b9ed}
  .views{min-width:0;display:grid;grid-template-columns:minmax(175px,23%) minmax(0,1fr);flex:1;min-height:0}
  .rail{padding:18px 14px;border-right:1px solid #263244;background:#101723;overflow:auto}
  header{display:flex;align-items:center;justify-content:space-between;gap:12px;margin-bottom:14px}
  h2{margin:0;color:#eef1f7;font:normal 23px Georgia,serif;overflow-wrap:anywhere}
  h3{color:#adbed1;font-size:13px;margin:22px 0 14px}
  p{color:#adbed1;font-size:13px;line-height:1.55;overflow-wrap:anywhere}
  header p{margin:5px 0 0}
  button{font:inherit;font-size:12px;border:1px solid #36465c;border-radius:5px;padding:7px 10px;background:#152032;cursor:pointer}
  button:disabled{opacity:.5;cursor:default}
  button:hover{border-color:#9079ba}
  button:focus-visible{outline:2px solid #b397db;outline-offset:2px}
  .entry{display:grid;gap:5px;width:100%;margin-bottom:6px;text-align:left;overflow-wrap:anywhere}
  .entry.active{border-color:#9079ba;background:#2a2340}
  .entry span{color:#adbed1;font-size:11px}
  .content{padding:23px clamp(16px,4vw,48px);overflow:auto;min-width:0}
  .coverage{border-bottom:1px solid #263244;padding-bottom:12px;margin:0 0 18px}
  .view-title button{white-space:nowrap}
  .bars{display:grid;gap:10px;margin:0;padding:0;list-style:none}
  .bars li{display:grid;grid-template-columns:minmax(80px,24%) minmax(25px,1fr) minmax(50px,16%);align-items:center;gap:10px;font-size:12px;overflow-wrap:anywhere}
  .bars strong{text-align:right;font-variant-numeric:tabular-nums}
  .scale{height:14px;position:relative;background:#162031;border-radius:3px}
  .scale i{position:absolute;height:100%}
  .zero{width:1px;background:#72819a}
  .bar{background:#9b86d9;border-radius:2px}
  .bar.negative{background:#df8495}
  @container(max-width:820px){.views{grid-template-columns:minmax(135px,25%) minmax(0,1fr)}.rail{padding:14px 9px}.content{padding:17px 14px}}
</style>
