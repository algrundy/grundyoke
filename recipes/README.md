# Recipes

**Status: none defined.** Starlark has been chosen as the initial language direction but is not yet integrated (`crules` is a scaffold).

This directory will hold persistent **Starlark recipe definitions**.

## Intended role

A recipe can describe:

- A **fixed workflow**: a known sequence of capability invocations.
- An **adaptive strategy**: guidance for choosing actions in response to observations.
- A **permissible composition**: which capabilities may be combined, and how, without prescribing an order.

Recipes set out the space Wallace and humans work within. They do not take its place. Wallace should be able to select and compose actions within these boundaries, not be limited to predetermined sequences (see "Adaptive composition" and "Declarative governance" in [INVARIANTS.md](../INVARIANTS.md)).

## Division of responsibility

- **`crules`** evaluates recipes. Starlark describes and evaluates; it executes nothing.
- **CPM** registers, persists, and versions recipes, and owns their execution and enforcement. A language runtime never becomes authoritative over job progress or recovery.
- Recipes cannot circumvent or weaken the policies that govern their execution ("Policy precedence").

## Eventual requirements

Recipes must eventually be **durable, versioned, inspectable, and revisable**, and independent of the agent or interface that authored them ("Recipe persistence", "Representation independence").

Files in this directory are an authoring location. How they relate to the recipes CPM registers and persists has not been decided.

No custom language, grammar, interpreter, or workflow engine will be built.
