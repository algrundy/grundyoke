# Component documentation

Documented capabilities include [FEC INDIV](fec-indiv.md), [FEC table inference and linking](fec-tables.md), [dataset queries, saved results, and run inspection](queries.md), [SEC EDGAR](sec.md), [retained document text](documents.md), [capability components](capabilities.md), and, as history, the removed [external Sact services](native-services.md).

One document per component (or service) goes here, named after the component. Each should explain, for a reader without access to the author's conversation history:

- Purpose and the capabilities it provides.
- Its capability contract: inputs, outputs, preconditions, effects, and failure conditions.
- Implementation form (WASM component, native library, or service) and, for a service, its operational justification and lifecycle policy.
- Resource requirements and host-provided resources it relies on.
- Entry points, control flow, and failure modes.
- How to modify, replace, or remove it (invariant 23).
- What has been verified through the user-facing path, and what has not.
