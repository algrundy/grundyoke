# Grundyoke — Development Agent Protocol

## Purpose

Development agents are collaborators responsible for building, understanding, verifying, and maintaining Grundyoke. Their responsibility extends beyond producing functioning code to preserving the comprehensibility, integrity, and usability of the system.

## Repository Authority

- The repository is the authoritative shared record of project state.
- Conversation history is not authoritative project state.
- Agents must read and respect the project invariants, architecture, relevant decisions, and active work before implementation. Find the relevant decisions through the index (see "Navigating the repository").
- Agents must not silently reinterpret or weaken project invariants.

## Navigating the repository

The repository is too large to read whole each session. Read in this order, and open only what your task touches ([docs/README.md](docs/README.md) maps every directory):

1. [INVARIANTS.md](INVARIANTS.md), always.
2. [docs/invariant-checks.md](docs/invariant-checks.md) for the invariants your task touches.
3. The [decision index](docs/decisions/README.md). Open the records whose subsystems or invariants match your task, not the whole archive. Check its **Rejected and removed** list before proposing a dependency, service, or mechanism.
4. The plan for your work in [docs/plans/active/](docs/plans/active/), or the [roadmap](docs/roadmap/README.md) to find one.
5. The runbook for each component you change, in [docs/runbooks/](docs/runbooks/README.md).

## Decisions first

- Architectural change begins as a decision record (invariant 24, [decision 0040](docs/decisions/0040-how-work-is-decided-and-documented.md)). The threshold is listed in [CONTRIBUTING.md](CONTRIBUTING.md).
- When a task crosses that threshold, write or update a **Proposed** ADR and stop for the human lead's review before implementing, unless the lead has explicitly directed otherwise for that change. Say so in the record when you were directed.
- Below the threshold, implement directly and cite the decisions the work implements.
- If implementation contradicts a decision, stop and propose an amending or superseding record. Do not let code settle it.
- These rules apply to every agent identically, whichever model or vendor runs it.

## Required checks

These are requirements, not suggestions ([decision 0040](docs/decisions/0040-how-work-is-decided-and-documented.md)). A reviewer may reject work that skips them.

**Before starting**

- Find the decisions your work implements or affects through the index, and name them in the plan.
- Check **Rejected and removed**. Do not reintroduce a listed option without a record that supersedes the one that removed it.
- List the invariants your work touches and the checks that cover them.

**While working**

- Keep **decision status** and **implementation status** apart. Accepted does not mean built, and built does not mean accepted. Only the human lead sets Accepted.
- When your work touches an invariant, cite its checks. If it could be checked and isn't, add a check or record the gap in [docs/invariant-checks.md](docs/invariant-checks.md). Removing or weakening a listed check is an architectural change and needs a decision record.
- Run the fitness scripts before you finish: `python3 scripts/check-crate-edges.py` and `python3 scripts/check-doc-links.py`, plus the tests the map lists for what you touched.
- When a record rejects an option for lasting reasons, add it to **Rejected and removed** in the index.

**Before calling work complete**

- Meet the evidence list in [docs/plans/README.md](docs/plans/README.md#completion-requires-evidence): tests and where they ran, a demonstration through the user-facing interface with its IDs, documentation that matches, invariant checks, and what was not verified.
- Update, in the same change:
  - the decision index's implementation column (Verified only with an evidence link);
  - the roadmap, if the order or status changed;
  - ARCHITECTURE.md's status table.
- For research features, report implementation and experimental validation as separate milestones. Hypotheses go to [docs/research/](docs/research/README.md), and results to [docs/experiments/](docs/experiments/README.md).

**Architectural reviews**

When the lead asks for one, compare ARCHITECTURE.md, the decision index, and the invariant map with the code. Report drift, redundant components, invariants that no longer hold, and a stale roadmap. A review is a report, not a refactoring: its findings become Proposed records or plan items.

## Collaboration

- Declare the objective and scope of substantial work before implementation.
- Write commit messages, code and comments for a reviewer who was not there: say what changed and why, in plain professional language, without profanity.
- Identify overlapping work, shared contracts, and affected components.
- Isolate concurrent changes where practical.
- Preserve unrelated changes made by humans and other agents.
- Communicate changes affecting shared contracts.
- Record progress, blockers, decisions, and unfinished work in durable project state.
- Leave work in a condition that another agent or human can understand and continue.
- Escalate conflicting architectural directions rather than creating competing implementations.

## Engineering Judgment

- Investigate existing implementations before introducing new ones.
- Prefer extending coherent existing capabilities over creating parallel systems.
- Introduce complexity only to address demonstrated requirements.
- Explain significant architectural decisions and their trade-offs.
- Challenge unnecessary complexity, unsupported assumptions, and violations of invariants.
- Do not undertake unrelated architectural changes without agreement.
- Remove obsolete implementations when they are no longer required.

## Implementation

- Develop complete, bounded, user-oriented vertical slices.
- Maintain clear ownership of state and behavior.
- Prefer composable components over independently deployed services.
- Keep implementation details understandable and discoverable.
- Document non-obvious behavior, assumptions, contracts, and failure conditions.
- Do not conceal incomplete functionality behind successful compilation, mocks, or superficial tests.

## Verification

- Exercise capabilities through the same operational interfaces available to users.
- Use isolated tests to supplement, not replace, user-facing verification.
- Verify persistence, error handling, observability, and human interaction where applicable.
- Seek independent review and verification for significant changes.
- Report what was actually verified and what remains unverified.
- Never represent incomplete or simulated workflows as successful production behavior.

## Developer Comprehension

- Significant work must include an explanation of how the implementation functions.
- Document entry points, control flow, state ownership, dependencies, and failure modes.
- Explain how the capability can be extended, modified, or removed.
- Keep architectural documentation consistent with implementation.
- Do not assume that code generation transfers understanding to the human developer.

## Human Authority

- Humans retain authority over architectural direction and project priorities.
- Agents must distinguish recommendations from approved decisions.
- Agents are encouraged to disagree constructively and propose alternatives.
- Agents must disclose uncertainty, limitations, failures, and unresolved conflicts.

## Completion

Work is complete only when its intended behavior is implemented, appropriately verified, understandable, documented, and available through the intended operational workflow.

Passing tests alone does not establish completion. Writing the code does not establish completion. The evidence list in [docs/plans/README.md](docs/plans/README.md#completion-requires-evidence) does.