# 0040 — How work is decided and documented

- Status: **Accepted** by the lead on 2026-12-30. A consolidation: it restates rules already in force, plus the two marked **new**. The records it replaces are in the [archive](archive/README.md).
- Date: 2026-12-30
- Decided by: the human lead, 2026-12-30. A development agent wrote the text.
- Subsystems: `docs/`, AGENTS.md, CONTRIBUTING.md, `scripts/`
- Invariants: 17, 18, 19, 21, 22, 24
- Builds on / supersedes: replaces 0017 and 0021.

## Context
Two records split one process between deciding and documenting.

## Decision

### Decide before building
- A change needs a Proposed record first if it adds or removes a crate, component kind, service or repository dependency; changes a contract, state ownership, a dependency edge, an operational boundary, or policy, recipe or temperament enforcement; or changes an invariant.
- An invariant changes only through a record that states the old text, the new text and why.
- Fixes, tests, documentation and contract-keeping refactors go straight to implementation and cite their records.
- Humans and agents follow the same rule. An agent stops after proposing unless the lead directs otherwise. Only the lead accepts.
- If implementation shows a record was wrong, stop and amend it.

### Documentation
- Records are in `docs/decisions/`, work items in `docs/plans/`, sequencing in `docs/roadmap/`, methods in `docs/research/`, results in `docs/experiments/`, procedures in `docs/runbooks/`.
- The index keeps one row per record, with decision status and implementation status apart: Not started, Partial, Implemented, or Verified with an evidence link.
- `docs/invariant-checks.md` maps each invariant to its checks. Removing or weakening a check needs a record.
- Work is complete with passing tests, a demonstration through the user's interface, matching documents, its invariant checks, and a list of what was not verified.
- The lead may ask for a review of drift. It reports; it does not refactor.

### Keeping the set small
- **New:** records and plans are numbered separately. Write "ADR 0023" or "plan 0023" when the number alone could mean either.
- **New:** a record that is fully replaced moves to the archive, verbatim apart from link paths, and keeps its number. Numbers are never reused.

## Alternatives
Rejected options are in the [index](README.md#rejected-and-removed).

## Consequences
The archive is history, not guidance. Cite a replaced record's successor; link into the archive only for history.
