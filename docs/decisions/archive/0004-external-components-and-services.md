# 0004 — External components and services

- Status: Accepted. The Sact bullet is superseded by [0016](0016-retire-external-sact-services.md) (accepted 2026-12-23): the external service path is removed.
- Date: 2026-12-07
- Decided by: project lead
- Supersedes the single-repository restriction in [0001](../0001-repository-structure-and-crate-boundaries.md).

## Context

The original scaffold kept capabilities in Codiak. The signed Vact CSV proof established that an independently built component can enter through operator registration and run in the shared Codiak process. Sact already has a native service protocol and separate implementations.

## Decision

- **Codiak** owns policy, tool discovery, execution limits, job state, and receipts. Operators approve components and configure service access. Wallace and humans invoke tools through the same MCP interface.
- **Vact** remains a separate repository for the component ABI, SDK, publishing tools, and component implementations. An external repository can distribute a signed release compatible with that ABI. Codiak verifies and registers the release, and `cruntime` executes it in-process. Compatible component releases can be added or updated without rebuilding Codiak. The FEC INDIV migration will put the component implementation in Vact and keep the integration proof in Codiak.
- **Sact** remains a separate repository for native services and their wire protocol. Codiak's adapter invokes operator-configured services through that protocol. Native services can be implemented and shipped independently. Each running service requires an operational justification under the existing invariants.

## Alternatives considered

A single source repository would simplify coordinated source changes and couple capability releases to Codiak's build. The Vact proof makes independent capability releases practical through an existing contract.

## Consequences

- Codiak still owns the integration tests and pins the component ABI and release-format dependencies. Component receipts pin the exact approved release and artifacts.
- The verified external WASM path accepts signed release objects from a local directory. Direct MinIO retrieval and revocation remain follow-up work. See the [capability components runbook](../../runbooks/components/capabilities.md).
- The [native Sact runbook](../../runbooks/components/native-services.md) covers the independently started Vextract proof. Managed startup and parking remain follow-up work.
