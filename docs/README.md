# Documentation

Documents are split by purpose ([decision 0040](decisions/0040-how-work-is-decided-and-documented.md)). Start with the file that answers your question; you rarely need to read a whole directory.

| Where | Holds | Read it when |
|---|---|---|
| [../INVARIANTS.md](../INVARIANTS.md) | Non-negotiable system properties. | Always, before changing behavior. |
| [invariant-checks.md](invariant-checks.md) | Which tests and scripts enforce each invariant, and the gaps. | Your change touches an invariant, or you are about to call work complete. |
| [../ARCHITECTURE.md](../ARCHITECTURE.md) | How the system fits together: crates, boundaries, state ownership, implementation status. | You need the shape of the system. |
| [../AGENTS.md](../AGENTS.md) | Agent protocol and required checks. | You are an agent, or reviewing one. |
| [decisions/](decisions/) | Architectural reasoning. **Read its index, then only the records you need.** Also lists rejected and removed options. | Before a design choice, or proposing a dependency. |
| [roadmap/](roadmap/) | Implementation sequencing across plans. | Choosing what comes next. |
| [plans/](plans/) | Work items: `active/`, `backlog/`, `completed/`, each with objective, scope, progress, and verification evidence. | Starting, continuing, or completing work. |
| [research/](research/) | Hypotheses and methodology, written before an experiment. | Designing an experiment or a research feature. |
| [experiments/](experiments/) | Empirical results: what ran, on which state and model, what was observed. | Comparing models, temperaments, or prompts; citing evidence. |
| [runbooks/](runbooks/) | Operational procedures: install, desktop, remote, workflow, network inspection, and one runbook per component. | Running, operating, or changing a component. |
| [views/](views/README.md) | What each desktop screen shows and which file draws it. | Changing or reading the UI. |
| [assets/](assets/) | Images used by the docs. | — |
