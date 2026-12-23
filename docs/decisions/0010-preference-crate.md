# 0010 — `preference`: tool-transition posteriors over grundy-sim Parquet traces

- Status: **Proposed**. The direction (crate, file-format boundary, DuckDB over Parquet, required `model_id`, Thompson selection) was set by the human lead's spec. The details below were chosen by the development agent and await review.
- Date: 2026-12-15
- Decided by: pending

## Context

grundy-sim runs investigations and records which tools a model calls, in what order, and whether the run succeeded. Grundyoke needs to turn those records into a preference over the next tool that can be sampled. The preference must be per model, decay over time, and keep exploring when evidence is thin. The computation is deterministic, which is why invariant 07 says it belongs outside the model.

## Decision

- **A new library crate, `crates/preference`, with no internal dependencies.** It is listed explicitly as a workspace member. Nothing depends on it yet. It owns no durable state.
- **The repository boundary is a file format.** grundy-sim writes Parquet, one row per transition. Grundyoke reads the files in place through an in-memory DuckDB `read_parquet` view. There is no import, no write path, no RPC and no shared library. The schema is the contract, and it is documented in [docs/runbooks/components/preference.md](../runbooks/components/preference.md).
- **`model_id` is required on every row**, and a posterior is for exactly one model. Pooling is a separate method, `posterior_pooled`, which names the extra models. `env_id` is an optional filter.
- **The weight is `decay^age_days * (1/run_cost)^lambda`, summed onto `alpha`.** The weights are computed in one `GROUP BY to_tool` query. `now` is always a parameter.
- **Thompson selection is argmax over `Gamma(c_i, 1)` draws**, using an RNG the caller supplies.

### Details chosen by the agent

1. **The spec's test thresholds for 1 and 3 were replaced, with the human lead's agreement.** The spec expected `[9, 1]` to win 90% ± 2% and `[3, 1]` to choose C more than 15% of the time. Those are posterior-mean rates. Argmax Thompson gives 1 − 0.5⁹ ≈ 99.8% and 0.5³ = 12.5%. The lead chose to keep argmax, so the tests assert the analytic rates. Test 3 asserts C ∈ [11%, 14%], which rules out both greedy selection (0%) and probability matching (25%).
2. **Rows after `now` are excluded.** This makes a replay at a historical `now` see only the evidence available then. It also prevents a future row from getting a weight above 1.
3. **Observed tools that are not in `known_tools`** are returned in `Posterior::unknown` and are not sampled, so evidence is not dropped silently.
4. **Contract violations are errors.** `Corpus::open` refuses NULL `model_id`, `to_tool` or `observed_at`, and missing columns. A non-zero `lambda` refuses matching rows without a positive `run_cost`.
5. **Model pooling** takes `config.model_id` plus the named models. Naming no extra model is the same as not pooling.
6. **`preference-inspect` defaults `--now` to the model's latest `observed_at`** instead of the system clock, so an old batch prints the same table every time. It also accepts `--tools`, `--env`, `--alpha`, `--decay`, `--lambda` and `--pool-with`. Its arguments are parsed by hand, because the spec allows no argument-parser dependency.
7. **The RNG stream is pinned by a reference-sequence test** against the locked `rand` 0.10 / `rand_distr` 0.6. `StdRng` is not portable across `rand` versions, so a dependency bump that changes it must be a visible decision.
8. **Fixtures** are Parquet files generated once from the committed `tests/fixtures/fixtures.sql`. The SQL is the reviewable source. Tests only read the files.
9. **Verdict and model filtering tests** are in `tests/filtering.rs`, in addition to the spec's `sampling.rs`, `decay.rs` and `determinism.rs`.

## Alternatives considered

- **Probability matching** (draw p ~ Dirichlet, then a tool ~ Categorical(p)). It would have met the spec's original thresholds. It was rejected by the lead in favour of argmax Thompson, which commits to the better-supported tool more readily.
- **Importing traces into Grundyoke's `datasets.duckdb`.** Rejected by the spec: it duplicates the corpus and introduces a second writer, and the Parquet files are already immutable, hashable and versionable.
- **Computing weights in Rust from per-row results.** Not chosen. The single aggregate query has the same shape as the later analysis, and it keeps row data inside DuckDB.

## Consequences

- grundy-sim must write the schema above. A change to it is a contract change for both repositories.
- The crate is not yet reachable by Wallace or the desktop. It is not a capability in `sact`, a `cruntime` component, or an MCP tool (invariant 21). How Wallace consumes it is an open question for the lead.
- It is outside the dependency table in ARCHITECTURE.md §4 until something depends on it.
- Out of scope, as the spec states: a model client, servers, async code, migrations, n-gram orders above 1, DAG traces, ETL, and a DuckDB write path.
