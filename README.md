# Grundyoke (Grundy's AI Yoke)

Grundyoke is a component-oriented environment in which Wallace and human operators collaboratively pursue objectives, compose capabilities, retain knowledge, inspect evidence, and revise work.


![grundygraph](./docs/assets/grundy-graph.png)
![grundytimline](./docs/assets/grundy-timeline.png)
![grundyprompt](./docs/assets/grundy-prompt.png)

## Running it

`./run-grundyoke.py` opens the Grundyoke desktop, an Electron window for asking Wallace questions, following their progress, cancelling them, and reopening recorded runs. By default it connects to Wallace on Smackstation: it wakes the box if it's asleep, starts `grundyoke serve` there, and tunnels over SSH. `--local` runs everything on this machine instead.

- **First time:** [Installing Grundyoke](docs/runbooks/install.md) sets up the Mac and Smackstation, including the `serve` and power-policy install scripts in `scripts/smackstation/`.
- **Day to day:** [Live desktop](docs/runbooks/desktop.md), plus [Remote Wallace execution](docs/runbooks/remote.md) for the server, sleep and wake.

## Status

The first runnable slice covers FEC individual contributions. Wallace and human operators can discover an official bulk archive, retain it, and import its rows through the same MCP tools. See the [FEC INDIV runbook](docs/runbooks/components/fec-indiv.md) for setup and verification.

Wallace and operators can also retain the official FEC documentation, propose table definitions that deterministic checks validate, publish append-only snapshots of Committee Master and INDIV, and link contributions to the committee snapshot of their cycle. Inferred rows are stored in named DuckDB tables, and SQLite keeps the operational receipts. See [FEC table inference and linking](docs/runbooks/components/fec-tables.md).

Wallace and operators can query a published revision or a saved result with `dataset_query`, in any installed dialect, and keep a large result whole as a Parquet saved result to page, query further, or browse. They can save statements by name, and read what any run did, or is doing, with `run_list` and `run_inspect`. A second process can watch a live run and page saved results through `grundyoke runs`, `grundyoke inspect`, or `grundyoke mcp --read-only`. See [Dataset queries, saved results, and run inspection](docs/runbooks/components/queries.md).

An operator can also register signed [capability components](docs/runbooks/components/capabilities.md), built in capability repositories such as Vact and published with `grundyctl`. Each approved release becomes an MCP tool that Wallace and humans call with artifact digests. Every call commits a receipt with the exact release, input digest, and output digest.

The external Sact service path (independently running native services) was removed in favour of signed components only. See [decision 0016](docs/decisions/0016-retire-external-sact-services.md).

## Existing local state

New checkouts default to `.grundyoke`. The CLI and `run-grundyoke.py --local` reopen an existing `.codiak` directory when `.grundyoke` is absent. Specify `--state PATH` to select a directory. Existing `codiak.sqlite3` databases open in place when `grundyoke.sqlite3` is absent, so recorded runs, datasets, and artifacts stay available.

Use `grundyoke` as the MCP executable and `./run-grundyoke.py` to start the desktop. The desktop settings use the `GRUNDYOKE_` prefix. MCP clients can read tool contracts at `_meta["grundyoke/contract"]`. The server also publishes the previous key for existing clients.

## Orientation

| Document | Contents |
|---|---|
| [INVARIANTS.md](INVARIANTS.md) | Foundational, binding requirements. |
| [AGENTS.md](AGENTS.md) | Protocol for development agents. |
| [ARCHITECTURE.md](ARCHITECTURE.md) | Proposed architecture: crates, dependency boundaries, state ownership (draft). |
| [Workflow overview](docs/runbooks/workflow-overview.md) | Run Wallace from the Mac, inspect receipts, and manage the Smackstation runtime. |
| [CONTRIBUTING.md](CONTRIBUTING.md) | How humans and agents contribute: decisions first. |
| [docs/](docs/README.md) | Map of the documentation. |
| [Decision index](docs/decisions/README.md) | Architectural decisions, their implementation status, and rejected options. |
| [Invariant checks](docs/invariant-checks.md) | What enforces each invariant. |
| [docs/plans/](docs/plans/) | Active, backlog, and completed work items. |
| [Roadmap](docs/roadmap/README.md) | What comes next. |

## Layout

```
crates/       Rust workspace: grundyoke and grundyctl (binaries), cpm, sact, cruntime, crules, cmcp, wallace,
              capability, capability-sdk, preference
components/   WASM capability components
services/     Independently managed services (justification required)
recipes/      Starlark recipe definitions
policies/     Starlark policy definitions
ui/           User interface
docs/         Decisions, plans, roadmap, research, experiments, runbooks
scripts/      Fitness checks and helpers
tests/        Cross-crate and user-facing workflow tests
```

## Development

Use a current stable Rust toolchain. This slice was verified with Rust 1.100. Grundyoke has no git dependencies. `cargo build --locked -p grundyoke -p grundyctl` builds the application and the capability publishing tool.

```
export DUCKDB_DOWNLOAD_LIB=1
export LD_LIBRARY_PATH="$PWD/target/debug/deps${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}"
cargo fmt --all -- --check
cargo check --workspace
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
```

The desktop in `ui/desktop/` needs Node.js 22 or newer with npm. Its tests need no build:

```
cd ui/desktop && npm ci && npm test
```

The DuckDB build flag downloads the pinned library on supported targets. The library path above is for Linux debug builds. With a compatible system library, omit those exports or point the build to it using `DUCKDB_LIB_DIR`. The linked library runs in the Grundyoke process.
