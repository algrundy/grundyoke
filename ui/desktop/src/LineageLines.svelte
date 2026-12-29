<script>
  // Lines over one run's lanes joining a returned value to the calls that used it.
  import { lineagePaths } from './diagnostics.js';

  let { rows, selected, children } = $props();
  let root = $state(null);
  let paths = $state([]);

  function measure() {
    const boxes = new Map([...root.querySelectorAll('[data-track]')].map((track) => [
      Number(track.dataset.track),
      { left: track.offsetLeft, top: track.offsetTop, width: track.offsetWidth, height: track.offsetHeight }
    ]));
    paths = lineagePaths(rows, boxes);
  }

  $effect(() => {
    if (!root) return;
    void rows;
    measure();
    const observer = new ResizeObserver(measure);
    observer.observe(root);
    return () => observer.disconnect();
  });
</script>

<div class="lineage" bind:this={root}>
  {@render children()}
  <svg aria-hidden="true">
    {#each paths as path (`${path.from}-${path.to}`)}
      <path d={path.d} class:current={path.from === selected || path.to === selected} />
    {/each}
  </svg>
</div>

<style>
  .lineage{position:relative}
  svg{position:absolute;inset:0;width:100%;height:100%;pointer-events:none;overflow:visible}
  path{fill:none;stroke:var(--neon-blue);stroke-width:1;opacity:.35}
  path.current{stroke-width:2;opacity:1}
</style>
