# 0033 — Review inbox, operator alerts and remote access

- Status: Proposed
- Date: 2026-12-29
- Decided by: pending. The lead asked for a place where Wallace's results wait for a human, alerts by email, and access away from home, and directed that email comes after Grundyoke and Wallace are hardened. A development agent wrote the details.
- Subsystems: `cpm`, desktop, `serve`, a new notifier, Smackstation operations
- Invariants: to be confirmed against INVARIANTS.md before acceptance
- Builds on: [0014](0039-desktop-and-remote-execution.md), [0024](../plans/backlog/0023-smackstation-power-policy.md), [0025](../plans/backlog/0023-smackstation-power-policy.md), [0031](0031-wallace-defines-schemas.md)

## Context

Wallace is expected to work with less supervision. A person returning needs to see what is waiting: proposals, data finds, actions he wants to take, and refusals. [0031](0031-wallace-defines-schemas.md) §3 already defines review items for rejected table proposals.

Wallace reads data from outside sources. Text in that data can try to steer him, so any channel that carries his words out of the system can carry data out too.

## Decision

Proposed:

1. **One review inbox.** Items are CPM records with a kind, the run and attempt behind them, and a state: open, resolved or dismissed with a reason. Review items from 0031 are one kind. Closing never deletes.
2. **Staged, not applied.** An item that asks for an action changes nothing until the operator approves it. Policy still decides whether the action may run.
3. **Alerts carry no model text.** A notifier outside Wallace sends one fixed operator address a count, item IDs and kinds. It takes no address, subject or body from a model, and Wallace has no send capability.
4. **Remote access over a private network** such as Tailscale, with `serve` staying on loopback. No public port.
5. **One-off budget exceptions** (lead, 2026-12-30; [0034](0034-gaps-found-dogfooding.md) D1). When Wallace's unattended budget stops him, the request becomes a review item. The operator can remotely grant that one request. The grant covers nothing else, is recorded, and is marked in diagnostics, where the count shows what Wallace finds useful. An alert still carries no model text, and a reply to it grants nothing: the grant is made in Grundyoke.

## Order

The inbox, after current policy gaps are closed. Email and remote access after hardening.

## Where this shows up elsewhere

| Record | Piece | What it means here |
|---|---|---|
| [0046](0046-watching-the-box.md) (Accepted) | Findings, proposed rules and quarantine | They are review items. Alerts carry no traffic strings either, because the far end chooses them |
| [0043](0043-polite-outbound-requests.md) (Proposed) | A run stopped by a refusal | A candidate item kind |
| [0027](0027-step-transitions-evidence-authorization-stop.md) (Proposed) | `held` and `blocked` stop reasons | What the operator returns to |

## Alternatives

- **Wallace writes and sends the email.** More useful reading, and an exfiltration path steered by source data.
- **Text messages.** Another provider and cost for less room. Email was preferred by the lead.
- **Expose `serve` to the internet.** Puts a bearer token as the only barrier in front of the runtime.

## Consequences

- An alert says that something waits, not what. Reading it needs access to Grundyoke.
- A suspended Smackstation ([0025](../plans/backlog/0023-smackstation-power-policy.md)) cannot be reached from outside without something awake on the home network to wake it.
- The notifier needs a mail credential, kept outside Wallace's reach.
- Open: which hardening work must be finished first.
