# 0021 — Documentation structure, a navigable decision index, executable invariant checks, and completion evidence

- Status: **Proposed**. The human lead directed implementation on 2026-12-23: "We ought implement these decisions and do doc house keeping." The lead also set the scope:
  - make the agent checks in AGENTS.md requirements, especially implementation status and invariant checks;
  - reorganize `docs/`, but leave `docs/decisions/` and ARCHITECTURE.md in place;
  - move `work/` into `docs/plans/`.

  The details below were written by a development agent from a list of recommendations the lead brought in, and they await review.
- Date: 2026-12-23
- Decided by: pending (direction and scope: human lead)
- Subsystems: repository documentation, AGENTS.md, CONTRIBUTING.md, `scripts/`.
- Invariants: 17, 18, 19, 21, 22, 24.
- Builds on [0017](0017-decisions-before-implementation.md) (decisions before implementation) and [0001](../0001-repository-structure-and-crate-boundaries.md) (repository structure).

## Context

There are 20 decision records, and the number grows by several a week. An agent cannot read all of them each session. AGENTS.md says to "read and respect … relevant decisions", but nothing says how to find the relevant ones. The index listed only a number, a title, and a status.

That status mixed two separate questions. For example, 0002 said "Implemented, not yet accepted", and 0006 said "Implemented". Whether a decision is approved and whether it is built are different facts. Each changes on its own schedule.

The invariants are prose. Some are already enforced by tests. Invariant 12 is enforced by append-only triggers and their tests, and invariant 16 by the `serve` cancellation tests. Nothing lists which invariants have checks, so a weakened check would go unnoticed.

Rejected alternatives are recorded per decision, but they cannot be searched as a set. A future agent proposing Valle or an external service again has to know which record to open.

Finally, documents of different kinds sit side by side. `docs/` held decisions, component runbooks, and two loose runbooks. Work items lived in `work/` at the root. Research hypotheses and experimental results (such as 0010's model comparisons) had no home and were buried in work items.

## Decision

### 1. Documentation layout

| Path | Holds |
|---|---|
| `INVARIANTS.md`, `ARCHITECTURE.md`, `AGENTS.md`, `CONTRIBUTING.md` | Unchanged in place. |
| `docs/decisions/` | Architectural reasoning: one record per decision, with the index in its README. Kept at its current path, which invariant 24, 0017, and CONTRIBUTING name. |
| `docs/plans/` | Work items: `active/`, `backlog/`, `completed/`. Moved from `work/`. |
| `docs/roadmap/` | Implementation sequencing across work items: what comes next and why. |
| `docs/research/` | Hypotheses and methodology, written before an experiment runs. |
| `docs/experiments/` | Empirical results: what was run, on which state and model, and what was observed. |
| `docs/runbooks/` | Operational procedures. Component runbooks move to `docs/runbooks/components/`, alongside the desktop, remote, and workflow runbooks. |
| `docs/invariant-checks.md` | The map from each invariant to the checks that enforce it. |
| `docs/assets/` | Unchanged. |

`docs/README.md` describes the layout. Every link was rewritten, and `scripts/check-doc-links.py` keeps them valid.

### 2. A navigable decision index

The index in `docs/decisions/README.md` gives one row per record with these columns:

- number and title;
- decision status;
- implementation status;
- subsystems affected;
- invariants it applies;
- the records it builds on or supersedes;
- a one-sentence summary.

An agent reads the index first and opens only the records whose subsystems or invariants its task touches.

The README also keeps a list of **rejected and removed options**. For each option, it names the record that rejected it, so a removed dependency is not proposed again without that record being superseded.

### 3. Implementation status is tracked separately from decision status

- **Decision status:** Proposed, Accepted, Superseded by NNNN, or Rejected. Only the lead sets Accepted.
- **Implementation status:**
  - **Not started.**
  - **Partial**: some slices are built.
  - **Implemented**: built and tested, but not demonstrated through the user-facing path, or not recorded.
  - **Verified**: demonstrated through the user-facing path, with the evidence in a plan or experiment record that the index links.

  An agent updates the implementation status as part of the work that changes it, and never marks Verified without that link.
- **Research work is staged.** A research feature has two separate milestones, implementation and experimental validation. A temperament can be Implemented while its experiment is still unrun.

### 4. Invariants have checks, and the map is kept

`docs/invariant-checks.md` lists every invariant with:

- **Checks:** the tests or scripts that would fail if the invariant were violated.
- **Coverage:** Checked, Partial, Review only (cannot be mechanized, so it is checked in review), or Gap.

Rules:

- Work that touches an invariant cites its checks. Where an invariant could be checked and isn't, the work adds a check or records the gap.
- Removing or weakening a check is an architectural change and needs a decision record (CONTRIBUTING's threshold).

Two checks are added now as examples:

- `scripts/check-crate-edges.py` compares the real crate graph with ARCHITECTURE.md §4 (invariant 22).
- `scripts/check-doc-links.py` keeps the documentation links valid.

### 5. Completion requires evidence

A plan item moves to `completed/`, and a decision to Verified, only when its record shows:

- the tests that cover it, and that they passed;
- a demonstration through the operational interface a user would use;
- documentation that matches the implementation;
- the invariant checks it touched;
- what was not verified.

Writing the code is not completion. This restates AGENTS.md's "Completion" section as a checklist that an agent must satisfy and a reviewer can check.

### 6. Periodic architectural review

From time to time, the lead can ask an agent for a **review task**: compare ARCHITECTURE.md, the decision index, and the invariant map with the code. The review reports drift, redundant components, and stale roadmap entries. It is a report, not a refactoring. Its findings become decision records or plan items. The lead chooses when; nothing is scheduled.

## Alternatives

- **Rename `docs/decisions/` to `docs/adrs/`.** Offered to the lead and not chosen. The name appears in invariant 24, 0017, CONTRIBUTING, and in merge-request links outside the repository.
- **Keep `work/` at the root.** Not chosen by the lead. Plans are documentation, and one tree under `docs/` is easier to navigate.
- **Track implementation status in each decision's header.** This would duplicate the index, and the two would drift. The index is the single place. A record's header may still describe its slices in prose.
- **Make every invariant executable before adopting the map.** Some cannot be mechanized, for example 18 (the developer understands the system) and 10 (humans are first-class). A map that labels these "review only" is honest. Requiring everything to be executable first would leave no map.
- **Write invariant checks as a new test crate now.** That is premature. Existing tests already cover several invariants, and the map points at them. A dedicated suite can come when a gap justifies it (invariant 20).
- **Schedule periodic reviews automatically.** The lead said the architecture is not the current concern. Reviews are requested, not scheduled.

## Consequences

- An agent's first reads are AGENTS.md, the decision index, and the invariant map, not the whole archive.
- **Index statuses for older records.** The implementation statuses for records written before today were set by this agent from ARCHITECTURE.md §11 and the plan records. The lead should confirm them.
- **Missing alternatives.** 0006 records no alternatives, so the reasons Postgres, ClickHouse, or plain SQLite were not chosen for analytical storage are not written down. It is listed as a gap for the lead.
- Every invariant marked Gap is a candidate check for later work.
- Links outside the repository to `work/…` or `docs/components/…` break. Inside the repository, all links were rewritten and checked.
- **INVARIANTS.md formatting.** Section II's heading lacked its Markdown `##`, so invariants 04–08 and 25 displayed under section I. The heading markup was fixed. No invariant text changed.
