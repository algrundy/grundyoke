# Grundyoke — Foundational invariants

## I. Wallace and persistence
### 01 — Wallace's continuity exists independently of the model.

Wallace's objectives, tasks, knowledge, discoveries, decisions, and work must exist in durable, externally accessible state. A context window is a temporary working environment, not a source of truth. Restarting Wallace, exhausting a context window, or replacing an inference model must not destroy the continuity of his work.

### 02 — Wallace must be able to reconstruct his working context.

Wallace must be capable of retrieving relevant information from previous conversations, investigations, tool executions, and established knowledge. Context management must be an explicit system capability rather than an accidental property of conversation history.

### 03 — Wallace's intentions must be explicit.

Objectives, planned actions, outstanding tasks, blockers, and completion criteria must be represented outside the model. Wallace must not silently abandon objectives or depend on recalling an earlier instruction from a conversation.
## II. Components and execution

### 04 — Capabilities are components, not services.

Grundyoke builds composable capabilities rather than independently deployed services by default. Components must have clearly defined contracts and must be discoverable, understandable, and usable by Wallace and human operators.

How a component is executed is secondary to what it does.

### 05 — Components must be independently useful and composable.

A component must not depend unnecessarily on a particular investigation, agent, data source, or workflow. Components expose well-defined inputs, outputs, constraints, and failure conditions that allow them to be combined in ways their developers did not explicitly anticipate.

### 06 — Workflows emerge from work.

Execution graphs represent the work Wallace or a human intends to perform, has performed, or is currently performing. They are not representations of infrastructure topology or deployment configuration.

Workflows may be created incrementally, revised, saved, reused, or constructed manually.

### 07 — Deterministic work belongs outside the model.

When a task can reliably be accomplished through deterministic computation, Grundyoke should provide a component to perform it. Wallace should direct computation rather than unnecessarily simulate it through inference.

### 08 — Data must not depend on model context for transportation.

Components must be capable of exchanging substantial amounts of data without passing that data through Wallace's context window. Wallace should be able to inspect schemas, summaries, samples, references, and relevant subsets while components operate directly on the underlying data.

This is something I would absolutely preserve from Valle. We don't want Wallace reading a million FEC records when he could instruct a component to aggregate them.

### 25 — Data is transient; tools are configurable and reusable, not hard-coded.

*Added by [decision 0020](docs/plans/completed/0020-transient-data-configurable-tools.md) (Accepted 2026-12-23).*

The datasets, schemas, sources, and questions Grundyoke works with change and may be short-lived. Code must not encode a particular dataset, schema, column name, value, label format, or sequence of steps.

Components provide general operations that compose, such as acquire, define, publish, link, query, save, and view. Each one is reusable across data and extensible without being rewritten. How to apply them is left to Wallace, which infers it at run time from the data, its documentation, the catalog, and the receipts. What cannot be inferred is configuration, such as policies, profiles, temperaments, and registered capabilities, not a constant in code.

Hard-code only what the other invariants require:

- authority and policy (13);
- observability, history, and provenance (09, 12, 15);
- visible failure (16);
- the bounds that protect the system and keep data out of the model's context (08);
- the deterministic execution of what Wallace chose (07).

A fixed rule that remains must state which of these it serves.

Unless a caller narrows it, an operation covers the whole of its source. Samples, prefixes, and caps are explicit choices, and they appear in the receipt.

### 27 — Components are built outside Grundyoke.

*Restates [decision 0030](docs/decisions/0030-source-capabilities-leave-grundyoke.md) (Accepted 2026-12-27) §1–2. Added at the lead's direction, 2026-12-31.*

A new tool for Wallace that reaches a source, reads a format or wraps an outside program is a component. It is developed in its own repository, `grundy-barn`, published as a signed release, and registered at runtime by the operator. Its code does not live in this repository, and Grundyoke's build and tests never build a capability from source.

Grundyoke keeps what works on any data (artifacts, table definitions, publication, links, queries, saved results, runs, threads, notes and views), the component contract and SDK, the host, the policies and the publisher.

The built-in FEC and SEC tools predate this rule and leave under [plan 0024](docs/plans/active/0024-source-capabilities-leave.md). Nothing new joins them.

## III. Human agency and transparency

### 09 — All operational work performed by Wallace must be observable.

Humans must be able to inspect Wallace's explicit objectives, plans, component selections, inputs, outputs, execution status, errors, and supporting evidence.

The conversation is one interface into Wallace's work, not the entirety of it.

### 10 — Humans are first-class participants.

Any workspace operation available to Wallace must also be available to an appropriately authorized human. Humans must be able to construct workflows, invoke components, inspect evidence, and produce results without requiring Wallace as an intermediary.

### 11 — Humans must be able to augment and revise Wallace's work.

Wallace's work must be represented in an editable form. Humans must be able to change parameters, introduce components, replace operations, correct conclusions, contribute evidence, and redirect objectives.

Wallace must be capable of recognizing and incorporating human revisions into subsequent work.

### 12 — Revision must not destroy history.

Changes to completed work must preserve the original execution records. Grundyoke must distinguish between human and agent contributions, revisions, and the results derived from each.

Dependent results must not silently appear valid after their underlying inputs have changed.

### 13 — Authority remains with the human.

Wallace operates within explicitly granted permissions. Humans must be able to interrupt, restrict, redirect, or terminate Wallace's activities. Wallace must not expand his own authority.

## IV. Evidence and knowledge

### 14 — Evidence, inference, and speculation must remain distinguishable.

Grundyoke must distinguish between acquired information, deterministic transformations, human assertions, and model-generated interpretations.

A conclusion generated by Wallace must not acquire the status of verified evidence simply because it has been persisted.

### 15 — Findings must be traceable.

Derived information must retain sufficient lineage to identify its originating data, component executions, transformations, and relevant revisions.

Where source material is retained, humans must be able to navigate from a finding back to that material.

### 16 — Operational failures must be visible.

Failed, incomplete, interrupted, or partially successful work must be represented explicitly. Wallace must not silently substitute assumptions for missing data or present incomplete results as complete.

This applies equally to the application itself and Wallace's interpretation of its results.

### 26 — Statistical claims carry their model.

*Added by [decision 0026](docs/decisions/0026-statistical-claims-carry-their-model.md) (Proposed; binding once accepted).*

Any probability, score, or statistical conclusion produced by Grundyoke or Wallace records what produced it: the priors and where they came from, where the likelihoods came from, which pieces of evidence were combined, whether they were treated as independent, and the sample size.

Evidence must not be combined as independent unless that assumption is stated and justified.

Results are reported with their uncertainty, not as bare point estimates. A computation that cannot produce a valid result fails visibly rather than producing a number.

## V. Development and maintainability
These might be the most consequential invariants given our experience with Valle.

### 17 — Development must exercise the user-facing path.

Developers and development agents must perform representative workflows through the same application interfaces and execution mechanisms available to users.

Internal tests, fixtures, direct database operations, and isolated component tests are valuable, but they must not substitute for demonstrating that the actual user workflow functions.

### 18 — The developer must understand the system being built.

No implementation should be considered complete merely because it compiles, passes tests, or satisfies an AI-generated acceptance checklist.

Developers must be able to explain its purpose, architecture, control flow, state ownership, dependencies, failure modes, and significant trade-offs. Development agents must make this understanding accessible to their human collaborators.

### 19 — Architectural decisions must be explicit and documented.

Significant architectural decisions must document the problem being solved, alternatives considered, the chosen approach, and its consequences.

Documentation must reflect the actual implementation. Architectural drift must be identified rather than normalized.

### 20 — Complexity must be justified by demonstrated need.

Grundyoke must not introduce abstractions, distributed infrastructure, specialized languages, or independent execution systems merely to accommodate hypothetical future requirements.

Complexity must solve an identifiable problem, and simpler alternatives must be considered before its introduction.

### 21 — Development must deliver complete vertical slices.

New capabilities should be developed from user interaction through execution, persistence, and inspection before being expanded horizontally.

A component is not meaningfully complete if Wallace cannot use it, a human cannot inspect its work, or its results cannot participate in subsequent work.

### 22 — Components must have clear ownership and boundaries.

Every significant capability and piece of persistent state must have an identifiable owner. Multiple subsystems must not independently implement competing versions of the same behavior without an explicit, justified reason.

### 23 — The system must remain amenable to removal.

Components and abstractions must be designed so they can be replaced or removed without unnecessarily destabilizing unrelated capabilities.

Developers must be willing to delete unnecessary implementations rather than continually accommodate them.

### 24 — Architectural change begins as a decision.

*Added by [decision 0017](docs/decisions/0040-how-work-is-decided-and-documented.md) (Accepted 2026-12-23).*

Changes to contracts, crate or repository boundaries, dependency edges, ownership of durable state, operational boundaries, the evaluation or enforcement of policies, recipes and temperaments, or these invariants must be proposed as a decision record before they are implemented. Invariants change only through such a record.

This applies equally to the human lead, outside contributors, and development agents. A contributor whose implementation contradicts a decision must return to the record rather than let the code become the decision.

### 28 — Repeatable work is automated.

*Added by [decision 0047](docs/decisions/0047-repeatable-work-is-automated.md) (Accepted 2026-12-31).*

A process that a decision or plan introduces, and that will be repeated, is automated where automation is a good choice, which is the usual case. The record of the work says how to run the automation, or why the process stays manual.

Automation is a good choice when the process repeats, a program can tell whether it worked, and doing it by hand invites mistakes or forgetting. It is a poor choice when the point of the step is a person's judgment or consent, when the step is so rare that keeping the automation working costs more than doing it, or when it would give a program authority that belongs to the human (13).

Automation does not block the work: a slice may ship with a step still manual if the plan names the step and says when it will be automated, or why it will not be. An automated check fails visibly, and one that did not run is not a pass (16). A person can still carry out any automated step by hand (10).

### Component Primacy and Service Justification

Grundyoke implements capabilities as composable, invocation-based components by default.

A capability may be implemented as an independently managed service only when a demonstrated operational requirement justifies it, including:

- Substantial initialization costs that cannot reasonably be amortized by the component host.
- A material benefit from maintaining live resources between invocations.
- Native runtime or dependency requirements incompatible with the component environment.
- Necessary process isolation, independent resource management, or independent scaling.

Logical separation of functionality alone does not justify service separation.

Where practical, shared resources shall be maintained by the host rather than introducing additional services.

Service implementations must document their justification, resource requirements, startup costs, and lifecycle policy. Continuous operation must be independently justified; services should support on-demand execution where practical.

The distinction between components and services must remain transparent to Wallace and human operators at the capability interface. Both must participate in the same composition, execution, authorization, observability, and provenance mechanisms.

### Separation of Logical and Operational Boundaries

Logical boundaries define responsibility, ownership, and contracts. Operational boundaries define process isolation, deployment, and resource management.

A logical boundary must not automatically create an operational boundary.

Grundyoke may contain many independently developed components while maintaining a small number of independently running processes.

### Recipe persistence. Recipes are durable, versioned, inspectable objects independent of the agent and language runtime that authored them.

Policy persistence. Policies are durable, versioned objects with explicit scope, authority, and enforcement semantics.

Representation independence. The validity and execution of a recipe must not depend on the interface or language used to author it.

Execution ownership. CPM owns durable execution state. Language runtimes must not become authoritative over job progress or recovery.

Policy precedence. Recipes cannot circumvent or weaken the policies governing their execution.

Constrained autonomy. Wallace must be permitted to determine how objectives are accomplished within explicitly defined capabilities, policies, and operational constraints.

Model independence. Wallace's identity, objectives, knowledge, procedural capabilities, and operational continuity must not depend on a particular inference model.

Action semantics. Capabilities must expose sufficient information for Wallace to determine their applicability, requirements, outputs, effects, and constraints.

Adaptive composition. Wallace must be able to construct and revise plans in response to observations rather than being restricted to predetermined workflows.

Declarative governance. Persistent rules and policies must define the boundaries of permissible behavior without unnecessarily prescribing the sequence of actions.

Observable decisions. Wallace's selected actions, stated rationale, alternatives considered when recorded, observations, and outcomes must be available for human inspection.

Procedural knowledge. Wallace must be capable of retaining, discovering, and reusing successful compositions of capabilities independently of model training.