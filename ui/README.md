# User interface

**Status: not started.** No frontend framework has been selected and no application has been scaffolded.

## Intended scope

The eventual UI will provide:

- Conversation with Wallace.
- Management of projects and objectives.
- Visualization of Wallace's work.
- Inspection of component executions.
- Inspection of evidence and artifacts.
- Human revision and augmentation of agent-generated work.
- Management of recipes and policies.

## Constraint

The UI and Wallace must use the **same underlying operational capabilities** (invariant 10). The UI must not get privileged shortcuts into CPM's state that agents lack, and agents must not get operations the UI cannot express. The conversation is one view of Wallace's work, not the whole of it (invariant 09).

Selecting a framework, and deciding how the UI reaches Codiak, are future decisions to be recorded in [docs/decisions/](../docs/decisions/).
