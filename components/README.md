# Components

No component code lives here ([invariant 27](../INVARIANTS.md)). [Capability components](../docs/runbooks/components/capabilities.md) are built in a capability repository, `grundy-barn`, published with `grundyctl`, and registered at runtime ([0030](../docs/decisions/0030-source-capabilities-leave-grundyoke.md)). This page describes the model.

Capabilities are implemented as **composable WASM components**. Components are the default way to implement a capability in Grundyoke. See invariants 04 and 05 and "Component Primacy and Service Justification" in [INVARIANTS.md](../INVARIANTS.md).

## Intended model

- A component implements one or more capabilities, each described by a contract defined with `sact`: inputs, outputs, preconditions, effects, resource requirements, and failure conditions.
- `cruntime` hosts components. It loads them, invokes them, provides host resources, and enforces resource limits and isolation.
- Where practical, shared or expensive resources such as caches, connection pools, and loaded models are provided **by the host**, not by turning a component into a service.
- Components are invoked only for work that CPM has authorized. A component owns no durable job state.
- Components should be independently useful and should not depend unnecessarily on a particular investigation, agent, data source, or workflow.
- Components should exchange substantial data directly, not through Wallace's context (invariant 08).

## When a component is not appropriate

If a capability cannot reasonably run as a hosted component, it may become a service. That requires an explicit operational justification. See [services/README.md](../services/README.md). Its capability contract stays the same either way.

## Documentation

Each component should be documented in [docs/runbooks/components/](../docs/runbooks/components/): its purpose, contract, resource requirements, failure modes, and how to remove it.
