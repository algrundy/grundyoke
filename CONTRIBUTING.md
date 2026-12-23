# Contributing to Grundyoke

Grundyoke is built **decisions first**. Most contributions start as an argument about a design, written down, not as code. This applies the same way to the project lead, to outside contributors, and to AI development agents (Claude, ChatGPT, Gemini, or anything else). See [decision 0017](docs/decisions/0017-decisions-before-implementation.md) and invariant 24 in [INVARIANTS.md](INVARIANTS.md).

## Before you start

Read, in this order:

1. [INVARIANTS.md](INVARIANTS.md): the binding requirements. Where anything disagrees with them, they win.
2. [ARCHITECTURE.md](ARCHITECTURE.md): crates, boundaries, state ownership.
3. [docs/decisions/](docs/decisions/): why things are the way they are.
4. [work/](work/): what is active, in the backlog, or done.

## Does my change need a decision record?

**Yes, write an ADR first** if your change would:

- add, remove, rename or merge a crate, component kind, service, or dependency on another repository;
- change a contract: the `capability` crate, the `sact` crate's tool semantics, MCP tool shapes, the grundy-sim trace schema, or a release format;
- change who owns durable state;
- add or change a dependency edge in ARCHITECTURE.md §4;
- add a process, network hop, or service;
- change how policies, recipes or temperaments are evaluated or enforced;
- change or add an invariant.

**No, go straight to a merge request** for bug fixes, tests, documentation, refactors inside one crate that keep its contracts, and slices an existing ADR already describes. Say which decision your change implements.

When unsure, write a short Proposed ADR. It's cheap, and it's the easiest thing to review.

## How to propose a decision

1. Copy the template in [docs/decisions/README.md](docs/decisions/README.md) to `docs/decisions/NNNN-short-title.md`, using the next number.
2. Set **Status: Proposed** and **Decided by: pending**.
3. Write the context (the problem and the forces on it), the decision, the alternatives you considered and why you didn't choose them, and the consequences, including follow-up work.
4. Add a row to the index in the decisions README.
5. Open a merge request with only the record. No implementation yet.

Only the project lead marks a record **Accepted**. Disagreement belongs in the record, as an alternative or a review note.

## Changing an invariant

Invariants change only through an ADR that quotes the old text, gives the new text, and explains why. Edit INVARIANTS.md in the same merge request as that ADR.

## If you're an AI development agent

Follow [AGENTS.md](AGENTS.md). In short: if a task crosses the threshold above, write or update a Proposed ADR and stop for review before implementing, unless the lead has directed otherwise for that specific change. Report what you verified and what you didn't.

## When implementation contradicts a decision

Stop. Write a Proposed ADR that amends or supersedes the original, explaining what you found. Continue once it's been reviewed. Don't let the code quietly become the new decision.
