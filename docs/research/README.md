# Research

Hypotheses and methodology, written **before** an experiment runs: what we expect, why, how we will measure it, and what result would change our minds. Results go to [../experiments/](../experiments/README.md), which link back here.

A research feature has two milestones that are tracked separately: **implemented** (the mechanism exists and is tested) and **validated** (an experiment measured its effect). The decision index records which one is done ([0021](../decisions/0021-documentation-structure-and-completion-evidence.md)).

## Template

```markdown
# R-NNNN — Title

- Status: Draft | Ready | Running | Concluded
- Related decisions: (records)
- Experiments: (links, once run)

## Question
## Hypothesis
What we expect and why.
## Method
States, models and profiles, prompts, number of runs, what is held fixed, and what is measured from receipts.
## What would change our minds
## Threats to validity
```

## Open questions recorded elsewhere so far

These hypotheses predate this directory and live in their decision records. Move them here as `R-NNNN` files when an experiment is planned.

| Question | Where |
|---|---|
| Does a temperament transfer across models? Can observed temperament be measured from traces? | [0015](../decisions/0015-temperament.md), "Consequences" |
| Do learned tool-transition posteriors improve Wallace's tool choices? | [0010](../decisions/0010-preference-crate.md) |
| Does flagging what is leaving context lead a model to keep what matters on its notepad? | [0018](../decisions/0018-thread-centric-analytics.md) §2 |
| Does showing a saved result's SQL stop models from re-aggregating already-aggregated rows? | [plan 0010](../plans/active/0010-wallace-investigation-views.md) |
