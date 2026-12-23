# 0001 — Repository structure and initial crate boundaries

- Status: **Accepted** for the items under "Directed decisions". **Proposed** for the items under "Scaffold details".
- Date: 2026-12-06
- Decided by: the project's human lead, through the initial scaffold task. Scaffold details were chosen by the development agent and await review.

## Context

Codiak needs a starting structure that sets out responsibility boundaries before any implementation exists, so that later work extends a coherent design instead of producing parallel systems. Experience with Valle motivates clear ownership, explicit decisions, and minimal speculative infrastructure (invariants 19, 20, 22).

## Directed decisions

These were specified by the human lead in the scaffold task:

1. **A single repository.** Crates, components, optional services, recipes, policies, and the UI all live in this repository. There are no independent repositories or release pipelines for now.
2. **A Rust Cargo workspace**, edition 2024, with seven crates: `codiak` (binary, composition root), `cpm`, `sact`, `cruntime`, `crules`, `cmcp`, and `wallace` (libraries).
3. **Permitted dependency directions** as recorded in [ARCHITECTURE.md §4](../../ARCHITECTURE.md#4-dependency-boundaries). These are permissions, not dependencies to add in advance. Circular dependencies are prohibited.
4. **Component-first capabilities.** WASM components are the default. A service requires an operational justification.
5. **Starlark** is the initial language direction for recipes and policies. CPM owns execution and enforcement.
6. **MCP** is the agent-facing interface. Wallace uses the same operational interfaces as other agents.
7. **Restraint.** No infrastructure, runtime dependencies, frontend framework, or speculative abstractions until a bounded task justifies them.

## Scaffold details (proposed)

These were chosen by the development agent without explicit guidance:

- Workspace members are listed explicitly instead of with a `crates/*` glob, so that adding a crate is a visible change.
- Workspace version `0.0.0` and `publish = false`, to signal that nothing is released.
- No `license`, `authors`, `repository`, or `rust-version` metadata, because those decisions have not been made.
- No workspace lint configuration (for example `missing_docs` or `unsafe_code`), because that is a policy choice for a human.
- `Cargo.lock` is committed (the workspace produces a binary).
- `docs/plans/README.md` was added to document how the work directories are used.

## Alternatives considered

- **Separate repositories per component or service:** rejected for now by the human lead. It would add release coordination before any capability exists.
- **Independently deployed services per subsystem:** rejected by invariant 04. Logical boundaries do not imply deployment boundaries.
- **A single crate with modules:** not chosen. Separate crates let the compiler enforce the dependency direction, at little cost.

## Consequences

- Dependency boundaries are enforced by Cargo once edges exist. Until then they are enforced only by review against ARCHITECTURE.md.
- Several questions remain open (ARCHITECTURE.md §10), notably where Wallace's MCP client interface and durable memory live.
