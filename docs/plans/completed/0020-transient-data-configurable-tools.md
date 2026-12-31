# 0020 — Transient data: configurable, reusable tools over hard-coding

- Status: **Accepted** by the human lead on 2026-12-23. The human lead set the direction the same day: build around data being transient, close to ephemeral; avoid hard-coding as much as possible; and leave as much as possible to inference. On review the lead refined it: prefer *configurable* over hard-coded, for the sake of tool reuse and extensibility. The lead also confirmed two readings. "Transient" concerns how code treats data, not how long data is kept. Operations cover whole data sets unless narrowed. The invariant's wording below was written by a development agent.
- **Completed** at the lead’s direction. Invariant 25 is in force. The remaining implementation proposals are tracked in [0023](../../decisions/0038-datasets-queries-and-results.md).
- Date: 2026-12-23
- Decided by: human lead, 2026-12-23
- Adds invariant 25 to [INVARIANTS.md](../../../INVARIANTS.md). No existing invariant's text changes. Records 0009's existing direction as a binding invariant ("let Wallace choose how to query while hard-coding only what audit and safety need"). First applied in [0019](../../decisions/0019-pinned-links-as-query-sources.md).

## Context

The data Grundyoke works with does not hold still.

- Sources publish new cycles and revise old ones.
- Revisions are appended as prefixes, then as complete copies.
- Schemas come from documentation that the system reads at run time.
- An investigation's questions change from one prompt to the next.

Code that encodes a particular dataset, column, value, label format, or sequence of steps is right only for the data it was written against. It must be found and rewritten when the data changes. Hard-coding also makes Wallace less capable, because it can choose only among the shapes the code anticipated. It also makes tools harder to reuse: a component written around one dataset has to be copied, not configured, for the next.

0009 already set this as the project's ethos: "a capable Wallace with good tooling. Audit and safety boundaries are hard-coded. How Wallace works is not." It is not an invariant, so each new slice rediscovers it.

The first draft of 0019 is an example. It proposed a lookup with a fixed join statement, a fixed "NAME (ID)" label format, and a 100,000-row cap, all of which Wallace can decide for itself from the catalog. The lead rejected it for that reason.

Two existing invariants bear on this:

- **07** (deterministic work belongs outside the model) does not conflict. Inference decides *what* to compute: which source, which link, what statement, what label. Deterministic components compute it and record the receipt.
- **14 and 15** (evidence and traceability) set the limit. Leaving a choice to inference is acceptable because the choice is recorded with what it acted on, and its output stays marked as derived.

## Decision

Add invariant 25 to section II, Components and execution. Number it after 24 and mark it as added by this record:

> ### 25 — Data is transient; tools are configurable and reusable, not hard-coded.
>
> The datasets, schemas, sources, and questions Grundyoke works with change and may be short-lived. Code must not encode a particular dataset, schema, column name, value, label format, or sequence of steps.
>
> Components provide general operations that compose, such as acquire, define, publish, link, query, save, and view. Each one is reusable across data and extensible without being rewritten. How to apply them is left to Wallace, which infers it at run time from the data, its documentation, the catalog, and the receipts. What cannot be inferred is configuration, such as policies, profiles, temperaments, and registered capabilities, not a constant in code.
>
> Hard-code only what the other invariants require:
>
> - authority and policy (13);
> - observability, history, and provenance (09, 12, 15);
> - visible failure (16);
> - the bounds that protect the system and keep data out of the model's context (08);
> - the deterministic execution of what Wallace chose (07).
>
> A fixed rule that remains must state which of these it serves.
>
> Unless a caller narrows it, an operation covers the whole of its source. Samples, prefixes, and caps are explicit choices, and they appear in the receipt.

## Alternatives considered

- **Keep it as 0009's stated ethos.** That is what happened, and the 0019 draft still hard-coded a label format and a cap. An invariant is checked on every proposal (0017), so each contributor sees it.
- **Ban every fixed rule.** Rejected. Policy, receipts, and the query guard are fixed on purpose, and inference must not be able to weaken them (invariant 13). The invariant names what stays fixed and requires every remaining fixed rule to state its reason.
- **Inference alone, with no configuration.** Rejected. Some choices belong to the operator or the deployment rather than the model: authority, limits, which capabilities are registered, which model runs. Configuration keeps those changeable without code and outside Wallace's reach (13).
- **Make data literally ephemeral** (expire retained sources and results). Not decided here. The lead confirmed that the direction concerns how code treats data, not how long it is kept. Retention remains open in 0009 and needs its own record.

## Consequences

- **New proposals** must show that whatever they fix belongs to one of the listed categories. Anything else is left to Wallace or made configuration.
- **Reuse and extension** become review criteria. A new capability should work for data it was not written against, as `table_link` and `dataset_query` do. Supporting a new source should mean adding configuration or a component, not changing an existing one.
- **"Whole unless narrowed"** makes the default operation the one that matches the request. A prefix revision still exists where a full publication has not been granted. Its receipt says so, and Wallace must report it (16).
- **Wallace carries more of the work**, so model variance shows up as variance in the work. The receipts make that variance visible and reviewable. The 0010 runs with `qwen3.5:9b` show it: the same prompt resolved names in one run and stopped at IDs in another. Improvements belong in the information the tools return (catalog contents, error messages), following 0009's "feedback over procedure", rather than in fixed procedures.
- **Existing hard-coding to review** under the invariant (follow-ups, not part of this decision):
  - the FEC-specific sentences in Wallace's preamble (NAME, TRANSACTION_AMT, SEC units);
  - `fec_import`'s fixed INDIV table;
  - the fixed `max_rows` defaults suggested to the model;
  - prefix publication as the default without a stated reason;
  - limits held as code constants (`sact::query`), which could become configuration that defaults to today's values;
  - `sact::Dataset` variants and their FEC `Spec`s, which a new source currently has to extend in code.
- INVARIANTS.md gains invariant 25 in the same change as this record. It is binding once this record is accepted.
