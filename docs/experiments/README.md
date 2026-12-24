# Experiments

Empirical results: what was run, on which state, model, and profile, and what the receipts show. An experiment cites the research question it tests ([../research/](../research/README.md)) and the run, thread, and view IDs that are its evidence. Record failures and null results as carefully as successes.

## Template

```markdown
# E-NNNN — Title

- Date:
- Research question: (R-NNNN, or "exploratory")
- State: (copy name and what it was copied from)
- Build: (branch and commit)
- Threads and profiles: (IDs, models)

## Setup
## Runs
One row per run: run ID, prompt, model, outcome, and what the receipt shows.
## Result
## Limits
What this does not show.
```

## Results recorded elsewhere so far

These predate this directory and live in plan records. New experiments go here as `E-NNNN` files.

| Result | Where |
|---|---|
| Wallace on committee names before and after pinned links: 17 runs on qwen3.5:9b, by prompt; re-aggregation in 2 of 6 graph runs | [plan 0010](../plans/active/0010-wallace-investigation-views.md), "Pinned links (decision 0019)" |
| Threads with a profile change: qwen3.5:9b vs qwen3:32b-8k on the same prompt (run 19 re-aggregated) | [plan 0015](../plans/active/0015-threads.md), "Findings" |
| Donor ranking with a 9B model under different response bounds | [plan 0009](../plans/completed/0009-saved-results-and-query-executors.md) |
