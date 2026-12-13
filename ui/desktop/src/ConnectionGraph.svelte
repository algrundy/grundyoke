<script>
  let { rows, source, target, detail } = $props();
  let canvas = $state();
  let selected = $state(null);
  const step = 44;
  const sources = $derived([...new Set(rows.map((row) => row[0]))]);
  const targets = $derived([...new Set(rows.map((row) => row[1]))]);
  const height = $derived(Math.max(sources.length, targets.length, 1) * step);
  const connected = (row) => !selected || row[selected.side] === selected.label;
  const visible = $derived(rows.filter(connected));

  $effect(() => {
    const context = canvas?.getContext('2d');
    if (!context) return;
    context.clearRect(0, 0, 1000, height);
    for (const row of rows) {
      const from = (sources.indexOf(row[0]) + 0.5) * step;
      const to = (targets.indexOf(row[1]) + 0.5) * step;
      context.strokeStyle = connected(row) ? '#a38bdb' : '#344357';
      context.lineWidth = connected(row) ? 1.5 : 0.75;
      context.beginPath();
      context.moveTo(280, from);
      context.bezierCurveTo(455, from, 545, to, 720, to);
      context.stroke();
    }
  });

  function select(side, label) {
    selected = selected?.side === side && selected.label === label ? null : { side, label };
  }
</script>

<div class="head"><strong>{source}</strong><strong>{target}</strong></div>
<div class="network" style:height={`${height}px`}>
  <canvas bind:this={canvas} width="1000" {height} aria-hidden="true"></canvas>
  {#each sources as label, index (label)}
    <button class="node source" class:active={selected?.side === 0 && selected.label === label}
      title={label} style:top={`${index * step + 5}px`}
      aria-pressed={selected?.side === 0 && selected.label === label}
      onclick={() => select(0, label)}>{label}</button>
  {/each}
  {#each targets as label, index (label)}
    <button class="node target" class:active={selected?.side === 1 && selected.label === label}
      title={label} style:top={`${index * step + 5}px`}
      aria-pressed={selected?.side === 1 && selected.label === label}
      onclick={() => select(1, label)}>{label}</button>
  {/each}
</div>
<p class="summary">{visible.length} connection{visible.length === 1 ? '' : 's'}{#if selected} involving {selected.label}{/if}</p>
<table>
  <thead><tr><th scope="col">{source}</th><th scope="col">{target}</th>{#if detail}<th scope="col">{detail}</th>{/if}</tr></thead>
  <tbody>
    {#each visible as row}
      <tr><td>{row[0]}</td><td>{row[1]}</td>{#if detail}<td>{row[2] ?? '—'}</td>{/if}</tr>
    {/each}
  </tbody>
</table>

<style>
  .network{position:relative}
  .head{display:flex;justify-content:space-between;gap:20px;color:#adbed1;font-size:12px;padding:0 8px}
  canvas{position:absolute;width:100%;height:100%;pointer-events:none}
  .node{position:absolute;width:28%;height:34px;overflow:hidden;white-space:nowrap;text-overflow:ellipsis;
    text-align:left;border:1px solid #43506b;border-radius:5px;padding:0 9px;background:#182435;color:#d9e4f3;cursor:pointer}
  .source{left:0}
  .target{right:0;border-color:#535175;background:#25243c}
  .node:hover,.node.active{border-color:#b99aea;background:#342a4b}
  .node:focus-visible{outline:2px solid #c2a8e8;outline-offset:2px}
  .summary{font-size:12px;color:#acbdd1;margin:22px 0 9px}
  table{border-collapse:collapse;width:100%;text-align:left;table-layout:fixed;font-size:12px}
  td,th{border-bottom:1px solid #263244;padding:7px 8px;overflow-wrap:anywhere}
  th{color:#adbed1}
</style>
