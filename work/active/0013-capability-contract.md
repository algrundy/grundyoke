# 0013 — Capability contract in Grundyoke; capability repositories hold capabilities only

- **Owner:** development agent (Claude), for the human lead
- **Status:** implemented and verified. Committed on branch `capability-contract` (Grundyoke) and `grundyoke-capability` (Vact). Neither is pushed to GitLab. Awaiting review of [decision 0012](../../docs/decisions/0012-capability-contract-in-grundyoke.md). The registry is a proposal, [decision 0013](../../docs/decisions/0013-capability-registry.md), with open questions.

## Objective

The direction was set by the human lead on 2026-12-22. There should be one copy of the capability contract, owned by Grundyoke. Vact's `vactl` moves in as `grundyctl`. Capability repositories become capability-only and git-depend on a Grundyoke SDK crate. The ABI is renamed. A registry for connecting capability repositories is to be designed, not built.

## Scope

- In scope:
  - the `capability`, `capability-sdk`, and `grundyctl` crates;
  - `cruntime` on `capability` with feature `host`, which removes the last git dependency;
  - CPM handling of retired-ABI releases;
  - a Vact branch that thins Vact to functions;
  - docs;
  - the registry design.
- Out of scope:
  - Sact (unchanged; its protocol types moved into `capability::service`);
  - implementing the registry;
  - renaming `cruntime::vact` internals;
  - remote publication.

## Affected crates, contracts, and documents

- New: `crates/capability` (WIT, `release`, `service`, `host`), `crates/capability-sdk`, `crates/grundyctl`.
- Changed:
  - `crates/cruntime` (bindings and types from `capability`; refuses non-capability releases by payload kind);
  - `crates/cpm/src/components.rs` (retired-ABI filtering and failure);
  - `crates/grundyoke` (help text);
  - workspace `Cargo.toml` and `Cargo.lock` (no git dependencies).
- Contracts:
  - ABI `valle:vact@1.0.0` becomes `grundy:capability@1.0.0`;
  - release payload kind `component_descriptor` v3 becomes `capability_descriptor` v1;
  - capabilities reduced to five;
  - catalog reduced to `display_name` and `description`.
- Docs:
  - decisions 0012 and 0013 (new);
  - 0011 superseded;
  - 0003 note;
  - `docs/components/vact.md` renamed to `capabilities.md`;
  - `ARCHITECTURE.md` §2, §3, §4, §11;
  - `README.md` and the component READMEs;
  - `native-services.md`.
- Vact (`grundyoke-capability`, `30ae111`): see that commit's message.

## Verification (2026-12-22, Smackstation, Fedora 45)

- Grundyoke: `cargo test --locked --workspace` passes. `Cargo.lock` has no git sources.
- Vact: `cargo test --locked --workspace` passes against Grundyoke `21c1f42`. All five functions build for `wasm32-unknown-unknown`, and `wasm-tools component wit` shows `import grundy:capability/host@1.0.0` and `export grundy:capability/guest@1.0.0`.
- `grundyctl`:
  - `keygen` writes a 0600 secret and refuses to overwrite one;
  - `publish` writes the three objects;
  - republishing identical bytes is a no-op;
  - a core module is refused;
  - an unknown capability is refused;
  - `package` accepts all four non-template Vact components.
- `grundyoke` with `csv-to-json` 0.2.0, registered in a fresh state directory:
  - output `blake3:06cd4767…`, 2 records, and 17,870 fuel, identical to the Valle-era 0.1.0 baseline;
  - Wallace (`qwen3.5:9b`) discovered the tool, called it, and reported the digest and ABI.
- Refused:
  - a Valle-era release (by payload kind, with an explanation);
  - a tampered descriptor.
- A state directory holding the old 0.1.0:
  - `releases` still lists it;
  - `tools/list` no longer offers it;
  - calling it by version records a failed attempt with the retired-ABI explanation;
  - 0.2.0 registers and runs beside it.

## Unverified

- Vact's RF component execution test (`scripts/check-rf.sh`), which needs Sact's `vrf` fixtures. Sact is not on Smackstation.
- A live Sact service call.
- A macOS build.

## Next

- Human review of decision 0012, then push both branches. Push Grundyoke first, because Vact pins its commit.
- Answers to decision 0013's open questions, then registry phase 1.
- Sact migration to `capability`, if 0013 question 4 says so.
