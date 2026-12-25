# 0026 — Statistical claims carry their model (invariant 26)

- Status: **Proposed**. The direction (add an invariant so grundyoke and Wallace never produce statistics that hide their assumptions) was set by the human lead on 2026-12-25. The wording and details below were written by a development agent and await review.
- Date: 2026-12-25
- Decided by: pending
- Subsystems: INVARIANTS.md, `preference`, Wallace's answers and findings, grundy-sim scoring, experiment write-ups
- Invariants: adds 26; applies 07, 14, 15, 16
- Builds on / supersedes: 0010 (preference posteriors), 0015 (temperament), 0021 (invariant checks)

## Context

grundyoke is about to produce numbers in two places:

1. **Wallace's findings**, for example "Company X is 27% likely to be a shell," built by combining evidence.
2. **The harness's own results**: `preference` posteriors, temperament comparisons, and the experiments in the research roadmap, for example "guards reduced unsupported claims by 10 points."

While working through Bayes's theorem (`grundycraft/research/math-day-01-review.md`), the lead hit a set of failures that all produce confident-looking numbers from hidden assumptions:

- **Treating correlated evidence as independent.** In the shell-company problem, multiplying two clues as independent gave 27%. If, among legitimate companies, a shared address and no listed employees tend to go together (registered-agent offices, holding companies, one-person LLCs), the correct figure is about 14%. Multiplying correlated clues counts the same underlying fact twice.
- **Base-rate neglect.** An "80% reliable" informant naming a suspect gave 67%, not 80%. A "95% accurate" injection classifier at a 1% base rate mostly raises false alarms.
- **Priors of exactly 0.** A hypothesis given a prior of 0 can never be revived by any evidence (Cromwell's rule). For Wallace, it's a hypothesis he can never discover.
- **Evidence impossible under every hypothesis.** The normalizing total is 0, the division gives `NaN` in `f64` without an error, and the bad value spreads silently.
- **Bare point estimates.** A percentage from a handful of runs reads as precise when it isn't.

Invariant 14 keeps evidence, inference and speculation distinguishable. Invariant 15 makes findings traceable to their sources. Neither says anything about how a number was computed. A probability can be fully sourced and still wrong because of the model that combined the sources. Provenance for data needs a counterpart for statistics.

## Decision

1. **Add invariant 26** to section IV (Evidence and knowledge):

   > **26 — Statistical claims carry their model.**
   >
   > Any probability, score, or statistical conclusion produced by Grundyoke or Wallace records what produced it: the priors and where they came from, where the likelihoods came from, which pieces of evidence were combined, whether they were treated as independent, and the sample size.
   >
   > Evidence must not be combined as independent unless that assumption is stated and justified.
   >
   > Results are reported with their uncertainty, not as bare point estimates. A computation that cannot produce a valid result fails visibly rather than producing a number.

2. **The invariant states the principle, not the techniques.** Specific methods (how to model correlated evidence, which intervals to report, minimum sample sizes, when to use Cromwell's rule) belong in component documentation and later decisions, because they will change as the lead's statistical knowledge grows.

3. **Initial practice, recorded here so it isn't lost:**
   - **No probability of exactly 0 or 1** for a hypothesis unless it is logically impossible or certain. Use a small value and record why.
   - **A normalizing total of 0 is an error**, not a value. It means the model is missing a hypothesis or has a wrong likelihood.
   - **Combining evidence states its independence assumption.** Where clues may share a cause, either model the dependence or record that it was assumed away and in which direction that biases the result.
   - **Every reported rate carries its n**, and comparisons carry an interval or posterior, not only the difference.
   - **Experiments pre-register** their metrics and comparison before running (research roadmap, question 6).

## Alternatives

- **Fold this into invariant 14 or 15.** Both are about the status and origin of claims, not how numbers are computed. Adding it there would blur them. A separate invariant keeps "where did this come from" and "how was this calculated" as distinct questions.
- **A specific invariant about correlated evidence only.** Too narrow. Correlated evidence is one of several ways to get a confident wrong number. An invariant should name the class of failure.
- **Leave it to review and practice.** Wallace will produce numbers at volume, faster than review can keep up with. Without a binding rule, a hidden assumption becomes a default.
- **Put the techniques in the invariant.** They would go stale, and an invariant should be stable.

## Consequences

**Easier**
- Every number from Wallace or the harness can be challenged on its assumptions, not only on its sources.
- Double-counting correlated evidence becomes visible and reviewable.
- Experiment write-ups have a built-in rigor requirement, which also makes them stronger as research.

**Harder**
- Findings and results need a place to record their model. That is a schema question for whoever implements statistical findings (likely alongside 0018's thread analytics and the first experiment).
- Wallace's answers that state probabilities must say how they were derived, or not state them.

**Invariant checks** (docs/invariant-checks.md)
- Start at **Gap**, with one partial check: `unsampleable_posteriors_are_errors` already covers invalid posteriors in `preference`.
- Candidate checks:
  - a test that every `preference` posterior or summary records its alpha, decay, lambda, model and evidence window (0010);
  - a test that a zero normalizing total is an error wherever Bayesian updates are computed;
  - for grundy-sim, a check that every score records its sample size.

**Follow-up**
- Decide where a statistical claim's model is stored (schema), when the first feature that reports probabilities is built.
- grundy-sim already has matching rules in its own invariants (01–03, 06). Consider mirroring invariant 26 there when it starts producing scores.
