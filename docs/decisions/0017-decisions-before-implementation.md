# 0017 — Decisions before implementation: how humans and agents contribute

- Status: **Proposed**. The direction was set by the human lead on 2026-12-22: contributors, human or AI, should work through ADRs and invariants, not straight to implementation, most of the time. The details below were written by a development agent and await review.
- Date: 2026-12-22
- Decided by: pending

## Context

Grundyoke is developed by one human lead with several AI development agents (Claude, ChatGPT, Gemini and others), and is meant to attract outside contributors later.

The lead's experience so far:

- Work that starts from a decision record (problem, options, trade-offs, a trail of reasoning) goes smoothly, whoever the collaborator is.
- Work that starts from implementation produces code the lead then has to reverse-engineer. That is the failure invariant 18 exists to prevent, and it is how Valle reached 84K lines with no seams a newcomer could work against.

Invariant 19 already requires significant decisions to be documented. It does not say *when*. In practice records have sometimes been written after the code. This record makes the order explicit and applies it to every contributor equally.

It also serves a goal of the project: a decision trail is the most useful thing a peer can engage with. Most people who might contribute can argue about a design in an afternoon. Few can safely change the runtime in one.

## Decision

1. **Architectural change starts as a decision record.** A change that does any of the following needs an ADR, at least **Proposed**, before implementation begins:
   - adds, removes, renames or merges a crate, component kind, service, or external dependency on another repository;
   - changes a contract (`capability`, the `sact` crate's tool semantics, MCP tool shapes, the grundy-sim trace schema, release formats);
   - changes who owns a piece of durable state;
   - changes or adds a dependency edge in ARCHITECTURE.md §4;
   - adds an operational boundary (a process, network hop, or service);
   - changes how policies, recipes, or temperaments are evaluated or enforced;
   - changes or adds an invariant.
2. **Invariants change only through an ADR.** The ADR states the old text, the new text, and why. An invariant edit without one is reverted.
3. **Small work goes straight to implementation**, citing the decisions it implements: bug fixes, tests, documentation, refactors inside one crate that keep its contracts, and slices already described by an accepted or directed ADR.
4. **The same rule applies to every contributor.** Human lead, outside humans, and AI agents all follow it. An AI agent asked to implement something that crosses the threshold first writes or updates a Proposed ADR and stops for review, unless the lead explicitly directs otherwise for that change.
5. **Only the human lead accepts.** Anyone may write **Proposed** records (unchanged from the decisions README). Disagreement is written into the record as an alternative or a review note, not settled in code.
6. **Drift found during implementation goes back to the record.** If implementation shows a decision was wrong or incomplete, the implementer stops, writes a superseding or amending Proposed ADR, and continues once the lead has reviewed it.
7. **Where it is written down:**
   - Invariant 24 in INVARIANTS.md (the binding rule).
   - CONTRIBUTING.md (how to propose, for humans and agents).
   - A "Decisions first" section in AGENTS.md (what agents must do).

## Alternatives considered

- **ADR for every change.** Too much friction. It would push contributors away and make records noise. Rejected in favour of the threshold in decision 1.
- **ADRs written after implementation, as documentation.** This is the current practice in places. It records outcomes but loses the options and the reasoning, and it lets code decide architecture by default.
- **Separate rules for humans and AI agents.** Rejected. The point is a shared process, and agents produce code faster than anyone can review it, which makes the rule more important for them, not less.
- **Design discussions in issues or chat.** Useful for exploring, but not authoritative (AGENTS.md: "Conversation history is not authoritative project state"). The conclusion has to land in a record.

## Consequences

**Easier**
- Contributors can engage at the level of design without learning the whole runtime first.
- The lead reviews reasoning before code exists, when changing course is cheap.
- Records are written while the options are still fresh.
- Different AI agents work from the same written context, not from separate conversations.

**Harder**
- Architectural work is slower to start. Intended: the cost is paid once, in writing, instead of repeatedly in rework.
- Judging the threshold takes judgment. When unsure, write a short Proposed ADR. A short record is cheap.

**Follow-up**
- Existing records whose status still reads "awaits review" (0002, 0003, 0005, 0007 to 0015) should be accepted, amended or rejected, so "Proposed" keeps meaning something.
