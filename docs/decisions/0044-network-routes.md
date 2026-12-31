# 0044 — Network routes: direct, VPN and Tor

- Status: Proposed
- Date: 2026-12-30
- Decided by: pending. On 2026-12-30 the lead asked for VPN policy: tunnels that can be rotated where content is geographically locked, possibly Tor, and ProtonVPN, which he has, on Smackstation. A development agent wrote the text.
- Subsystems: `cpm` settings, `crules`, host fetch, Smackstation services, runbooks
- Invariants: 09, 13, 15, 16, 23
- Builds on: [0030](0030-source-capabilities-leave-grundyoke.md) §3, [0043](0043-polite-outbound-requests.md)

## Context

The use is geographic access, not evasion or privacy (the lead, 2026-12-30). Privacy may matter more once investigations and Wallace's autonomy are under way. To be revisited later.

Some content depends on where a request comes from. Wallace has no general web fetch yet; host fetch (0030 §3) is where routes would apply.

## Decision

### 1. A route is a named proxy

| Route | What it is | Identity |
|---|---|---|
| `direct` | The box's own connection | Declared |
| `proton-<place>` | A Proton WireGuard configuration run by `wireproxy` as a SOCKS5 proxy on loopback | Unattributed |
| `tor` | [Arti](https://docs.rs/crate/arti/2.6.0), the Tor Project's Rust client, as a SOCKS5 proxy on loopback | Unattributed |

Grundyoke knows only a route's name and proxy address. The tunnels run as their own services. The whole box is not put on a VPN: model downloads, SSH and declared requests stay direct.

Policy picks one route per source, as a setting in 0043's editor. Default: `direct`.

### 2. Floors

- A route is never changed to get past a `429`, a `403`, a block or a CAPTCHA.
- A route that is down fails the request. Nothing falls back to `direct`.
- A tunneled request resolves names through the tunnel (`socks5h`).
- A source that requires identity uses only a declared route.
- Every attempt records its route.

Loopback and private addresses are refused (0043) by name and literal address before a request is proxied, and by resolved address on `direct`.

### 3. Rotation

A route may be a pool of exits in one place. Another exit is taken when a tunnel itself fails, never because a server refused. Politeness counters follow the source, not the exit.

## Choices for the lead

| | Question | Recommended |
|---|---|---|
| R1 | `wireproxy` or a Linux network namespace? | `wireproxy`: no root, no change to the box's routing. **The lead agreed, 2026-12-30.** **Revisit before any route is built** (lead, 2026-12-31). [0046](0046-watching-the-box.md)'s signatures cannot see inside its tunnel |
| R2 | User-Agent on unattributed routes | A generic one naming no person or project; not posing as a person's browser |
| R3 | Tor in the first version? | No. Many sites block exits; add it when a source needs it |

## Order of work

1. On Smackstation: `wireproxy` as a user service and a runbook. Check that the exit address changes and DNS does not leak. No Grundyoke code.
2. With host fetch: the route setting, fail closed, route on the receipt.
3. Tor.

The built-in FEC and SEC tools get no proxy support; they are being removed.

## Where this shows up elsewhere

| Record | Piece | What finishing this lets us log |
|---|---|---|
| [0046](0046-watching-the-box.md) (Accepted) | Inspecting Grundyoke's traffic | Reopens R1: `wireproxy` or a network namespace |
| [0030](0030-source-capabilities-leave-grundyoke.md) §3 | Host-performed fetch | Slice 2 is part of it. [Plan 0024](../plans/active/0024-source-capabilities-leave.md) step 3a |
| [0043](0043-polite-outbound-requests.md) | Floors and per-source settings | Route setting and identity floor |
| [0035](0035-running-on-other-hosts.md) D1 (Proposed) | Reaching `serve` over a private network | Separate: that is traffic in. `wireproxy` leaves interfaces alone, so the two should not collide |
| [0033](0033-review-inbox-and-operator-alerts.md) §4 (Proposed) | Remote access by Tailscale | Same as above |
| [0045](0045-credentials.md) | The WireGuard private key; sessions keep one route | Slice 1 is the first secret to protect |
| [Plan 0033](../plans/backlog/0033-congress-and-minnesota-records.md) | New sources | Each gets a route |

## Alternatives

- **The Proton CLI for the whole box.** Simplest. Every process is rerouted, and declared requests would leave through a shared exit.
- **Tor for everything.** Slow, and blocked in places.
- **Rotate exits on refusal.** It is evasion, and it defeats 0043.

## Consequences

Geographically limited content becomes reachable per source. There are more services to keep running, and a site may refuse VPN exits. Proton's terms and connection limits have not been checked for this use.
