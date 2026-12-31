# 0047 — Repeatable work is automated

- Status: **Accepted** by the lead on 2026-12-31.
- Date: 2026-12-31
- Decided by: the human lead, who asked for an invariant requiring that what can be automated is automated, documented and noted on the record it belongs to, without automation blocking the work. A development agent wrote the text.
- Subsystems: `INVARIANTS.md`, plan records, runbooks, repository checks
- Invariants: adds 28; bounded by 10, 13 and 16
- Builds on: [0040](0040-how-work-is-decided-and-documented.md)

## Context

Installing, deploying and checking Grundyoke depend on steps someone has to remember. The lead works alone, expects contributors later, and will have to show how the system is run. A step that lives in memory gets skipped.

## Decision

`INVARIANTS.md` gains this invariant. There is no earlier text.

> ### 28 — Repeatable work is automated.
>
> A process that a decision or plan introduces, and that will be repeated, is automated where automation is a good choice, which is the usual case. The record of the work says how to run the automation, or why the process stays manual.
>
> Automation is a good choice when the process repeats, a program can tell whether it worked, and doing it by hand invites mistakes or forgetting. It is a poor choice when the point of the step is a person's judgment or consent, when the step is so rare that keeping the automation working costs more than doing it, or when it would give a program authority that belongs to the human (13).
>
> Automation does not block the work: a slice may ship with a step still manual if the plan names the step and says when it will be automated, or why it will not be. An automated check fails visibly, and one that did not run is not a pass (16). A person can still carry out any automated step by hand (10).

A plan is closed with an **Automation** section: what is automated and how to run it, what stays manual and why, and what is still to be automated. Accepted decision records are not rewritten, so this lives in the plan. It applies to plans closed from now on, and to earlier ones when they are next worked on.

## Alternatives

- **Require automation before a slice counts as done.** Stricter, and it would hold working slices behind tooling.
- **Leave it as a habit.** Costs nothing to adopt, and the steps most likely to be forgotten stay manual.

## Consequences

Plans carry a little more writing. Some effort goes to keeping automation working. No check yet finds a closed plan without its Automation section; [plan 0046](../plans/active/0046-watching-the-box.md) slice 8 adds one.
