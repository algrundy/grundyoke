# Gemini assignment — 4 then 5

Start from the local `thread-viewer` tip including plan 0018 in a separate worktree on `gemini-config-services`. Read AGENTS.md and follow its reading order, checks and decision threshold. Do not push, merge, deploy or change live state. Leave Claude's catalog filters and registry alone. Record progress and evidence here, one commit per reviewable change.

## 4. Review hard-coded behavior under [0020](../../decisions/0020-transient-data-configurable-tools.md)

1. Inventory every follow-up at the end of the decision. Record file and symbol, current behavior, owner and rationale. Separate safeguards, operator choices and decisions Wallace can make from returned metadata. Read 0008, 0009 and 0019 before changing queries.
2. Start with FEC wording in `crates/wallace/src/lib.rs`. Move source-specific guidance to capability descriptions or metadata. Preserve the quoted-history and handoff instructions. Demonstrate a non-FEC question and an FEC one. Confirm new preamble digests and unchanged old receipts.
3. Review legacy `fec_import` against the generic publication path, prefix defaults and `sact::Dataset` variants. Trace consumers and retained state before removing anything. Then handle `max_rows` defaults and `sact::query` constants with the same criteria. Keep full-import consent, coverage disclosures, parser guards, policy and resource ceilings intact. Test omitted, explicit, invalid and over-limit inputs. Stop for a Proposed ADR review on any new configuration contract or changed authority.

## 5. Retire external Sact services under [0016](../../decisions/0016-retire-external-sact-services.md)

Follow the record's removal checklist across capability, cruntime, CPM, crules, policies, CLI, sact contracts and MCP discovery. Preserve internal Sact, signed Wasm components and historical inspection. Capture a disposable old service receipt before removal. Verify it still opens through run_inspect, registration and discovery are gone, and an approved component still works over MCP. Mark the native-service runbook historical and update services/README.md. Coordinate shared registration and contract changes with Claude before editing them. A listed check may only be retired under the repository decision rules.

## Verification to return

For 07–10, 13–17, 21, 24 and 25 map the relevant checks in [invariant checks](../../invariant-checks.md). Run both Python fitness scripts, workspace check, Clippy and tests, desktop tests/build if affected and the thread memory smoke test. Update the index, roadmap, architecture and runbooks. Return local commits, commands and host, demonstration IDs, remaining hard-coded values with reasons, decision gates and anything unverified.
