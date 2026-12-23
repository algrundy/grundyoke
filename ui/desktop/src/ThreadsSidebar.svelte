<script>
  import { recordedTime } from './format.js';
  let { threads, current, unthreaded, count, busy, choose } = $props();
</script>

<nav aria-label="Threads">
  <button class="new" disabled={busy} onclick={() => choose(null)}>＋ New thread</button>
  <h2>Threads</h2>
  {#each threads as thread (thread.thread_id)}
    <button disabled={busy} aria-current={thread.thread_id === current} onclick={() => choose(thread.thread_id)}>
      <strong>{thread.title || thread.first_prompt || 'Thread ' + thread.thread_id}</strong>
      {#if thread.labels.length}<div>{#each thread.labels as label}<span>{label}</span>{/each}</div>{/if}
      <small>#{thread.thread_id} · {thread.runs} {thread.runs === 1 ? 'run' : 'runs'}</small>
      <small>{recordedTime(thread.last_activity)}</small>
    </button>
  {/each}
  <button class="older" disabled={busy} aria-current={unthreaded} onclick={() => choose(null, true)}>Unthreaded · {count} runs</button>
</nav>

<style>
  nav{display:flex;flex-direction:column;gap:5px;min-height:100%;padding:16px 12px}
  h2{font-size:10px;text-transform:uppercase;letter-spacing:.13em;color:var(--muted);padding:12px 10px 0}
  button{border:1px solid transparent;border-radius:8px;background:none;text-align:left;cursor:pointer;padding:10px;font-size:12px;line-height:1.5;overflow-wrap:anywhere}
  button:hover,.new{background:var(--ink-raised);border-color:var(--line-strong)}
  button[aria-current=true]{background:#221d31;border-color:#66517e}
  strong{display:-webkit-box;-webkit-box-orient:vertical;-webkit-line-clamp:2;overflow:hidden;font-weight:500;margin-bottom:4px}
  small{display:block;color:var(--text-soft)}
  span{display:inline-block;color:#d0b9ed;background:#352c49;border-radius:4px;font-size:10px;padding:2px 5px;margin:0 4px 4px 0}
  .older{margin-top:auto;color:var(--text-soft);border-top-color:var(--line)}
</style>
