<script>
  import { threadChanges } from './threads.js';
  let { report, busy, update } = $props();
  let editing = $state(false);
  let title = $state('');
  let model = $state('');
  let labels = $state('');
  let error = $state('');
  let budgets = $state({});
  let temperament = $state('');
  const changes = $derived.by(() => {
    const patch = threadChanges(report, title, model, labels);
    if (report.effective_budgets && Object.keys(budgets).some(k => budgets[k] !== report.effective_budgets[k])) {
      patch.budgets = { ...budgets };
    }
    if (report.effective_temperament && temperament !== report.effective_temperament) patch.temperament = temperament;
    return patch;
  });

  function edit() {
    budgets = { ...report.effective_budgets };
    temperament = report.effective_temperament ?? '';
    title = report.title ?? '';
    model = report.profile.document.model;
    labels = report.labels.join('\n');
    error = '';
    editing = true;
  }

  async function submit(event) {
    event.preventDefault();
    if (busy || !Object.keys(changes).length) return;
    error = '';
    try {
      await update(changes);
      editing = false;
    } catch (cause) {
      error = cause.message;
    }
  }
</script>

{#if editing}
  <form onsubmit={submit}>
    <label>Thread name
      <input bind:value={title} required={Boolean(report.title)} placeholder="Use first prompt" maxlength="200" />
    </label>
    <label>Profile model
      <input bind:value={model} required maxlength="256" spellcheck="false" />
    </label>
    <small>Use an installed model tag. This changes future runs in this thread only.</small>
    <label>Labels · one per line
      <textarea bind:value={labels} rows="3"></textarea>
    </label>
    {#if report.effective_budgets}
      <details>
        <summary>Memory &amp; temperament</summary>
        {#each ['full', 'reduced', 'notes'] as tier}
          <label>{tier} · characters<input type="number" min="0" max="65536" required bind:value={budgets[tier]} /></label>
        {/each}
        <label>Temperament · TOML<textarea rows="8" spellcheck="false" required bind:value={temperament}></textarea></label>
        <small>Deference above zero requires traces on the runtime host. Changes apply on the next run.</small>
      </details>
    {/if}
    {#if error}<p role="alert">{error}</p>{/if}
    <button disabled={busy || !Object.keys(changes).length}>Save changes</button>
    <button type="button" disabled={busy} onclick={() => editing = false}>Cancel</button>
  </form>
{:else}
  <button disabled={busy} onclick={edit}>Edit thread &amp; model</button>
{/if}

<style>
  summary{font-size:12px;cursor:pointer;margin:8px 0}
  form{display:grid;gap:8px;padding:12px 0;border-bottom:1px solid var(--line)}
  label{font-size:12px;display:grid;gap:5px;color:var(--text-soft)}
  input,textarea,button{font:12px system-ui;color:var(--text);background:var(--ink);border:1px solid var(--line-strong);border-radius:6px;padding:8px;min-width:0;width:100%}
  textarea{resize:vertical}
  button{background:var(--ink-raised);cursor:pointer}
  button:hover{border-color:#ac90d2}
  button:disabled{opacity:.5}
  small{color:var(--text-soft);font-size:11px;line-height:1.5}
  p{color:#e8b4a5;overflow-wrap:anywhere;font-size:12px}
</style>
