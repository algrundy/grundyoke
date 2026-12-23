# E-0001 — Selection on a singleton corpus

2026-12-23. [R-0001](../research/R-0001-temperament.md). Local Mac, branch `thread-viewer`, working tree based on 08bb298. Fresh temporary state, scripted Responses endpoint and the checked-in temperament Parquet fixture. Run `cargo build -p grundyoke` and `python3 scripts/check-thread-memory.py`.

## Runs and result

Thread 2 used model tag `fixture`, style “brief-fixture”, neutral settings except deference and identical input “try selection”. Both runs completed one real dataset_catalog attempt. Neither created a view.

| Run | Deference | Tools offered on first turn | Temperament SHA-256 prefix |
|---|---|---|---|
| 7 | 0 | 21 | b5cc2ccab9ac |
| 8, replay of 7 | 1 | 1, dataset_catalog | 86fd0a9f1e60 |

The captured input, style digest and context digest matched. The sampled receipt recorded dataset_catalog. This confirms the offered tools changed under controlled conditions.

Separately, `cargo test -p preference --test temperament -- --nocapture` sampled concentrations (3, 1) with seed 42. The rare tool appeared 2,499 times in 20,000 argmax draws and 4,994 times in 20,000 probability-matching draws. Expected counts were 2,500 and 5,000.

## Limits

No inference model was used. The endpoint was instructed to choose the same tool both times. The test cannot establish model behavior, cross-model transfer, improved decisions, claim verification, cost or abandonment. For a model trial use isolated state copies and matched prompts, record the available traces and receipts, and label outcomes independently.
