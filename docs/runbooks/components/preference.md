# `preference`: tool-transition preferences from grundy-sim traces

`crates/preference` learns which tool to call next from the runs that grundy-sim records. For a state (the previous tool and its outcome), it builds a Dirichlet posterior over the next tool from successful runs, and picks one tool by Thompson sampling. It is a library plus one inspection binary. It has no model client, network access, async code or reads of the clock. See [decision 0010](../../decisions/0010-preference-crate.md).

## The interface is a file format

grundy-sim writes run traces as Parquet, one file per batch and one row per transition. Grundyoke reads those files in place. Neither repository depends on the other at runtime, and there is no import step: `Corpus::open(glob)` puts an in-memory DuckDB view over `read_parquet(glob, union_by_name = true)`. No DuckDB file is created. If one is ever added, it is a cache that can be rebuilt from the Parquet corpus.

### Trace schema (the contract)

| column | type | required | meaning |
|---|---|---|---|
| `run_id` | VARCHAR | | the run |
| `seq` | INTEGER | | position within the run |
| `from_tool` | VARCHAR | | the previous tool; NULL at the start of a run |
| `from_outcome` | VARCHAR | | `ok`, `error` or NULL |
| `to_tool` | VARCHAR | **yes** | the tool that was called |
| `observed_at` | TIMESTAMP | **yes** | when the transition happened (UTC) |
| `run_verdict` | VARCHAR | | `success`, `failure`, `abandoned` or NULL |
| `run_cost` | INTEGER | when `lambda` ≠ 0 | tool calls in the run; must be > 0 |
| `model_id` | VARCHAR | **yes** | the model that made the choice |
| `env_id` | VARCHAR | | the sim environment / generator configuration |
| `seed` | BIGINT | | the run's RNG seed |

All eleven columns must exist. `Corpus::open` refuses a corpus that has a NULL in a required column (`Error::NullRequired`). A non-zero `lambda` refuses matching rows with a NULL or non-positive `run_cost` (`Error::InvalidRunCost`). A glob that matches no file is a DuckDB error. DuckDB globs support `*`, `?`, `[..]` and `**`, but not `{a,b}`.

`model_id` is required because a transition table learns how one model behaves. Pooling two models gives a distribution that describes neither of them. A posterior is therefore always for exactly one model, and pooling is a separate, explicit call. `env_id` is a filter for the same reason.

## Computation

Over the rows that match the state (`IS NOT DISTINCT FROM`, so NULL matches only NULL), the model, the optional environment, `run_verdict = 'success'` and `observed_at <= now`:

```
weight(obs)            = decay^age_days * (1 / run_cost)^lambda
concentration(to_tool) = alpha + Σ weight
```

The defaults are `alpha` 1.0, `decay` 0.99 per day (an observation 69 days old counts about half) and `lambda` 0. Every tool in `known_tools` gets an entry, in that order, even with no evidence. Observed tools that are not in `known_tools` are returned in `Posterior::unknown` and are never sampled.

Rows after `now` are excluded, so a replay at a historical `now` sees only the evidence that existed then.

**Selection** draws `y_i ~ Gamma(c_i, 1)` for each entry in order and returns the argmax. For two tools with concentrations `[a, 1]`, the second tool wins with probability `(1/2)^a`. That is 12.5% for `[3, 1]` and 0.2% for `[9, 1]`. These rates are *not* the posterior means (25% and 10%). `Posterior::probabilities` reports the means, for display only.

**Determinism.** The caller passes the RNG. The same posterior, the same entry order and the same seed give the same choices. `tests/determinism.rs` pins a reference sequence. If it fails after a `rand`/`rand_distr` update, earlier replays will no longer reproduce.

## Using it

```rust
let corpus = preference::Corpus::open("traces/2026-12/*.parquet")?;
let mut cfg = preference::PosteriorConfig::new("qwen-9b", tools, now);
cfg.env_id = Some("gen-v3".into());
let posterior = corpus.posterior(&State::after("search", Outcome::Ok), &cfg)?;
let next = posterior.sample(&mut rng);
// Pooling is explicit:
let pooled = corpus.posterior_pooled(&state, &cfg, &["qwen-3b".into()])?;
```

### `preference-inspect`

```
cargo run -p preference --bin preference-inspect -- dump \
    --corpus 'traces/*.parquet' --model model-a --state A:ok
cargo run -p preference --bin preference-inspect -- simulate \
    --corpus 'traces/*.parquet' --model model-a --state A:ok --n 1000 --seed 42
```

A state is written `^` (run start), `tool:ok`, `tool:error` or `tool:-` (NULL outcome). Options: `--env`, `--tools a,b,c` (default: every `to_tool` the model has used), `--now <rfc3339>` (default: the model's latest `observed_at`, so an old batch gives the same table every time), `--alpha`, `--decay`, `--lambda`, and `--pool-with <model>` (repeatable). The header prints every value that was used.

## Tests and fixtures

`cargo test -p preference` builds with the workspace's usual DuckDB setup (see the README). The fixtures in `crates/preference/tests/fixtures/` are committed Parquet files made from `fixtures.sql`. Tests never generate them. To change a fixture, edit the SQL and rerun it with any DuckDB (`duckdb < fixtures.sql` in that directory).

## Failure modes

- A corpus that breaks the contract is refused when it is opened, not read as empty.
- A model with no rows gives the prior (alpha for every tool). `preference-inspect` refuses an unknown model and lists the models that exist.
- A stale `known_tools` list shows up in `Posterior::unknown` instead of dropping evidence silently.
- `sample` panics on an empty or invalid hand-built posterior. `try_sample` returns an error instead. Posteriors from `Corpus` are always valid.

## Removing it

Nothing depends on the crate. Delete `crates/preference`, its workspace member line, this page and decision 0010.

## Wallace profiles under decision 0015

Copy [neutral.toml](../../../profiles/neutral.toml), edit it and pass the path to `thread change N --temperament FILE`. The HTTP and desktop editors send the TOML text itself. Only human profile operations change it. Version 1 accepts positive finite alpha, decay in (0,1], nonnegative finite lambda, selection of `thompson_argmax` or `probability_matching`, deference in [0,1] and optional style up to 512 characters. The file limit is 8192 bytes.

With zero deference the model chooses normally. For positive deference set `GRUNDYOKE_TRACES` on the worker host to an operator-controlled Parquet path or glob. A sampled turn requires usable traces for that model. Missing traces or an empty overlap fail selection visibly. The application intersects recorded tools with CPM's permitted built-in read effects. Argument-sensitive operations and writes are excluded. A required note takes priority. The Rig hook narrows advertised tools and still permits a final answer. CPM checks every attempted call. Inspect `run.input.choices` for the draw, seed, state, posterior and selected tool. Compare those with attempts to see what ran.

The extension for grundy-sim is a nullable VARCHAR column `temperament_digest` containing the SHA-256 of the exact profile TOML. Legacy files can omit it. The external producer has not been changed. The runtime stores the file and digest and hashes style separately. Attempt counts and Shannon entropy in bits are computed from actual calls. Claim verification, abandonment and cost per verified claim stay null without labeled observations. See [the experiment](../../experiments/E-0001-temperament.md).
