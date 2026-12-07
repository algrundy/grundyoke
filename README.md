# Codiak

Codiak is a component-oriented environment in which Wallace and human operators collaboratively pursue objectives, compose capabilities, retain knowledge, inspect evidence, and revise work.

## Status

**Scaffold only.** The repository is a Rust workspace that compiles but has no functionality. Nothing described in the architecture documentation is implemented yet.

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

Requires a Rust toolchain that supports edition 2024 (Rust 1.85 or later).

```
cargo fmt --all -- --check
cargo check --workspace
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
```
