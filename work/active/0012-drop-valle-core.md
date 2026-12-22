# 0012 — Drop the Valle `core` dependency

- **Owner:** development agent (Claude), for the human lead
- **Status:** implemented and verified on branch `drop-valle-core`. Not committed. Awaiting review of [decision 0011](../../docs/decisions/0011-own-vact-release-format.md).

## Objective

Grundyoke should neither need nor use Valle. The direction was set by the human lead on 2026-12-22. Before this change, `cruntime` depended on Valle `core` for the signed Vact release format and the Sact native service protocol types, so every build fetched Valle.

## Scope

- In scope: replace every `valle_core` use with Grundyoke-owned types that stay wire-compatible with today's `vactl` and Sact. Remove the dependency. Update the docs.
- Out of scope: changing Vact or Sact (both still build against Valle `core`), and changing any wire format.

## Affected crates, contracts, and documents

- `crates/cruntime/src/vact/wire.rs` (new): release, descriptor, object, digest, limit, capability, output, and failure types, plus `descriptor_signature_payload`.
- `crates/cruntime/src/vact/release.rs`: descriptor equality is now a whole-JSON comparison.
- `crates/cruntime/src/service.rs`: private copies of protocol version 1 types. `PublishedOutput` is public, because CPM records it.
- `crates/cruntime/src/vact/{mod,host}.rs`: imports and re-exports.
- `Cargo.toml`, `crates/cruntime/Cargo.toml`, `Cargo.lock`: `valle-core` removed, along with its transitive crates (`jsonschema`, `uuid-simd`, and others).
- Docs: decision 0011 (new), the 0003 status note, the decision index, `ARCHITECTURE.md`, `README.md`, `docs/components/vact.md` (Building, compatibility, Removal), `docs/components/native-services.md`.
- Contracts: no change to any wire format, CLI, MCP tool, or stored state.

## Verification (2026-12-22, Smackstation, Fedora 45)

- `cargo build --locked -p grundyoke` with only the Vact local-checkout redirect set. No Valle redirect and no GitLab credentials. `Cargo.lock` has no Valle entry.
- `cargo test --locked --workspace`: all pass, including the new golden tests. Their reference strings were produced by Valle `core` at `c2d905e` with a scratch harness.
- A real release, produced by `vactl::publish` at Vact `f32f4bd` into a local object directory:
  - Baseline with the old binary (`4a5ab71`): output `blake3:06cd4767…`, 2 records, 17,870 fuel.
  - New binary, fresh state: identical descriptor digest, output, record count, and fuel.
  - New binary on the old binary's state directory: `releases` lists the release, re-registration returns `already_registered`, and the call gives an identical result.
  - Wallace (`qwen3.5:9b`) discovered and called `virgil_csv-to-json` and reported the same digest.
  - Refused: a tampered unparsed catalog field, a parsed field, the signature, schema version 2, and an added `read_postgres` capability.

## Unverified

- A live Sact service call, which needs MinIO and a running service. Wire shapes are covered only by golden tests.
- macOS build: the development Mac could not download `libduckdb` from the agent's sandbox, so the build was verified on Fedora only.

## Next

- Human review of decision 0011, then commit.
- Optional: run the native-services procedure against MinIO and Vextract to close the Sact gap.
