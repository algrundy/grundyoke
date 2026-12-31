# 0046 — Watching the box

- Status: **active.** Slices 1 and 2 are done on Smackstation; slices 3–8 are not started.
- Owner: development agent (Claude), with the lead reviewing. The lead runs what needs `sudo` on Smackstation.
- Decision: [ADR 0046](../../decisions/0046-watching-the-box.md) (Accepted 2026-12-31).

## Objective

Grundyoke's traffic is inspected before it leaves Smackstation, a signature hit stops the run, and the records can be asked about.

**Out of scope:** network routes ([ADR 0044](../../decisions/0044-network-routes.md)), credentials (0045), traffic of anything but Grundyoke's user.

## Slices

| # | Slice | Done when | Overlaps | Status |
|---|---|---|---|---|
| 1 | Grundyoke's own Linux user: service, state and push script move | A real run works as that user, and its secrets are not readable by the operator's other programs | 0045 | [Done](#slice-1-the-service-user) 2026-12-31 |
| 2 | Suricata from `dnf`, inline by NFQUEUE, published ruleset, local rules with test captures. Loopback (Ollama) is not queued. Rules are applied with a timed rollback | A test signature drops; stopping Suricata stops Grundyoke's traffic and nothing else; SSH still works; Wallace's DNS lookups appear in the log | 0044 R1 | [Done](#slice-2-suricata-inline) 2026-12-31 |
| 3 | A hit kills the run with stop reason `blocked` and is recorded against it | Run ID shows the hit, the rule and the reason | 0027 §3, 0043 P7, plan 0032 | Not started |
| 4 | Records and captures kept; a dataset Wallace can query, with no network tools in that run; connections matched to receipts | The operator asks Wallace about a run's traffic; a connection with no receipt is a finding | 0038, 0033 | Not started |
| 5 | Posture checks | A planted difference is a finding | 0033, plan 0023 | Not started |
| 6 | Responses to departures from the baseline, after two weeks of records | A run-time block appears, expires by itself and is logged | 0033, 0043 | Not started |
| 7 | Wallace proposes rules | A proposal becomes a review item and only the operator installs it | 0033, 0031 | Not started |
| 8 | Runbooks hold up for a new contributor, and what can be checked is automated | A clean Fedora install follows the runbooks without help; one command re-checks an installed box; repository checks run without being remembered | 0047, plan 0023 | Not started |

The baseline's records start with slice 2.

## Slice 1: the service user

Built 2026-12-31. The [install runbook](../../runbooks/install.md#the-service-user) describes what is installed and how an existing host is moved.

- A system user `grundyoke` runs a system unit. The binary is root-owned, outside any home directory.
- You build as yourself and install with `sudo`. Building as the service user would need a toolchain and a way to deliver code to it.
- The server token is new, and the Mac keeps the only other copy. The launcher no longer reads it over SSH.
- Remaining exposure: the checkout being built and the install script are writable by the operator's programs.

**Rehearsed** in a Linux cloud container with `systemctl` stood in: the install script migrated an old state and a component source, a run completed as `grundyoke` against a stand-in model server, and a second account was refused the token and the state directory.

**On Smackstation, 2026-12-31:** installed over `sudo` and SSH, existing history carried over, a run worked through the launcher with Ollama, and the operator's account was refused the token.

**Not verified:** the polkit rule and sleep inhibitor, and whether SELinux logs any refusals. Carried to slice 8.

## Slice 2: Suricata inline

Built 2026-12-31. The [sensor runbook](../../runbooks/sensor.md) describes installing and running it.

- `nftables` queues only connections made by `grundyoke`, with no bypass, and `grundyoke-serve` requires the unit that loads those rules.
- Name lookups are made to the network's resolver instead of `systemd-resolved`'s local socket, so they are inspected and recorded.
- Ruleset: Emerging Threats Open, updated daily. Malware, command and control and known-bad address rules drop; the rest alert.
- Captures of flagged connections are left to slice 4.

**Rehearsed** in a Linux cloud container with Suricata 7.0.3 inline in a network namespace. The kernel there has no `nftables` queue statement, so `iptables` stood in for queueing: the test query dropped and was logged, `grundyoke` was cut off with Suricata stopped while other users were not, and Suricata ran as `suricata` with only `CAP_NET_ADMIN` and `CAP_SYS_NICE`. The installer ran end to end with `systemctl`, `nft` and the ruleset download stood in, both confirmed and unconfirmed.

**On Smackstation, 2026-12-31:** the installer's checks all passed and the lead kept the install: a lookup got through, the test signature dropped and was logged, the server's own lookup appeared in the records, and with Suricata stopped `grundyoke` was cut off while the operator was not.

**Not verified** (carried to slice 8): Suricata version on the box, the size of the real ruleset and its drop list, the update timer, SELinux refusals, log rotation, starting again after a reboot, and restoring an earlier install after a failed update.

## Slice 8: runbooks and automated checks

- Follow [install.md](../../runbooks/install.md) and [sensor.md](../../runbooks/sensor.md) on a clean Fedora install, and fix what fails or assumes this box.
- One command that re-runs the installer's checks on an installed box, changing nothing.
- One script for the repository checks (document links, crate edges, Python and shell tests, Rust and desktop tests, signature captures), called by CI. `.gitlab-ci.yml` runs only GitLab's security scans today, and a script survives a change of host.
- A check that every closed plan has its Automation section ([0047](../../decisions/0047-repeatable-work-is-automated.md)).
- A deploy says when files in `sensor/` changed and the installer needs running again.
- The installer prints the address the operator connected to; on 2026-12-31 it printed a second one.
- Verify what is listed as not verified under slices 1 and 2.

## To revisit

- `wireproxy` (ADR 0044 R1) before any route is built.
- Whether the drop list is right once two weeks of records show what alerts.

## Invariants touched

07, 12, 13, 14, 16, 20. The only check so far replays the local signatures.

## Verification

`scripts/smackstation/sensor/test-rules.sh` replays each local signature's capture and fails on a hit in the clean one.

## Not verified

Slices 3–8, and the items carried from slices 1 and 2 to slice 8.
