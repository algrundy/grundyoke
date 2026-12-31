# 0027 — Wallace's step transitions carry evidence, authorization and a stop state

- Status: Proposed
- Date: 2026-12-26
- Decided by: pending. The human lead directed on 2026-12-26 that the gaps below be recorded as a proposed decision. The details were written by a development agent.
- Subsystems: `wallace` (tool loop, stop handling), `crules` and `policies/` (a new step policy), `cpm` (transition receipts), `sact` (receipt and stop-reason types), profiles
- Invariants: 03, 06, 07, 09, 13, 14, 15, 16, 20, 21, 25
- Builds on: 0015 (temperament), 0018 (threads and run records), 0021 (completion evidence), 0026 (statistical claims carry their model)

## Context

### Where the idea came from

A reviewer on an AI Discord suggested, for semi-autonomy: make the transition table explicit about **evidence, authorization and the stop state**, and give every transition **a policy check and a durable receipt, not just an LLM assertion**. The rest of that message (an invitation to integrate with an outside service) is not taken up here.

### What already holds

At the **tool boundary**, grundyoke already does what the reviewer describes:

- **Policy check.** Every component run, query, FEC import and dataset publication is decided by a Starlark policy in `policies/local-*.star`, evaluated by `crules`, before anything executes.
- **Durable receipt.** CPM writes a `queued` attempt before execution, marks it `running`, then records its final status. A crash leaves it `interrupted` for the next writer to mark, so nothing silently disappears.
- **The decision is recorded.** Dataset publications store the policy's digest, the decision and the attempt. The version of the rule that allowed an action can be shown afterward.
- **Contracts are visible.** Every MCP tool carries its capability contract and a read-only hint in `tools/list`.
- **Notes need support.** A Wallace note requires a thread-local supporting run (`sact::thread::Note::run`).

### The gaps

Checked against the repository on 2026-12-26:

1. **Checks stop at the tool boundary.** Wallace's own steps aren't checked. These include moving from gathering evidence to concluding, declaring a claim verified, and declaring the objective answered. Each is decided by the model's output alone. Every tool call it makes is checked, but the decision that it has enough to conclude isn't.
2. **There is no explicit stop state.** A run ends when the model returns an answer, or after `MAX_TURNS = 40` (a constant in `crates/wallace/src/lib.rs`), or on a tool-selection error. The turn limit is hard-coded, contrary to invariant 25. No profile or policy defines when a run must stop: a budget of time or tokens, sufficient evidence, or a human hold. No search found a recorded **stop reason** as a first-class field.
3. **"Verified" and "done" need no receipts.** Notes must cite a supporting run, but a final answer, or a claim inside it, can say something is verified without citing the receipts that would show it. That blurs evidence and inference (invariant 14) at exactly the point where a reader acts on the result.
4. **"Transition" means two things.** The only transition table in the codebase today is `preference`'s tool-to-tool posteriors: learned, advisory estimates of what Wallace is likely to call next. They aren't authorization. Without a separate, named authorization layer, the two risk being confused, and a "preferred" transition could be read as a "permitted" one.

## Decision

### 1. A step policy, separate from preferences

Add a **step policy** in Starlark, evaluated by `crules`, alongside the existing tool policies. For each transition it defines:

- **from → to**: the states, kept minimal. To start: `working`, `concluding`, `stopped`.
- **Evidence required**: which kinds of receipts must exist in the run or thread before the transition is allowed. For example, `concluding` requires at least one completed tool attempt cited by the conclusion.
- **Authorization**: the rule that permits it, and where a human must approve (invariant 13).

The step policy **constrains** transitions. It doesn't **prescribe** a workflow. Invariant 06 ("workflows emerge from work") stands: Wallace chooses its own path, and the policy says only what each kind of move requires. `preference` stays advisory and is named that way (tool-transition preferences). Authorization is always `crules`.

### 2. Every step transition leaves a receipt

CPM records each step transition the way it records tool attempts: from-state, to-state, the policy digest and decision, the receipts cited as evidence, the actor, and the time. A transition the policy refuses is recorded as `denied`, like a refused publication.

### 3. An explicit stop state with a recorded reason

Every run ends in `stopped` with exactly one recorded **stop reason**:

| reason | meaning |
|---|---|
| `answered` | the objective was answered, and the step policy's evidence requirement for concluding was met |
| `budget_exhausted` | a configured budget ran out (turns, time, tokens), naming which one |
| `denied` | the step policy refused a needed transition |
| `held` | a human stopped or paused the run |
| `failed` | an operational error, recorded with it (invariant 16) |
| `blocked` | an outbound rule or a signature hit stopped the run, naming which |

The turn limit moves from the `MAX_TURNS` constant into the profile, alongside time and token budgets (invariant 25). A run that hits a budget says so. It doesn't present a partial answer as complete.

### 4. "Verified" and "done" must cite receipts

A conclusion or a claim marked verified must cite the receipts it rests on. A claim with no cited receipts is recorded and shown as inference or speculation, not as a finding (invariants 14 and 15). Statistical claims also carry their model (0026).

### 5. Slices

Smallest vertical slice first (invariant 21):

1. **Stop state and stop reason**, with budgets moved to the profile. Every run records how it ended.
2. **Receipts for concluding**: `answered` requires cited receipts. Uncited claims are labelled.
3. **The step policy in general**, with transition receipts for every state change.

Each slice gets a plan and the evidence required by 0021.

## Where this shows up elsewhere

| Record | Piece | What it settles |
|---|---|---|
| [0046](0046-watching-the-box.md) (Accepted 2026-12-31) | A signature hit kills the run with reason `blocked` | The first part of §3 and of slice 1 is built under [plan 0046](../plans/active/0046-watching-the-box.md). Budgets, concluding receipts and the step policy stay here, Proposed |
| [0043](0043-polite-outbound-requests.md) (Proposed) | `429` and `403` stop the run | Same stop reason; its settings can later hold the budgets |

## Alternatives

- **Keep checks at the tool boundary only.** It already prevents unauthorized actions. Rejected: it leaves "verified" and "done" as unchecked model assertions, which is where an investigator's results get acted on.
- **Have the model verify its own steps** (a second prompt asks "are you sure?"). Cheap, but it replaces one model assertion with another. Rejected (invariant 07).
- **Adopt an agent workflow framework** with a full graph of states. Expressive, but it adds a dependency, prescribes workflows (against invariant 06), and adds complexity no demonstrated need calls for yet (invariant 20). Rejected. The step policy is a small constraint table in a language the project already uses.
- **Use `preference`'s transition table for authorization.** One table instead of two. Rejected: learned estimates must never grant permission. Keeping advisory and authoritative layers apart is the point.
- **Leave `MAX_TURNS` as a constant.** It works. Rejected: it's a policy choice hard-coded in a crate (invariant 25), and a run that hits it isn't distinguishable from one that finished.

## Consequences

**Easier**
- Every run can show why it stopped, and a partial run can't pass as a complete one.
- A reader can tell findings backed by receipts from conclusions without them.
- grundy-sim can score stop behaviour (stopping too early, or running out of budget) as well as answers.
- Semi-autonomy can expand transition by transition, each with its own evidence rule and approval point.

**Harder**
- Wallace's loop has to report state changes to CPM, not only tool calls.
- Writing evidence requirements that are strict enough without blocking legitimate conclusions will take iteration, ideally measured in grundy-sim.
- Two kinds of "transition" exist and must stay clearly named.

**Invariant checks**
- New checks will be needed in `docs/invariant-checks.md`: every run has exactly one stop reason; no budget constant remains in `wallace`; a run stopped as `answered` cites at least one receipt. Until slice 1 lands, these are gaps.
