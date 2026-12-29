# 0036 — Contributor setup, and stating what a piece of work needs

- Status: **Proposed**
- Date: 2026-12-29
- Decided by: pending
- Subsystems: `docs/`, plan conventions
- Invariants: 18, 19, 24
- Builds on: [0017](0017-decisions-before-implementation.md), [0021](0021-documentation-structure-and-completion-evidence.md)

## Context

[Install](../runbooks/install.md) describes one Mac and one Linux box. Someone picking up a record cannot tell what hardware, model or reading it takes to finish it. Writing setup docs needs no record; adding a required section to plans does.

As a rough size: INVARIANTS, AGENTS, ARCHITECTURE, CONTRIBUTING, the decision index and 0018 total about 100 KB, near 25,000 tokens by characters / 4, before any code.

## Decisions needed

| # | Question | Recommended | Choice |
|---|---|---|---|
| D1 | What should each active plan say? | A short **What you need** section: records and crates to read with their rough size, the host, and the model tag and window used to demonstrate it. | pending |
| D2 | Name coding assistants or model products? | No. They change quickly. State the reading size and the tasks. A dated note of what was actually used is fine. | pending |
| D3 | Which setups get documented? | Three: tests only (no GPU), local model on one machine, and client plus server. Cloud follows [0035](0035-running-on-other-hosts.md). | pending |

## Work, once decided

- A contributor setup page with the three setups, each tried from a clean checkout.
- The section added to the plans README and to active plans.

## Alternatives

- **One large setup document.** Harder to keep true than three short paths.
- **No estimate.** A newcomer finds out by failing.

## Consequences

Plans carry one more section that can go stale; it is checked when the plan's verification is recorded.
