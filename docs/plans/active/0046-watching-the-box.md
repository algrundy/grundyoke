# 0046 — Watching the box

- Status: **active.** Slice 1 is written and rehearsed, not yet run on Smackstation.
- Owner: development agent (Claude), with the lead reviewing. The lead runs what needs `sudo` on Smackstation.
- Decision: [ADR 0046](../../decisions/0046-watching-the-box.md) (Accepted 2026-12-31).

## Objective

Grundyoke's traffic is inspected before it leaves Smackstation, a signature hit stops the run, and the records can be asked about.

**Out of scope:** network routes ([ADR 0044](../../decisions/0044-network-routes.md)), credentials (0045), traffic of anything but Grundyoke's user.

## Slices

| # | Slice | Done when | Overlaps | Status |
|---|---|---|---|---|
| 1 | Grundyoke's own Linux user: service, state and push script move | A real run works as that user, and its secrets are not readable by the operator's other programs | 0045 | [Written](#slice-1-the-service-user), not yet run on Smackstation |
| 2 | Suricata from `dnf`, inline by NFQUEUE, published ruleset, local rules with test captures. Loopback (Ollama) is not queued. Rules are applied with a timed rollback | A test signature drops; stopping Suricata stops Grundyoke's traffic and nothing else; SSH still works; Wallace's DNS lookups appear in the log | 0044 R1 | Not started |
| 3 | A hit kills the run with stop reason `blocked` and is recorded against it | Run ID shows the hit, the rule and the reason | 0027 §3, 0043 P7, plan 0032 | Not started |
| 4 | Records and captures kept; a dataset Wallace can query, with no network tools in that run; connections matched to receipts | The operator asks Wallace about a run's traffic; a connection with no receipt is a finding | 0038, 0033 | Not started |
| 5 | Posture checks | A planted difference is a finding | 0033, plan 0023 | Not started |
| 6 | Responses to departures from the baseline, after two weeks of records | A run-time block appears, expires by itself and is logged | 0033, 0043 | Not started |
| 7 | Wallace proposes rules | A proposal becomes a review item and only the operator installs it | 0033, 0031 | Not started |

The baseline's records start with slice 2.

## Slice 1: the service user

Built 2026-12-31. The [install runbook](../../runbooks/install.md#the-service-user) describes what is installed and how an existing host is moved.

- A system user `grundyoke` runs a system unit. The binary is root-owned, outside any home directory.
- You build as yourself and install with `sudo`. Building as the service user would need a toolchain and a way to deliver code to it.
- The server token is new, and the Mac keeps the only other copy. The launcher no longer reads it over SSH.
- Remaining exposure: the checkout being built and the install script are writable by the operator's programs.

**Rehearsed** in a Linux cloud container with `systemctl` stood in: the install script migrated an old state and a component source, a run completed as `grundyoke` against a stand-in model server, and a second account was refused the token and the state directory.

**Not verified:** systemd and its sandboxing options, SELinux, the polkit rule and sleep inhibitor, `sudo` over SSH, the launcher against the real host, Ollama.

## To revisit

- `wireproxy` (ADR 0044 R1) before any route is built.
- Which published ruleset, and how often it updates.

## Invariants touched

07, 12, 13, 14, 16, 20. No check exists yet.

## Verification

None yet.

## Not verified

Slices 2–7, and slice 1 on the real host. Whether Fedora's Suricata package handles this setup is checked in slice 2.
