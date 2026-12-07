# Codiak

Codiak is a component-oriented environment in which Wallace and human operators collaboratively pursue objectives, compose capabilities, retain knowledge, inspect evidence, and revise work.

## Status

The first runnable slice covers FEC individual contributions. Wallace and human operators can discover an official bulk archive, retain it, and import its rows through the same MCP tools. See the [FEC INDIV runbook](docs/components/fec-indiv.md) for setup and verification.

An operator can also register signed [Vact component releases](docs/components/vact.md). Each approved release becomes an MCP tool that Wallace and humans call with artifact digests. Every call commits a receipt with the exact release, input digest, and output digest.

Operators can register independently running [Sact services](docs/components/native-services.md) through the same tool and receipt workflow.

## Orientation

| Document | Contents |
|---|---|
| [INVARIANTS.md](INVARIANTS.md) | Foundational, binding requirements. |
| [AGENTS.md](AGENTS.md) | Protocol for development agents. |
| [ARCHITECTURE.md](ARCHITECTURE.md) | Proposed architecture: crates, dependency boundaries, state ownership (draft). |
| [docs/decisions/](docs/decisions/) | Architectural decision records. |
| [work/](work/) | Active, backlog, and completed work items. |

## Layout

```
crates/       Rust workspace: codiak (binary), cpm, sact, cruntime, crules, cmcp, wallace
components/   WASM capability components
services/     Independently managed services (justification required)
recipes/      Starlark recipe definitions
policies/     Starlark policy definitions
ui/           User interface
docs/         Decisions and component documentation
work/         Development coordination
tests/        Cross-crate and user-facing workflow tests
```

## Development

Use a current stable Rust toolchain. This slice was verified with Rust 1.100. Two dependencies come from pinned Vact and Valle revisions on GitLab. To build from local checkouts, see [Building](docs/components/vact.md#building).

```
cargo fmt --all -- --check
cargo check --workspace
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
```
