# Services

**Status: none implemented.**

This directory will hold capabilities implemented as **independently managed services**. A service is an exception to the component-first architecture. It is not an alternative default. See "Component Primacy and Service Justification" in [INVARIANTS.md](../INVARIANTS.md).

## Justification required

A service needs an explicit **operational** justification, such as:

- An expensive initialization that the component host cannot reasonably amortize.
- Persistent live resources that are genuinely needed between invocations.
- Native runtime or dependency requirements incompatible with the component environment.
- Necessary process isolation.
- Independent resource management or scaling requirements.

**Logical separation alone does not justify a service.** If the only argument is "this is a separate concern", it belongs in a component or a crate, not a process.

## Requirements for any service

- Document its justification, resource requirements, startup cost, and lifecycle policy (invariants).
- A service does not need to run continuously. Continuous operation must be justified separately, and on-demand execution is preferred where practical.
- It exposes the **same capability contract** (`sact`) it would have as a component. Wallace and human operators should not have to care whether a capability is a component, a native library, or a service.
- It takes part in the same composition, authorization, execution supervision (CPM), observability, and provenance mechanisms as components. It is reached through `cruntime`'s service adapters, not by bypassing CPM.
- Record the decision to introduce it in [docs/decisions/](../docs/decisions/).
