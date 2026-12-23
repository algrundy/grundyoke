<script>
  let { report, busy, addNote } = $props();
  let text = $state('');
  let correction = $state(null);
  let error = $state('');
  let history = $state(false);
  const page = $derived(history ? report.note_history : report.notepad);
  async function submit(event) {
    event.preventDefault();
    if (!text.trim() || busy) return;
    error = '';
    try {
      await addNote(text.trim(), correction);
      text = '';
      correction = null;
    } catch (cause) { error = cause.message; }
  }
</script>

<details open>
  <summary>Thread notepad</summary>
  <p>Working notes are assertions. Check the cited runs for evidence.</p>
  <label><input type="checkbox" bind:checked={history} /> Show history</label>
  <div>
    {#each page.notes as note (note.note_id)}
      <article>
        <strong>#{note.note_id} · {note.author}</strong>
        {#if note.written_in} · run {note.written_in}{/if}
        {#if note.rerun_of} · rerun of {note.rerun_of}{/if}
        {#if note.run} · cites #{note.run}{/if}
        {#if note.supersedes} · corrects note {note.supersedes}{/if}
        <p>{note.text}</p>
        {#if note.replaced_by}Replaced by #{note.replaced_by}
        {:else}<button disabled={busy} onclick={() => { correction = note.note_id; text = note.text; }}>Correct</button>{/if}
      </article>
    {/each}
    {#if page.next_before}<p>Showing the newest {page.notes.length} notes.</p>{/if}
  </div>
  <form onsubmit={submit}>
    <textarea aria-label="Human note" bind:value={text} rows="2" maxlength="1000" placeholder="Add a human note"></textarea>
    <button disabled={busy || !text.trim()}>{correction ? 'Correct #' + correction : 'Add note'}</button>
    {#if correction}<button type="button" onclick={() => { correction = null; text = ''; }}>Cancel</button>{/if}
    {#if error}<p role="alert">{error}</p>{/if}
  </form>
</details>
<style>
  details{margin:14px 0;font-size:11px;color:var(--text-soft)}
  summary{font-size:13px;color:var(--text);cursor:pointer}
  div{max-height:210px;overflow:auto}
  article{padding:10px 0;border-bottom:1px solid var(--line)}
  p{white-space:pre-wrap;overflow-wrap:anywhere;line-height:1.5}
  button,textarea{padding:6px;border:1px solid var(--line-strong);border-radius:5px;background:var(--ink-raised);color:var(--text)}
  textarea{width:100%;margin:8px 0;resize:vertical}
  button{cursor:pointer}
  [role=alert]{color:#e8b4a5}
</style>
