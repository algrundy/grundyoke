# 0046 — Wallace watches the box; programs with no model act on it

- Status: **Accepted** by the lead on 2026-12-31. Active work: [plan 0046](../plans/active/0046-watching-the-box.md).
- Date: 2026-12-30
- Decided by: the human lead, 2026-12-31. On 2026-12-30 the lead asked for security procedures for Wallace on the server: watch its traffic, remedy, quarantine, later report malicious happenings, under policy set on the box. Not a honeypot, and not a substitute for secure practice. A development agent wrote the text.
- Subsystems: a new host sensor and enforcer, `cpm`, `crules`, `serve` deployment
- Invariants: 07, 12, 13, 14, 16, 20
- Builds on: [0037](0037-capabilities-and-sources.md), which says a long-running service needs its own record; [0043](0043-polite-outbound-requests.md)

## Context

Wallace fetches data from outside. What he reads can be written to steer him, and so can logs: a login name, a hostname or a User-Agent is chosen by whoever sends it. A model that reads those and can also change the firewall gives the sender a way to the firewall.

## Decision

### 1. Three parts

| Part | Has a model | Can change the box | Job |
|---|---|---|---|
| Sensor | No | No | Collect connections, logins, listening ports and changed units; write findings with fixed fields |
| Enforcer | No | Only the actions policy names | Carry them out, and undo them. Suricata's drop rules are this part; its records are the sensor's |
| Wallace | Yes | No | Read findings, explain them, propose |

### 2. Floors

- No model output runs a privileged command.
- Every block added at run time expires by itself (an `nftables` set with a timeout). The operator's drop rules stand until the operator changes them.
- The operator's SSH from the LAN is never blocked.
- If Suricata is not running, Grundyoke's traffic stops. The rest of the box is unaffected.
- A connection that hit a signature never counts toward the baseline.
- Wallace cannot change the host policy, the sensor, the enforcer or his own permissions.
- Quarantine keeps the evidence (12).
- A finding is what was observed. Wallace's reading of it is marked as inference (14).

### 3. Host policy

Rules and settings as in 0043, edited by the operator.

- **Posture:** what should be true, such as no SSH password logins, the firewall on, and only listed ports listening. A difference is a finding.
- **Response:** what may happen with no one asked, such as cutting Grundyoke's outbound traffic for an hour. Anything else is a proposal for the operator.

### 4. Grundyoke gets its own Linux user

Its traffic and files can then be told apart from the operator's, and code running as the operator no longer shares its secrets.

### 5. Suricata, inline on Wallace's traffic

The lead chose Suricata on 2026-12-30: he would rather extend it (Lua), needs signatures from the start, and wants `dnf` to manage it. Without signatures, bad traffic during the baseline period becomes "normal", and finding it afterwards is too late.

- Traffic from Grundyoke's user goes through Suricata before it leaves (NFQUEUE). `nftables` marks those connections, so replies are inspected too. Nothing else on the box is queued.
- High-confidence rules (malware, command and control, known-bad addresses) drop from the first day. The rest alert.
- The baseline comes from flow, DNS and TLS records.
- Most traffic is encrypted, so rules see names, addresses and TLS handshakes, not content.
- It cannot see inside a userspace tunnel such as `wireproxy`. [0044](0044-network-routes.md) R1 needs another look before routes are built.
- It parses hostile input, so it runs with no more privilege than it needs.
- To check in slice 1: Fedora normally sends name lookups to `systemd-resolved` over a local socket, which Suricata does not see. Wallace's lookups must be made visible, or DNS rules and records will miss them.

### 6. Rule recipes

- Signatures and Lua checks are versioned files the operator approves. Wallace may propose one and cannot install it (13).
- Each local rule has a test capture, replayed with `suricata -r`.
- Each hit is recorded against the run it happened in. `serve` admits one run at a time ([0039](0039-desktop-and-remote-execution.md)), so there is one candidate.
- A hit drops the connection, is logged, and kills the run at once through the existing cancel path.
- The run records one stop reason, `blocked`, naming the rule. This is [0027](0027-step-transitions-evidence-authorization-stop.md) §3's stop state, and this record adopts that much of it. The rest of 0027 stays Proposed.

### 7. Records, and asking about them

- Keep what Suricata can say about Wallace's traffic (alerts, flows, DNS, TLS, HTTP metadata, anomalies), and a packet capture of each flagged connection.
- The records become a dataset Wallace can query, so the operator can ask him about traffic. Captures are for the operator.
- Names and headers in records are chosen by the other end. A run that reads them is given no network tools, so what it reads cannot send anything out.

## Order of work

1. **Protect.** The new user; Suricata from Fedora's package inline on its traffic, with a published ruleset. Show that a test signature drops and that stopping Suricata stops Grundyoke's traffic.
2. **Account.** Record hits against runs; match connections to receipts. A connection with no receipt is a finding. Receipts record the address connected to, so the match does not depend on DNS. The baseline starts here.
3. Posture checks.
4. Responses to departures from the baseline, after two weeks of it.
5. Wallace reads findings and proposes rules.

## Choices for the lead

| | Question | Recommended |
|---|---|---|
| S1 | Sensors | **Lead, 2026-12-30: Suricata** for the network. `nftables` for which user made a connection; `auditd` and the journal for the host |
| S2 | When does it act on its own? | **Known-bad: from the first day.** Departures from the baseline: after two weeks of it. The lead, 2026-12-30: listening alone is not enough |
| S3 | Does a signature drop also stop the run? | **Lead, 2026-12-30: drop it, log it, kill the run** |

## Where this shows up elsewhere

| Record | Piece | What finishing this lets us log |
|---|---|---|
| [0033](0033-review-inbox-and-operator-alerts.md) (Proposed) | Review inbox; alerts with no model text | Where proposals and alerts go |
| [0043](0043-polite-outbound-requests.md) | Settings store and editor | Host policy lives there |
| [0044](0044-network-routes.md) | A down route never falls back to `direct` | The sensor checks it from outside |
| [0045](0045-credentials.md) | No protection from code running as the same user | The separate user narrows that |
| [0027](0027-step-transitions-evidence-authorization-stop.md) §3 (Proposed) | Stop state with one reason | Built once, here: signature hits and, under 0043, refusals by the far end |
| [0032](../plans/active/0032-run-diagnostics.md) (plan) | Run diagnostics | Hits and stop reasons show on the run |
| [0038](0038-datasets-queries-and-results.md) (Accepted) | Datasets and queries | Traffic records are asked about this way |

## Alternatives

- **Wallace with shell or `sudo`.** The quickest way to hold his own, and hostile input becomes commands.
- **An existing detection and response suite.** Capable, and a large system to run for one box.
- **Zeek.** Richer protocol records and a general event language. Fedora's package is old, and the lead did not want to work in ZeekScript.
- **A honeypot.** A different job; not asked for here.

## Consequences

No invariant check covers this yet; the slices in the plan add them. The box can notice traffic Grundyoke cannot account for. A sensor on the same box can be silenced by whoever gets root there. Moving to a new user changes the service, the state location and the push script.
