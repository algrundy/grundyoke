<script>
  let { input } = $props();
  const context = $derived(input.context);
</script>

<details class="context">
  <summary>What Wallace received</summary>
  {#if input.rerun_of}<p>Reused the context recorded for run #{input.rerun_of}.</p>{/if}
  {#if context}
    {#if context.notes.length}
      <h4>Thread notes at the start of this run</h4>
      {#each context.notes as note}
        <p><strong>Note #{note.note_id} · {note.author}</strong>{#if note.run} · cites run #{note.run}{/if}<br />{note.text}</p>
      {/each}
    {/if}
    {#if !context.full.length && !context.reduced.length && !context.notes.length}
      <p>This prompt included no earlier exchanges or thread notes.</p>
    {/if}
    {#each [context.full, context.reduced] as tier, i}
      {#if tier.length}
        <h4>{i === 0 ? 'Earlier prompts with replies or failures' : 'Earlier prompts carried without replies'}</h4>
        {#each tier as entry}
          <details>
            <summary>Run #{entry.run_id} · {entry.prompt}</summary>
            <p>{entry.status}{entry.model ? ' · ' + entry.model : ''}</p>
            {#if entry.answer}<p>{entry.answer}</p>{/if}
            {#if entry.failure}<p>{entry.failure}</p>{/if}
            {#each entry.references as ref}
              <span>{ref.kind} #{ref.value} </span>
            {/each}
          </details>
        {/each}
      {/if}
    {/each}
    {#if context.older_before}<p>Earlier runs below #{context.older_before} are available in the timeline.</p>{/if}
    {#if context.older_notes_through}<p>Notes through #{context.older_notes_through} fell outside the note budget.</p>{/if}
    {#if input.leaving.length}
      <h4>Handoff</h4>
      {#if input.notes_written.length}
        <p>Wallace wrote {input.notes_written.map(id => '#' + id).join(', ')} for this thread.</p>
      {:else}<p>The receipt has a leaving notice and no note written in this run.</p>{/if}
    {/if}
  {/if}
  <details><summary>Recorded input and temperament</summary><pre>{JSON.stringify(input, null, 2)}</pre></details>
</details>

<style>
  .context { margin: 10px 0; color: var(--text-soft); font-size: 12px; }
  summary { cursor: pointer; overflow-wrap: anywhere; }
  details details, h4, p { margin: 8px 0 8px 8px; }
  p, pre { white-space: pre-wrap; overflow-wrap: anywhere; }
</style>
