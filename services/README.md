# Services

**Status: none implemented.** Grundyoke has no service mechanism. The external Sact service path, the only one there was, was removed under [decision 0016](../docs/decisions/0016-retire-external-sact-services.md). Its runbook is kept as [history](../docs/runbooks/components/native-services.md), and its recorded calls stay readable through `grundyoke inspect` and `run_inspect`.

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
- It takes part in the same composition, authorization, execution supervision (CPM), observability, and provenance mechanisms as components. It would be reached through a `cruntime` adapter, which does not exist now, not by bypassing CPM.
- Record the decision to introduce it in [docs/decisions/](../docs/decisions/), with its own justification and contract. It does not inherit the retired Sact protocol (0016).
