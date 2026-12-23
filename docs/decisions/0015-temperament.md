# 0015 — Temperament: Wallace's behavioral parameters, held outside the model

- Status: **Proposed**. Written by a development agent from a discussion with the human lead on 2026-12-22. Awaits review.
- Date: 2026-12-22
- Decided by: pending

## Context

Wallace is model-agnostic. The model is swapped freely and keeps no memory between sessions. Invariant 01 says Wallace's continuity exists independently of the model, and invariant 07 says deterministic work belongs outside it.

The human lead wants Wallace to have a personality whose effect can be measured, without fine-tuning. Two approaches are available:

1. **Prompt persona** ("you are a skeptical, curious analyst"). Cheap, but it drifts within a run, behaves differently on every model, and its effect is hard to measure.
2. **Behavioral parameters in the deterministic layer.** A small, versioned set of numbers that shapes how Wallace chooses among moves the policies already allow. Several already exist in `preference` (decision 0010): `alpha`, `decay`, `lambda`, and the choice between argmax Thompson and probability matching.

Decision 0010 also leaves open how Wallace consumes a `preference` posterior. This record proposes an answer as part of temperament.

The framing the lead used is *Memento*: Leonard keeps his identity outside his head because his memory resets. Wallace's model resets and is swappable, so its personality should live outside the model as well, where it is durable, inspectable and auditable.

## Decision

### 1. A temperament is a versioned artifact, like a policy

- A temperament is a small declarative file (Starlark or TOML, to be chosen at implementation) stored with its SHA-256 digest.
- Every run records the temperament digest in its receipt, next to the policy digests CPM already records. A run can always say which temperament it ran under.
- Temperaments are authored and revised by humans. Wallace cannot change its own temperament (invariant 13). Changes proposed from simulations go through the same human-approval path as proposed policy edits.

### 2. Policy decides what is allowed; temperament chooses among what is allowed

This is the binding rule.

- crules evaluates policies and CPM enforces them exactly as now. The temperament is applied after policy evaluation, only to the set of permitted moves.
- A temperament has no field that can widen a permission, skip a guard, or change a policy. If a parameter would need to, it belongs in a policy, through the policy process.
- If the permitted set is empty, the temperament does nothing. Blocking is policy's job.

### 3. Initial parameters

Start with parameters that map onto existing mechanisms. Add new ones only when an experiment shows they matter (invariant 20).

| Trait | Parameter | Mechanism | Exists today |
|---|---|---|---|
| Memory horizon | `decay` | `preference` evidence weighting | Yes |
| Thrift | `lambda` | `preference` cost penalty | Yes |
| Prior openness | `alpha` | `preference` Dirichlet prior | Yes |
| Exploration vs commitment | `selection`: `thompson_argmax` or `probability_matching` | `preference` sampling rule | Argmax only (0010) |
| Deference | `deference` ∈ [0, 1] | Probability that Wallace's next tool is taken from the `preference` sample. Otherwise the model chooses among permitted tools | No. Answers 0010's open question |
| Skepticism | `verify_bias`; `assert_threshold` | Prior boost on verify-class tools after a claim; minimum verdict or evidence count before Wallace asserts a finding | No |
| Persistence | `abandon_after` | Failed attempts or cost spent before Wallace abandons a line of inquiry | No |

`deference = 0` gives current behavior (the model chooses freely within policy). That makes temperament a strict addition: with the default temperament, nothing changes.

### 4. An optional prompt style block, recorded separately

A temperament may carry a short style block that is rendered into the prompt. It is recorded in the receipt as its own digest, so experiments can separate the effect of the parameters from the effect of the prompt.

### 5. Observed temperament

Behavior is also measured from traces, independently of the configured values: verification rate, exploration entropy over tool choice, abandon rate, cost per verified claim. A run therefore reports both its configured temperament and its observed one. The gap between them is a measurement, not an error.

## Alternatives considered

- **Prompt persona only.** Rejected as the mechanism, kept as an experimental arm. Its effect is not inspectable, it varies by model, and it can't be enforced.
- **Fine-tuning or adapters per personality.** Rejected for now: it ties personality to one model, contradicts model-agnosticism, and is beyond current hardware. It may become a comparison arm later.
- **Temperament inside policies.** Rejected. Mixing "what is allowed" with "what is preferred" would let a personality change be a permission change. Keeping them separate is the point.
- **Let Wallace adjust its own temperament.** Rejected (invariant 13). Simulations can propose changes; a human approves them.

## Consequences

**Easier**
- Personality survives a model swap, and is versioned, auditable and removable.
- Experiments become possible that are hard to run with prompt personas:
  - **Transfer:** the same temperament on two models. Does behavior match?
  - **Model profiling:** each model's native tendencies, from its own `preference` posteriors and observed temperament.
  - **Paired analysis:** a skeptical and a credulous Wallace on the same case, one reviewing the other (devil's advocacy, Team A/Team B).
  - **Tuning:** grundy-sim sweeps temperament vectors per environment and proposes changes for human approval.

**Harder / follow-up**
- `preference` must become reachable by Wallace for `deference` to mean anything. That is a vertical slice of its own (invariant 21).
- grundy-sim traces need a `temperament_digest` column, which is a contract change to the trace schema in `docs/runbooks/components/preference.md`.
- Verify-class tools must be marked in capability contracts before `verify_bias` can be implemented.
- Probability matching needs adding to `preference` as a selectable rule beside argmax.

**Suggested order**
1. Temperament file, digest in receipts, default temperament that changes nothing.
2. `deference` wired to `preference` (closes 0010's open question).
3. Observed-temperament metrics from traces.
4. Only then `verify_bias`, `assert_threshold`, `abandon_after`, each added when an experiment needs it.

**Removal:** delete the temperament files, the receipt field and this record. With `deference = 0` the system behaves as it does today.
