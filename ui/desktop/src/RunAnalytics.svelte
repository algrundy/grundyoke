<script>
  import { elapsed, OUTCOME_LABELS, recordedDuration } from './format.js';

  // Counts always cover every receipt. The parent applies the filter to the
  // timeline below, so selecting a row never changes the numbers in it.
  let { receipts, filter, onFilter } = $props();

  // Fixed order, so rows keep their place while a live run settles.
  const OUTCOME_ORDER = ['completed', 'failed', 'cancelled', 'interrupted', 'stopped', 'running'];
  const OUTCOME_MARKS = { completed: '✓', failed: '✕', cancelled: '⊘', interrupted: '!', stopped: '?', running: '…' };
  const RUN_IDS_SHOWN = 4;

  const COLUMNS = [
    { key: 'name', label: 'Tool' },
    { key: 'runs', label: 'Runs', title: 'Runs that attempted this tool. Selecting the tool shows these runs.' },
    { key: 'attempts', label: 'Attempts' },
    { key: 'completed', label: 'Completed' },
    { key: 'failed', label: 'Failed' },
    { key: 'denied', label: 'Denied' },
    { key: 'other', label: 'Other', title: 'Attempts with any other status, such as running, cancelled, or interrupted' },
    { key: 'duration', label: 'Recorded time', title: 'Sum of durations for attempts with both timestamps. Bars compare tools with the longest total.' }
  ];

  let sort = $state({ key: 'duration', descending: true });

  function emptyCounts() {
    return { attempts: 0, completed: 0, failed: 0, denied: 0, other: 0 };
  }

  function countAttempt(counts, status) {
    counts.attempts += 1;
    counts[['completed', 'failed', 'denied'].includes(status) ? status : 'other'] += 1;
  }

  function outcomeRank(status) {
    const index = OUTCOME_ORDER.indexOf(status);
    return index < 0 ? OUTCOME_ORDER.length : index;
  }

  function summarize(runs, selected) {
    const outcomes = new Map();
    const tools = new Map();
    const outcomeFor = (status) => {
      if (!outcomes.has(status)) outcomes.set(status, { status, runIds: [], attempts: new Map() });
      return outcomes.get(status);
    };
    // A live run can leave the selected outcome. Keep that row so it can be cleared.
    if (selected?.kind === 'status') outcomeFor(selected.value);

    for (const run of runs) {
      const outcome = outcomeFor(run.status);
      outcome.runIds.push(run.runId);
      for (const attempt of run.attempts) {
        const name = attempt.capability;
        if (!tools.has(name)) {
          tools.set(name, { name, runIds: new Set(), failedIn: new Set(), deniedIn: new Set(), timed: 0, duration: 0, ...emptyCounts() });
        }
        const tool = tools.get(name);
        outcome.attempts.set(attempt.status, (outcome.attempts.get(attempt.status) ?? 0) + 1);
        countAttempt(tool, attempt.status);
        tool.runIds.add(run.runId);
        if (attempt.status === 'failed') tool.failedIn.add(run.runId);
        if (attempt.status === 'denied') tool.deniedIn.add(run.runId);
        const duration = recordedDuration(attempt.startedAt, attempt.finishedAt);
        if (duration !== null) {
          tool.timed += 1;
          tool.duration += duration;
        }
      }
    }
    return {
      outcomes: [...outcomes.values()].sort((left, right) =>
        outcomeRank(left.status) - outcomeRank(right.status) || String(left.status).localeCompare(String(right.status))),
      tools: [...tools.values()].map((tool) => ({ ...tool, runs: tool.runIds.size }))
    };
  }

  function sortTools(tools, { key, descending }) {
    const direction = descending ? -1 : 1;
    return [...tools].sort((left, right) => {
      if (key === 'name') return direction * left.name.localeCompare(right.name);
      // Tools without a recorded duration are unknown, not zero. Keep them last.
      if (key === 'duration' && !left.timed !== !right.timed) return left.timed ? -1 : 1;
      return direction * (left[key] - right[key]) || right.attempts - left.attempts || left.name.localeCompare(right.name);
    });
  }

  function sortBy(key) {
    sort = { key, descending: sort.key === key ? !sort.descending : key !== 'name' };
  }

  /** Attempt statuses as recorded: completed, failed, denied, then any others. */
  function attemptMix(attempts) {
    const known = ['completed', 'failed', 'denied'].filter((status) => attempts.has(status));
    const others = [...attempts.keys()].filter((status) => !known.includes(status)).sort();
    return [...known, ...others].map((status) => [status, attempts.get(status)]);
  }

  function isSelected(kind, value) {
    return filter?.kind === kind && filter.value === value;
  }

  const overview = $derived(summarize(receipts, filter));
  const tools = $derived(sortTools(overview.tools, sort));
  const longest = $derived(Math.max(0, ...overview.tools.map((tool) => tool.duration)));
  const columns = $derived(COLUMNS.filter(({ key }) => key !== 'other' || overview.tools.some((tool) => tool.other)));
</script>

<div class="analytics">
  <section aria-labelledby="analytics-outcomes">
    <header>
      <h3 id="analytics-outcomes">Run outcomes</h3>
      <p>One outcome per run, whatever its tools did. Select one to filter the timeline.</p>
    </header>
    <table class="outcomes">
      <thead>
        <tr>
          <th scope="col">Outcome</th>
          <th scope="col" class="number">Runs</th>
          <th scope="col" class="share"><span class="hidden">Share of runs</span></th>
          <th scope="col">Run IDs</th>
          <th scope="col">Tool attempts in these runs</th>
        </tr>
      </thead>
      <tbody>
        {#each overview.outcomes as outcome (outcome.status)}
          {@const earlier = outcome.runIds.length - RUN_IDS_SHOWN}
          <tr data-outcome={outcome.status} class:selected={isSelected('status', outcome.status)}>
            <th scope="row">
              <button class="row" aria-pressed={isSelected('status', outcome.status)} onclick={() => onFilter('status', outcome.status)}>
                <span class="mark" aria-hidden="true">{OUTCOME_MARKS[outcome.status] ?? '•'}</span>
                <span>{OUTCOME_LABELS[outcome.status] ?? outcome.status}</span>
              </button>
            </th>
            <td class="number total">{outcome.runIds.length}</td>
            <td class="share"><span class="track" aria-hidden="true"><i style:width="{receipts.length ? (outcome.runIds.length / receipts.length) * 100 : 0}%"></i></span></td>
            <td class="ids">{#if earlier > 0}<small>{earlier} earlier,</small>{' '}{/if}{outcome.runIds.slice(-RUN_IDS_SHOWN).join(', ') || '—'}</td>
            <td class="mix">
              {#each attemptMix(outcome.attempts) as [status, count], index (status)}{#if index}{' · '}{/if}<span class:failed={status === 'failed'} class:denied={status === 'denied'}>{count} {status}</span>{:else}<span class="none">None recorded</span>{/each}
            </td>
          </tr>
        {/each}
      </tbody>
    </table>
  </section>

  {#if tools.length}
    <section aria-labelledby="analytics-tools">
      <header>
        <h3 id="analytics-tools">Tool usage</h3>
        <p>Counts are attempts, separate from how the run ended. Select a tool to show its runs.</p>
      </header>
      <table class="tools">
        <thead>
          <tr>
            {#each columns as column (column.key)}
              <th scope="col" class={column.key} class:number={column.key !== 'name'}
                aria-sort={sort.key === column.key ? (sort.descending ? 'descending' : 'ascending') : undefined}>
                <button class="sort" title={column.title} onclick={() => sortBy(column.key)}>{column.label}<span class="arrow" aria-hidden="true">{sort.key === column.key ? (sort.descending ? '↓' : '↑') : ''}</span></button>
              </th>
            {/each}
          </tr>
        </thead>
        <tbody>
          {#each tools as tool (tool.name)}
            {@const selected = isSelected('tool', tool.name)}
            <tr class:selected>
              <th scope="row">
                <button class="row" aria-pressed={selected} onclick={() => onFilter('tool', tool.name)}><code>{#each tool.name.split(/(?<=[_.])/) as part, index (index)}{part}<wbr />{/each}</code></button>
              </th>
              {#each columns.slice(1, -1) as { key } (key)}
                <td class="number {key}" class:zero={tool[key] === 0}>{tool[key]}</td>
              {/each}
              <td class="number duration">
                {#if tool.timed}
                  {elapsed(tool.duration)}
                  {#if tool.timed < tool.attempts}<small>{tool.timed} of {tool.attempts} timed</small>{/if}
                  <span class="track" aria-hidden="true"><i style:width="{longest ? (tool.duration / longest) * 100 : 0}%"></i></span>
                {:else}
                  <span class="none">Not recorded</span>
                {/if}
              </td>
            </tr>
            {#if selected && (tool.failed || tool.denied)}
              <tr class="where">
                <td colspan={columns.length}>
                  {#if tool.failed}<span class="failed">Failed in run {[...tool.failedIn].join(', ')}</span>{/if}
                  {#if tool.denied}<span class="denied">Denied in run {[...tool.deniedIn].join(', ')}</span>{/if}
                </td>
              </tr>
            {/if}
          {/each}
        </tbody>
      </table>
    </section>
  {/if}
</div>

<style>
  .analytics{container-type:inline-size;color:#c4d0e2;font-size:12px;line-height:1.4}
  section{margin:18px 0}
  header{display:flex;align-items:baseline;flex-wrap:wrap;gap:2px 10px;margin-bottom:4px}
  h3{font-size:14px;font-weight:550;color:#e4eaf4;margin:0}
  p{color:#a1b1c9;font-size:11px;margin:0}

  table{width:100%;border-collapse:collapse;font-variant-numeric:tabular-nums}
  th,td{text-align:left;font-weight:400;padding:5px 8px;border-bottom:1px solid #223046;vertical-align:middle}
  thead th{color:#a1b1c9;font-size:11px;white-space:nowrap;border-color:#35455e}
  .number{text-align:right}
  .total{color:#e4eaf4;font-weight:600}
  small,.none{color:#a1b1c9;font-size:11px}

  /* The row's button covers the whole row, so each row is one target. */
  tbody tr{position:relative}
  tbody tr:not(.where):hover{background:#162133}
  tbody tr.selected,tbody tr.selected:hover{background:#2a2140;box-shadow:inset 2px 0 #b392d9}
  button{font:inherit;color:inherit;background:none;border:0;padding:0;cursor:pointer;text-align:inherit}
  .row{display:flex;align-items:baseline;gap:7px;color:#dde5f1}
  .row::after{content:'';position:absolute;inset:0;border-radius:3px}
  .row:focus-visible{outline:none}
  .row:focus-visible::after{outline:2px solid #cbb2ed;outline-offset:-2px}
  .selected .row{color:#f1e7ff}
  code{font-size:12px;overflow-wrap:anywhere}

  .track{display:block;height:6px;border-radius:3px;background:#1c283a;overflow:hidden}
  .track i{display:block;height:100%;border-radius:3px;background:var(--tone,#9b80c8)}

  .outcomes tr{--tone:#8593ab}
  .outcomes [data-outcome='completed']{--tone:#7fb59b}
  .outcomes [data-outcome='failed']{--tone:#e08a72}
  .outcomes [data-outcome='interrupted']{--tone:#d0a95f}
  .outcomes [data-outcome='running']{--tone:#b392d9}
  .outcomes th:first-child{width:25%}
  .outcomes .number{width:44px}
  .outcomes .share{width:18%}
  .outcomes .mark{flex:none;width:12px;text-align:center;font-weight:700;color:var(--tone)}
  .row span:first-letter{text-transform:uppercase}
  .mix span{white-space:nowrap}

  .failed:not(.zero,th){color:#f0a592}
  .denied:not(.zero,th){color:#e2c07c}
  .zero{color:#74849c}
  .tools th:first-child{width:34%}
  .tools .duration{width:20%}
  .duration small{margin-left:4px;white-space:nowrap}
  .duration .track{margin-top:3px}
  .sort{border-radius:3px;white-space:nowrap}
  .sort:hover,th[aria-sort] .sort{color:#ddc8f5}
  .sort:focus-visible{outline:2px solid #cbb2ed;outline-offset:2px}
  .arrow{display:inline-block;width:11px;text-align:right}
  .where td{background:#1d1a2e;font-size:11px;overflow-wrap:anywhere}
  .where span + span{margin-left:14px}

  .hidden{position:absolute;width:1px;height:1px;overflow:hidden;clip-path:inset(50%)}
  /* The app's minimum window leaves about 625px. Tool names need the room more
     than Completed, which is the remainder of the other counts. */
  @container (max-width:680px){
    th,td{padding-inline:6px}
    .tools .completed{display:none}
    .outcomes .share{width:12%}
    .outcomes .mix{width:35%}
  }
  @container (max-width:560px){
    .outcomes .share{display:none}
  }
</style>
