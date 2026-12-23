# 0011 — `preference` crate: transition posteriors over grundy-sim traces

- **Owner:** development agent (Claude Code), for the human lead
- **Status:** implemented and tested on branch `preference-crate`, not committed. Awaiting review of [decision 0010](../../decisions/0010-preference-crate.md).

## Objective

Implement the lead's spec: a pure-CPU library that reads grundy-sim Parquet traces with DuckDB, builds a decay-weighted Dirichlet posterior over the next tool for one model, and selects by Thompson sampling. Also build `preference-inspect` (`dump`, `simulate`) so that the tables can be read by eye.

## Scope

- In scope: `crates/preference` (library, binary, tests, fixtures), the workspace member line, [docs/runbooks/components/preference.md](../../runbooks/components/preference.md), decision 0010, and the ARCHITECTURE.md entries.
- Out of scope, per the spec: a model client, servers, async code, migrations, n-gram orders above 1, DAG traces, ETL, and a DuckDB write path. Changes to grundy-sim are also out of scope; it does not yet write traces.

## Decisions during the work

- The spec's thresholds for tests 1 and 3 contradicted its own algorithm. Argmax Thompson gives 99.8% and 12.5%, not 90% and more than 15%. The lead chose to keep argmax and correct the tests (decision 0010, detail 1).
- The other details are listed in decision 0010.

## Verification

- `cargo test -p preference`: 22 tests pass (sampling 5, decay 4, determinism 3, filtering 10). `cargo fmt --check` and `cargo clippy --all-targets -D warnings` are clean for the crate.
- `preference-inspect dump` and `simulate` were run against the fixtures. The hand-computed concentrations match (for example, B = 8.4348 across four batches). The simulated win rate for `[3, 2]` was 0.683, against an analytic value of 0.6875. An unknown model and a NULL-`model_id` corpus are both refused with clear messages.

## Not verified

- **The workspace's standard DuckDB link path.** `DUCKDB_DOWNLOAD_LIB=1` could not fetch libduckdb in the development environment, because GitHub's release-asset host was unreachable. Everything above was built with `--features duckdb/parquet`. That compiles the same pinned DuckDB 1.5.3 from the source shipped in `libduckdb-sys`, in a separate target directory, without editing any manifest. The crate code does not depend on how DuckDB is linked, but `cargo test -p preference` with the README's environment has not been run.
- No real grundy-sim traces exist yet, so the crate has only seen fixtures.
- Wallace, MCP and the desktop cannot reach the crate (invariant 21). How Wallace will consume it is undecided.

## Next

1. A human runs `cargo test -p preference` with the README's DuckDB setup.
2. The lead reviews decision 0010.
3. grundy-sim writes traces in the documented schema.
4. Decide how the posterior becomes a capability that Wallace can use.
