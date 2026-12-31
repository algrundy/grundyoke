<script>
  // Whole-dataset publications waiting for the operator (decision 0034, D1b).
  // `stamp` changes when a run ends, which is when a new request can appear.
  let { bridge, stamp, busy } = $props();
  let imports = $state([]);
  let error = $state('');
  let deciding = $state(null);

  $effect(() => {
    stamp;
    void busy;
    void load();
  });

  async function load() {
    if (!bridge?.listImports) return;
    try {
      imports = (await bridge.listImports()).imports ?? [];
    } catch {
      // An older server has no import requests to show.
      imports = [];
    }
  }

  async function decide(request, approve) {
    deciding = request;
    error = '';
    try {
      await bridge.decideImport(request, approve);
      await load();
    } catch (cause) {
      error = cause.message;
    } finally {
      deciding = null;
    }
  }

  function size(bytes) {
    if (bytes >= 1024 ** 3) return `${(bytes / 1024 ** 3).toFixed(1)} GiB`;
    if (bytes >= 1024 ** 2) return `${(bytes / 1024 ** 2).toFixed(1)} MiB`;
    return `${Math.ceil(bytes / 1024)} KiB`;
  }

  const open = $derived(imports.filter((item) => item.state === 'pending' || item.state === 'approved'));
</script>

{#each open as item (item.request_id)}
  <div class="import" role="group" aria-label={`Import request ${item.request_id}`}>
    <span>
      <strong>Whole import: {item.dataset} {item.scope}</strong>
      {size(item.archive_bytes)} archive, {size(item.member_bytes)} of rows · asked in run {item.run_id}
    </span>
    {#if item.state === 'approved'}
      <em>Approved. Ask Wallace to publish it again.</em>
      <button disabled={busy || deciding != null} onclick={() => decide(item.request_id, false)}>Withdraw</button>
    {:else}
      <button disabled={busy || deciding != null} onclick={() => decide(item.request_id, true)}>Approve</button>
      <button disabled={busy || deciding != null} onclick={() => decide(item.request_id, false)}>Refuse</button>
    {/if}
  </div>
{/each}
{#if error}<div class="import" role="alert">{error}</div>{/if}

<style>
  .import{display:flex;flex-wrap:wrap;align-items:center;gap:10px;margin:0 0 8px;padding:9px 12px;border:1px solid #7a6330;border-radius:7px;background:#241f14;font-size:12px;color:#e6d3a3}
  .import span{flex:1;display:grid;gap:2px;min-width:180px}
  button{font:inherit;font-size:12px;border:1px solid #7a6330;border-radius:5px;padding:5px 11px;background:#152032;color:inherit;cursor:pointer}
  button:disabled{opacity:.5;cursor:default}
</style>
