# 0043 — Tiered, editable policy, starting with polite outbound requests

- Status: Proposed
- Date: 2026-12-30
- Decided by: pending. On 2026-12-30 the lead asked that Wallace be a polite bot and that behaviour be deferred to policy. He found the first draft's recommendations solid (P1–P3) and asked for a policy editor, a very polite global policy with per-source policy on top, and a list of the policies needed. A development agent wrote the text.
- Subsystems: `cpm`, `crules`, `policies/`, `cruntime`, `grundyoke serve`, `ui/desktop`; later the host fetch of [plan 0024](../plans/active/0024-source-capabilities-leave.md) step 3a
- Invariants: 07, 12, 13, 16, 25
- Builds on / supersedes: adds to [0030](0030-source-capabilities-leave-grundyoke.md) §3. [0015](0015-temperament.md) temperament may choose within these limits, never widen them. Related to [0027](0027-step-transitions-evidence-authorization-stop.md). Companions: [0044](0044-network-routes.md) (routes) and [0045](0045-credentials.md) (credentials).

## Context

In run 45, Wallace was asked for SEC documents. The only SEC tool returns one XBRL figure. He guessed concept names, and twenty attempts in a row (219–238) got HTTP 404 from `data.sec.gov`. Nothing stopped him.

Speed was not the problem: SEC requests are spaced 250 ms apart, and these were about ten seconds apart. The SEC's identity and rate rules were met.

The gaps: no limit on repeated failures, no handling of a server asking us to slow down, no common identity (FEC requests carry no contact address), and every limit is compiled in, so changing one means rebuilding.

## Decision

### 1. Rules decide, settings are data

- A **rule** is Starlark. It receives facts CPM reads from its own records, plus the resolved settings, and returns allow or refuse with a reason. CPM enforces it. A refusal is recorded as `denied`.
- **Settings** are the values a rule reads. CPM stores them. Changing one needs no build.
- Every save is a new revision; old revisions are kept. Every attempt records the digest of the rule and of the settings it was judged under, so experiments can be compared.
- A new state starts from defaults shipped with Grundyoke.

### 2. Three tiers

1. **Floors.** Part of the rule. No setting turns them off.
2. **Global.** Very polite. Applies to everything.
3. **Overrides.** Per tool (component or built-in operation) or per source (origin). An override lists only what differs.

Each setting can be overridden at one kind of tier only, tool or source, so two overrides never conflict. A source with no entry gets the global values: adding a source needs no policy work. An override may be looser than global, because only a human can write one.

### 3. The policy editor

A desktop view, served by `grundyoke`: the global settings, the list of overrides, each effective value and which tier it came from, and past revisions.

Only the human operator can save. No tool offered to Wallace, an MCP client or a component reads or writes settings for change (13).

The first version edits values. Rule text and the authorization policies in `policies/` are shown read-only.

### 4. Order of work

1. Settings store (global and tool tiers) and the first rule: a tool that failed three times in a row in a run is refused for the rest of that run. A success resets the count. Invalid arguments sent no request and do not count. A `429` or `403` stops the run.
2. The editor.
3. With host fetch (plan 0024 step 3a): the source tier. CPM records origin, status and `Retry-After`, and limits hold across runs.
4. Dry run: show the first call in a past run that a draft revision would have refused.

A firewall that silently drops us looks the same as a network blip from one connection. Retrying twice and then stopping covers both.

## Initial settings

Starting values, to be tuned in the editor. After slice 1 the store holds the truth, not this record.

### Floors

- Every outbound request carries the identity its [route](0044-network-routes.md) assigns. On a declared route that is the operator's identity with a contact address, or the request is not sent. An unattributed route carries nothing personal.
- `429`, `503` and `Retry-After` are obeyed, across runs.
- Host fetch never reaches loopback or private addresses, so a component cannot call `serve`.

### Global

| Setting | Overridden per | Start |
|---|---|---|
| Requests at once to one origin | source | 1 |
| Seconds between requests | source | 1 |
| Requests to one origin per day | source | 1,000 |
| Retries after a timeout, a dropped connection or a `503` with no `Retry-After` | source | 2, after 5 s then 30 s; if still failing, stop the run |
| On `429`, `403` or a `503` with `Retry-After` | source | No retry; stop the run and log it |
| Retries after other errors | source | 0 |
| Connect and total timeout | source | 10 s, 30 s |
| Redirects followed | source | 0 |
| [Route](0044-network-routes.md) | source | `direct` |
| `robots.txt` obeyed for web pages | source | yes |
| Failures in a row before a tool is refused | tool | 3 |
| Response size | tool | 8 MiB |

### Per source

| Source | Differs from global | State |
|---|---|---|
| `data.sec.gov`, `www.sec.gov` | 0.25 s between requests, as the code does now. The SEC allows ten a second. | in use |
| `www.fec.gov` and its bulk bucket | Long download timeout; one redirect to the bucket | in use |
| `api.congress.gov` | Key attached by the host. Read their published limit first. | [planned](../plans/backlog/0033-congress-and-minnesota-records.md) |
| Minnesota sites | None until a published limit is found | planned |
| Common Crawl | Byte-range reads. Read their guidance first. | later |

### Per tool

What the code limits today. Each moves into settings when its slice touches it.

| Tool or routine | Settings |
|---|---|
| `sec_company_concept` | 20 observations returned |
| `fec_search`, `fec_documentation` | 45 s timeout |
| `fec_download` | 4096 MiB (`--max-download-mib`) |
| `publish_table` | Whole dataset needs an operator grant; unattended budget ([0034](0034-gaps-found-dogfooding.md) D1) not built |
| `dataset_query` | 30 s default, 120 s most; 1 GB memory; 100 rows default, 1,000 most |
| `artifact_search` | 6 hits default, 20 most; 500 documents, 64 MiB |
| `artifact_read` | 4,096 characters |
| Components, `document-text` among them | 64 MiB memory, fuel 20,000,000,000, 30 s, 8 MiB output |
| A Wallace run | 40 turns; 2 tries after a refused call |

Parser and safety bounds (line, pattern and log sizes) stay in code.

## Choices for the lead

| | Question | Recommended | Lead |
|---|---|---|---|
| P1 | Failures before a tool is refused | 3 in a row | solid |
| P2 | Does the block end with the run? | Yes for failures, no for `Retry-After` | solid |
| P3 | Build the first rule before 3a? | Yes | solid |
| P4 | Editor edits values first, rule text later? | Yes | yes |
| P5 | Authorization policies read-only in the editor? | Yes | yes |
| P6 | May an override be looser than global? | Yes, floors excepted | yes |
| P7 | When does a failed connection stop the run? | When we are too fast or the far end blocks us; retry a short network interruption | The lead's rule, 2026-12-30 |

## Where this shows up elsewhere

Log progress here and in the plan named. Accepted records are not rewritten.

| Record | Piece | What finishing this lets us log |
|---|---|---|
| [0046](0046-watching-the-box.md) (Accepted) | Signature hits stop the run; host policy | One `blocked` stop reason serves both; host policy waits on the settings store |
| [0030](0030-source-capabilities-leave-grundyoke.md) §3 (Accepted) | Host enforces per-origin rate limits; fetch has its own policy effect | Slice 3 delivers both. [Plan 0024](../plans/active/0024-source-capabilities-leave.md) step 3a |
| [0015](0015-temperament.md) §3 (Accepted) | `abandon_after`, not built | Slice 1 gives its ceiling; temperament still to build |
| [0034](0034-gaps-found-dogfooding.md) D1 (Accepted) | Unattended budget | The settings store can hold the budget. [Plan 0034](../plans/active/0034-gaps-found-dogfooding.md) |
| [0027](0027-step-transitions-evidence-authorization-stop.md) §3 (Proposed) | Stop reasons; budgets move out of `MAX_TURNS` | The 40-turn limit becomes a setting |
| [0033](0033-review-inbox-and-operator-alerts.md) §5 (Proposed) | One-off budget exceptions | A refusal to attach a request to |
| [0031](0031-wallace-defines-schemas.md) §4 (Accepted) | Policy decides, operator overrides | The editor is where the operator would |
| [0041](0041-ui-first-and-document-upload.md) (Proposed) | New features get a UI route | The editor is one |
| [Plan 0032](../plans/active/0032-run-diagnostics.md) | Denials classed `policy_denial` | Blocked calls show in diagnostics; add the settings digest |

## Alternatives

- **A policy file per source.** Full Starlark each time. Retry logic would be copied into every one.
- **Settings in files on disk.** Easy to edit, but no revision history unless CPM copies them, and anything that can write the file can change policy.
- **Overrides may only tighten.** Safer, but then global must be loose enough for the fastest source.
- **A prompt instruction, or constants in Rust.** Not enforced, or not changeable without a build.

## Consequences

A wrong guess costs three requests instead of twenty. Experiments change values without building, and each run shows which values it had.

The store is new CPM schema, and migrations are one-way. Until slice 3, a new run resets the failure count and nothing is limited per source by policy.
