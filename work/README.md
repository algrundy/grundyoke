# Work coordination

Lightweight, durable coordination between humans and development agents. This is plain files, not a framework. Another agent or human must be able to pick up any work item here without access to the conversation that produced it.

| Directory | Contents |
|---|---|
| `active/` | Work in progress: objective, scope, owner, and current status. |
| `backlog/` | Proposed and outstanding work. |
| `completed/` | Finished work and its verification record. |

## Conventions

- One Markdown file per work item: `NNNN-short-title.md`.
- Move the file between directories as its state changes (`git mv` keeps the history).
- Before starting work, check `active/` for overlapping scope or shared contracts.
- A work item should state:
  - **Objective** and **scope**, including what is explicitly out of scope.
  - **Owner** (human or agent) and **status**.
  - **Affected crates, contracts, and documents.**
  - **Progress, blockers, and decisions**, linking to `docs/decisions/` where relevant.
  - On completion: **what was verified, how, and what remains unverified.**
