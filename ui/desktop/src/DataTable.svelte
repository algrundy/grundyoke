<script>
  import ConnectionGraph from './ConnectionGraph.svelte';
  import { edges, filterRows, sortRows } from './table.js';

  // `columns` are names; each row holds values in the same order.
  let { columns, rows } = $props();
  const GRAPH_LIMIT = 200;

  let search = $state('');
  let filters = $state([]);
  let sortColumn = $state(null);
  let descending = $state(false);
  let source = $state('');
  let target = $state('');
  let detail = $state('');

  const shown = $derived(sortRows(filterRows(rows, search, filters), sortColumn, descending));
  const graph = $derived(source !== '' && target !== '' && source !== target
    ? edges(shown, Number(source), Number(target), detail === '' ? null : Number(detail))
    : null);

  function sort(column) {
    descending = sortColumn === column ? !descending : false;
    sortColumn = column;
  }
</script>

<div class="controls">
  <input type="search" placeholder="Search all columns" bind:value={search} aria-label="Search all columns">
  <span role="status">{shown.length} of {rows.length} rows</span>
</div>

<div class="scroll">
  <table>
    <thead>
      <tr>
        {#each columns as name, column}
          <th scope="col" aria-sort={sortColumn === column ? (descending ? 'descending' : 'ascending') : 'none'}>
            <button onclick={() => sort(column)}>{name}{sortColumn === column ? (descending ? ' ↓' : ' ↑') : ''}</button>
          </th>
        {/each}
      </tr>
      <tr>
        {#each columns as name, column}
          <th><input aria-label={`Filter ${name}`} placeholder="filter" title="Text, or a comparison such as > 100" bind:value={filters[column]}></th>
        {/each}
      </tr>
    </thead>
    <tbody>
      {#each shown as row}
        <tr>{#each row as value}<td>{value ?? '—'}</td>{/each}</tr>
      {/each}
    </tbody>
  </table>
</div>

<div class="controls connect">
  <strong>Connections from these rows</strong>
  <label>Source <select bind:value={source}><option value="">—</option>{#each columns as name, i}<option value={String(i)}>{name}</option>{/each}</select></label>
  <label>Target <select bind:value={target}><option value="">—</option>{#each columns as name, i}<option value={String(i)}>{name}</option>{/each}</select></label>
  <label>Detail <select bind:value={detail}><option value="">—</option>{#each columns as name, i}<option value={String(i)}>{name}</option>{/each}</select></label>
</div>
{#if graph}
  {#if graph.length > GRAPH_LIMIT}
    <p>{graph.length} connections is too many to draw. Filter to {GRAPH_LIMIT} or fewer.</p>
  {:else if graph.length}
    {#key JSON.stringify([source, target, detail, search, filters])}
      <ConnectionGraph rows={graph} source={columns[source]} target={columns[target]} detail={detail === '' ? null : columns[detail]} />
    {/key}
  {:else}
    <p>No filtered row has both ends.</p>
  {/if}
{/if}

<style>
  .controls{display:flex;flex-wrap:wrap;align-items:center;gap:12px;font-size:12px;color:#adbed1;margin:0 0 10px}
  .connect{margin:22px 0 14px}
  input,select{font:inherit;font-size:12px;background:#111a29;border:1px solid #36465c;border-radius:4px;padding:5px 7px;color:#d9e4f3}
  .scroll{overflow:auto;max-height:55vh;border:1px solid #263244;border-radius:5px}
  table{border-collapse:collapse;width:100%;text-align:left;font-size:12px}
  thead{position:sticky;top:0;background:#101723}
  td,th{border-bottom:1px solid #263244;padding:6px 8px;vertical-align:top}
  th button{font:inherit;background:none;border:0;padding:0;color:#adbed1;cursor:pointer;font-weight:600}
  th input{width:100%;min-width:70px;box-sizing:border-box}
  p{color:#adbed1;font-size:13px}
</style>
