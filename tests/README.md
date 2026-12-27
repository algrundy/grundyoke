# Tests

**Status:** `vact-csv-to-json/mcp_client.py` is an external MCP client for a real `grundyoke mcp` process. It runs sequential or concurrent component calls and checks receipts, the execution-slot bound, queued-work visibility, and process resources ([decision 0003](../docs/decisions/0003-vact-component-hosting.md)). `dataset-query/mcp_client.py` drives `grundyoke mcp` and a separate `grundyoke mcp --read-only` observer with no model. It checks dataset queries and the widened grammar, guard refusals, saved results and queries, paging, timeouts and memory limits, and inspection of a live run ([decisions 0008](../docs/decisions/0008-dataset-queries-and-capability-contracts.md) and [0009](../docs/decisions/0009-saved-results-and-query-executors.md)). It uses only the Python standard library and needs Linux for `/proc` sampling. `dataset-query/linked_case.py` checks queries joined through a recorded link on a copy of the retained FEC committee case ([decision 0019](../docs/decisions/0019-pinned-links-as-query-sources.md)). Repository fitness checks live in [`scripts/`](../scripts/): `check-crate-edges.py` (crate boundaries against ARCHITECTURE.md §4) and `check-doc-links.py` (documentation links). [docs/invariant-checks.md](../docs/invariant-checks.md) maps every invariant to the tests that enforce it.

This directory is reserved for **cross-crate and user-facing workflow tests**: tests that exercise Grundyoke through the same operational interfaces available to users (invariant 17). Unit tests and crate-level integration tests belong inside the relevant crate under `crates/`.

[`document-retrieval/mcp_case.py`](document-retrieval/mcp_case.py) takes a signed Vextract release directory, its keyring, and a fresh state directory. It verifies staging and approval, bounded Unicode reads through the CLI, HTML and PDF extraction through MCP, and citations that reopen the retained original. See [plan 0008](../docs/plans/active/0008-unstructured-retrieval.md#verification) for the run evidence.

## Note on Cargo

The repository root is a virtual workspace manifest, so **Cargo does not compile or run `.rs` files placed directly in this directory.** When the first workflow test is written, a home has to be chosen, for example a dedicated test crate in the workspace or the `grundyoke` crate's own `tests/` directory. Record that choice as a decision.

Isolated tests supplement user-facing verification. They do not replace it.
