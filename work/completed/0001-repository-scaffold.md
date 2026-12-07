# 0001 — Initial repository scaffold

- Status: **Completed** (scaffold only; awaiting human review)
- Owner: development agent (Claude Code), on instruction from the human lead
- Date: 2026-12-06
- Decision record: [docs/decisions/0001](../../docs/decisions/0001-repository-structure-and-crate-boundaries.md)

## Objective

Set up a minimal, compilable, functionally empty Rust workspace with the agreed repository structure, crate boundaries, and documentation conventions.

## Scope

In scope: the directory structure, the Cargo workspace with seven crates, crate-level documentation, `ARCHITECTURE.md` (draft), directory READMEs, and the decision record 0001.

Explicitly out of scope: any implementation of CPM, Sact (including porting from Valle), Wasmtime or another WASM runtime, Starlark, MCP, Wallace, storage, the UI, CI changes, or infrastructure.

## Preserved without modification

- `AGENTS.md`.
- `INVARIANTS.md`, which had uncommitted human edits at the start of this work. Left exactly as found.
- `.gitlab-ci.yml` (SAST and secret detection only).

`README.md` contained only the default GitLab template and was replaced.

## Verification (2026-12-06, rustc/cargo 1.100.0)

| Command | Result |
|---|---|
| `cargo fmt --all -- --check` | Pass (exit 0) |
| `cargo check --workspace` | Pass. All 7 crates compile. |
| `cargo test --workspace` | Pass. 0 tests in 7 unit-test targets and 6 doc-test targets. **There are no tests because there is no behavior.** |
| `cargo clippy --workspace --all-targets -- -D warnings` | Pass (exit 0) |
| `RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps` | Pass (an extra check) |
| `cargo run -p codiak` | Exits 0 with no output. As intended, the binary does nothing. |
| `cargo metadata` | All crates edition 2024. `codiak` is `bin`, the rest are `lib`. No dependencies of any kind. |

Not verified: anything user-facing. No user-facing behavior exists.

## Pre-existing issues observed (not fixed; outside scope)

These are in `INVARIANTS.md`, which is human-authored and was being edited at the time:

- Heading numbers `### 4` (under IV) and `### 2` (under V) appear to be meant as `14` and `22`.
- `II. Components and execution` has no heading marker and runs into invariant 03's paragraph.
- `### Recipe persistence.` puts the heading and its first sentence on one line. The invariants that follow ("Policy persistence" through "Procedural knowledge") are plain paragraphs with no headings or numbers.
- Some inline author commentary ("This is something I would absolutely preserve from Valle…", "These might be the most consequential invariants…") is mixed in with binding text.
- The new sections are unnumbered, so other documents can only refer to them by title.
- No trailing newline.

## Follow-up and open questions

- Architectural open questions: [ARCHITECTURE.md §10](../../ARCHITECTURE.md#10-open-questions-unresolved-require-human-decision).
- The Sact review from Valle is planned as a separate task. It has not been added to the backlog; that is for the human lead to prioritize.
- CI does not run the Rust verification commands. Adding a build job was out of scope.
- No license has been chosen.
