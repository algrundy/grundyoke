# Policies

**Status:** local policies are evaluated by `crules` and enforced by CPM. `local-fec.star` gates the FEC tools, `local-datasets.star` authorizes appending dataset revisions from facts CPM resolves, `local-components.star` gates calls to operator-registered component releases, and `local-services.star` gates service calls. CPM stores each policy's source by SHA-256, and every attempt records the digest it was evaluated under.

This directory will hold persistent **Starlark policy definitions**.

## Intended role

Policies define the **constraints and requirements** that govern work: what is permitted, under what conditions, and with what obligations. They mark out the boundaries of permissible behavior without unnecessarily prescribing the sequence of actions ("Declarative governance" in [INVARIANTS.md](../INVARIANTS.md)).

## Division of responsibility

- **`crules`** evaluates policies against proposed actions, recipes, and compositions. Its outputs must be inspectable and deterministic within their evaluation environment.
- **CPM** registers, persists, and versions policies, and **enforces** the results of evaluation. A policy that is evaluated but not enforced by CPM has no effect.
- Recipes cannot circumvent or weaken the policies that govern them ("Policy precedence").
- Wallace works within policies. It cannot change or expand them itself (invariant 13).

## Eventual requirements

Policies must eventually be **durable, versioned, inspectable, and revisable**, with explicit scope, authority, and enforcement semantics ("Policy persistence").

Files in this directory are an authoring location. How they relate to the policies CPM registers and persists has not been decided.
