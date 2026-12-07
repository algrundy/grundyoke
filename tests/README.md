# Tests

**Status:** `vact-csv-to-json/mcp_client.py` is an external MCP client for a real `codiak mcp` process. It runs sequential or concurrent component calls and checks receipts, the execution-slot bound, queued-work visibility, and process resources ([decision 0003](../docs/decisions/0003-vact-component-hosting.md)). It uses only the Python standard library and needs Linux for `/proc` sampling.

This directory is reserved for **cross-crate and user-facing workflow tests**: tests that exercise Codiak through the same operational interfaces available to users (invariant 17). Unit tests and crate-level integration tests belong inside the relevant crate under `crates/`.

## Note on Cargo

The repository root is a virtual workspace manifest, so **Cargo does not compile or run `.rs` files placed directly in this directory.** When the first workflow test is written, a home has to be chosen, for example a dedicated test crate in the workspace or the `codiak` crate's own `tests/` directory. Record that choice as a decision.

Isolated tests supplement user-facing verification. They do not replace it.
