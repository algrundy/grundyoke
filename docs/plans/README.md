# Plans (work items)

Lightweight, durable coordination between humans and development agents. This is plain files, not a framework. Another agent or human must be able to pick up any work item here without access to the conversation that produced it. (Moved from `work/` by [decision 0040](../decisions/0040-how-work-is-decided-and-documented.md).)

| Directory | Contents |
|---|---|
| `active/` | Work in progress: objective, scope, owner, and current status. |
| `backlog/` | Proposed and outstanding work. |
| `completed/` | Finished work and its verification record. |

Sequencing across plans lives in [../roadmap/](../roadmap/README.md). Experimental results that a plan produces belong in [../experiments/](../experiments/README.md), linked from the plan.

## Conventions

- One Markdown file per work item: `NNNN-short-title.md`.
- Move the file between directories as its state changes (`git mv` keeps the history).
- Before starting work, check `active/` for overlapping scope or shared contracts, and the [decision index](../decisions/README.md) for the records it implements.
- A work item should state:
  - **Objective** and **scope**, including what is explicitly out of scope.
  - **Owner** (human or agent) and **status**.
  - **Decision records** it implements, and **affected crates, contracts, and documents**.
  - **Invariants touched**, with their checks from [../invariant-checks.md](../invariant-checks.md).
  - **Progress, blockers, and decisions.**
  - **Verification**: what was verified, how, and what remains unverified.

## Completion requires evidence

A plan moves to `completed/`, and its decision's implementation status to **Verified**, only when its record shows all of the following. Writing the code is not completion.

1. **Tests**: which tests cover the change and that they passed, with where they ran.
2. **Demonstration** through the operational interface a user would use (CLI, `serve`, desktop, MCP), with the run, thread, view, or result IDs that show it.
3. **Documentation** that matches the implementation: the runbook, ARCHITECTURE's status table, and the decision index's implementation column.
4. **Invariant checks**: the checks it touched still pass; any new check is added to the map; gaps are recorded.
5. **Not verified**: an explicit list, even if empty.
6. **Automation** (invariant 28): what is automated and how to run it, what stays manual and why, and what is still to be automated.

For a research feature, implementation and experimental validation are separate milestones; the plan says which one it completes.
