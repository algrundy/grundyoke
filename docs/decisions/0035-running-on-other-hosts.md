# 0035 — Running Grundyoke on other hosts, including rented cloud machines

- Status: **Proposed**
- Date: 2026-12-29
- Decided by: pending
- Subsystems: `run-grundyoke.py`, `scripts/`, `serve` deployment, runbooks
- Invariants: 13, 16, 20, 23, 25
- Builds on: [0014](0039-desktop-and-remote-execution.md), [0024](../plans/backlog/0023-smackstation-power-policy.md), [0025](../plans/backlog/0023-smackstation-power-policy.md)

## Context

The lead wants other people to run Grundyoke in a cloud, and expects to run simulations there. Today the setup assumes one machine: `scripts/smackstation.py` fixes the user, address, wake MACs and model; the unit file fixes the checkout path, state path, port and model. `scripts/push-smackstation.sh` already takes the user and host from the environment.

## Decisions needed

| # | Question | Options | Recommended | Choice |
|---|---|---|---|---|
| D1 | How does a client reach a server? | SSH tunnel to loopback; public TLS with accounts; a private network such as a VPN plus the tunnel | Keep loopback and SSH. Nothing listens publicly. | pending |
| D2 | Where is host configuration? | Flags; environment variables; one host file read by launcher, installer and push script | One file, with today's values as the Smackstation example (25). | pending |
| D3 | How is a new host set up? | Written steps; an idempotent shell script; containers or infrastructure tooling | A script over plain Linux with systemd, run over SSH. No provider-specific code. | pending |
| D4 | Where does inference run? | Ollama on the same host; a separate model endpoint | Same host by default, endpoint configurable as `OPENAI_BASE_URL` is now. | pending |
| D5 | How do simulations run concurrently? | One state copy per experiment; several writers on one state | State copies. One writer per state stays ([0008](0038-datasets-queries-and-results.md), 0018). | pending |
| D6 | What about cost and data? | — | Host stops itself when idle (outside Grundyoke, as 0025); state is backed up before updates; state is deleted only by the operator. | pending |
| D7 | Who else may use a server? | One operator per server; shared | One operator. Sharing needs identity and its own record. | pending |

## Slices, once decided

1. Host file, read by the launcher and push script.
2. Bootstrap script, tried on a fresh Linux VM.
3. A GPU cloud host, with the model, window and cost recorded.
4. Experiment state copies for simulations.

## Alternatives

Containers first: useful later, but GPU passthrough and state volumes add moving parts before one plain install has been proven elsewhere.

## Consequences

Setup stops depending on one person's machine. A rented host holds source data and a bearer token, so the runbook must cover disk handling and teardown. Not verified on any cloud provider.
