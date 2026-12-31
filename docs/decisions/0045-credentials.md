# 0045 — Credentials Wallace can use and cannot see

- Status: Proposed
- Date: 2026-12-30
- Decided by: pending. On 2026-12-30 the lead expected Wallace to need to log in for him, floated encrypted TOML files published by `grundyctl`, and wanted everything needing signing and trust to go through the publisher. A development agent wrote the text.
- Subsystems: `capability` (release contract), `grundyctl`, host fetch, `cpm`, `crules`, `serve`
- Invariants: 09, 12, 13, 16
- Builds on: [0030](0030-source-capabilities-leave-grundyoke.md) §3, [0037](0037-capabilities-and-sources.md), [0043](0043-polite-outbound-requests.md)

## Context

Some sources need a key (Congress.gov), and later some will need a login. [0037](0037-capabilities-and-sources.md), accepted, says a source publishes components only, never endpoints or secrets.

## Decision

### 1. Publish the permission, not the secret

A release declares, signed by the publisher (`grundyctl`, or `grundy-publish` if [0042](0042-publisher-tool-name.md) is accepted): the credential names it needs, the origin each goes to, how it is attached, and what requests it may make with it. The operator approves that with the release.

The secret is never published. A published release is meant to be permanent, so a secret in one could not be withdrawn.

### 2. Secrets are encrypted on the box

Only the operator adds or removes one, entered on standard input, never on a command line. The policy editor lists names and state, never values.

### 3. The host attaches it

The component, the model, receipts, logs and exports never hold a secret. A receipt records the credential's name and revision, not a hash of it. Cookies and session tokens are secrets too and are not retained with a response. A credential is never sent to another origin, redirects included.

This protects against the model and components. It does not protect against other code running as the same Linux user.

### 4. Policy decides each use

It sees the actor, credential name, origin, route and whether the run is unattended. A session keeps one [route](0044-network-routes.md), and no credential goes over Tor.

### 5. Read-only

Use a read-only key where a site offers one. A password can do whatever its owner can; limiting the requests a release may make reduces that and does not remove it.

## Choices for the lead

| | Question | Recommended |
|---|---|---|
| C1 | Where are secrets kept? | [`systemd-creds`](https://www.freedesktop.org/software/systemd/man/systemd-creds.html), user-scoped (systemd 256 or later). An `age`-encrypted TOML file is the choice if other hosts without systemd matter |
| C2 | Enter secrets in the UI? | Not at first; standard input only |
| C3 | Password logins, or keys only? | Keys first. Logins under their own slice, with review |

## Order of work

1. With host fetch: one read-only API key, stored and attached.
2. Names and state in the policy editor.
3. Login sessions.

## Where this shows up elsewhere

| Record | Piece | What finishing this lets us log |
|---|---|---|
| [0030](0030-source-capabilities-leave-grundyoke.md) §3 | Declared origins approved with the release | Credential names join that declaration. [Plan 0024](../plans/active/0024-source-capabilities-leave.md) step 3a |
| [0037](0037-capabilities-and-sources.md) (Accepted) | Sources never publish secrets; releases refuse unknown fields | Unchanged rule; the new fields need a new schema version |
| [0033](0033-review-inbox-and-operator-alerts.md) (Proposed) | A mail credential outside Wallace's reach | The same store |
| [0039](0039-desktop-and-remote-execution.md) (Accepted) | `serve` token in a `0600` file | Could move into the store later |
| [0042](0042-publisher-tool-name.md) (Proposed) | Publisher name | Name used by the declaration |
| [0044](0044-network-routes.md) (Proposed) | WireGuard key | Held the same way |
| [Plan 0033](../plans/backlog/0033-congress-and-minnesota-records.md) | Congress.gov key | Slice 1's first user |

## Alternatives

- **Encrypted files published with releases.** One trust path, but every copy is kept and the box still needs the key to read them.
- **Environment variables, as `SEC_USER_AGENT` is set.** Fine for an identity; a secret would be inherited by child processes.
- **A secret manager service.** A service to run for a handful of keys.

## Consequences

Wallace can use an account without being able to read its password. The release contract grows, and losing the box's encryption key means entering secrets again.
