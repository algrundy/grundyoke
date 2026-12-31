# 0013 — Capability sources: a registry for connecting independent capability repositories

- Status: **Proposed.** The [local slice](../../plans/completed/0021-capability-sources.md#verification) was implemented under accepted 0022. The human lead asked for "a type of registry where I can hook up capability repos" and was unsure how. This record is the development agent's recommendation, for review before any of it is built.
- Date: 2026-12-22
- Decided by: pending
- Builds on [0012](0012-capability-contract-in-grundyoke.md) (one contract, owned by Grundyoke).
- Amended by [0022](0022-capability-sources-component-only.md) (accepted 2026-12-23), which withdraws section 4 and phase 4 as unnecessary, since a component can be the capability to use a service, and specifies the signed index. On 2026-12-23 the lead answered open questions 1 and 2, then revised the answers the same day: sources the operator trusts auto-approve on sync and others stage, and a component ID is bound to its first signing key.

## Context

Today each capability is attached by hand, one item at a time:

- `grundyoke register --release R --objects DIR --keyring K` approves one signed component release.
- `grundyoke register-service --config B` approves one Sact service binding.

That works for one release, but it does not let a user say "this repository is mine, and I trust what it publishes". It also leaves no durable record of where a capability came from beyond its signing key. With [0012](0012-capability-contract-in-grundyoke.md), every capability repository builds against the same contract, so Grundyoke can treat repositories uniformly.

Forces:

- **Authority stays with the human (invariant 13).** Connecting a source is an explicit operator act with an explicit trust root.
- **Traceability (invariant 15).** Every tool must be traceable to a release, its source, and its signing key.
- **Complexity only for demonstrated need (invariant 20).** There is one capability repository today (Vact), on the same machine.
- **Grundyoke must never build or run unreviewed source code at registration time.** It consumes signed artifacts only.

## Proposal

### 1. A capability source is a named location plus a trust root

A source has:

- a name, such as `vact`;
- a kind and location, initially `directory` with a path;
- a keyring of the Ed25519 keys whose signatures Grundyoke accepts from that source.

Connecting a source is the operator's approval of those keys for that location.

```sh
grundyoke source add vact --dir ~/flatfoot-intelligence/vact/target/releases --keyring vact-keyring.json
grundyoke source sync vact      # verify and register everything the source lists
grundyoke source list           # read-only: sources, last sync, releases per source
```

### 2. A source is a release directory with an index

`grundyctl publish --out DIR` already writes the content-addressed objects. It would also write the release JSON to `releases/<component>/<version>.json` and rewrite `index.json`, which lists every release in the directory. The repository, its build, and its CI stay where they are. The source is only the output, so any language or build system works as long as it produces a valid component.

### 3. Sync reuses registration

For each listed release, `sync` runs the existing verification, which checks:

- signature against the source's keyring;
- whole-document descriptor match;
- WIT and ABI;
- digests;
- that the component compiles and links.

It then records the release with `source = <name>` and `approved_by = 'source:<name>'`.

- Already-registered identical releases are skipped.
- A changed version is refused, as today.
- A release that fails verification is reported and skipped. It never aborts the others.

A sync is a CPM operation with its own run and attempts, so it is inspectable like any other work.

### 4. Services split into what is offered and where it runs

A Sact binding file mixes the two today:

- What the service offers: `service_id`, `version`, contracts, limits, description.
- Where one deployment of it runs: `endpoint`, `deployment_id`, token, storage route.

A source may publish signed **service descriptors** for the first part. The operator keeps supplying the second part locally as a **deployment binding**, which names the descriptor it deploys. Secrets and endpoints never travel in a capability repository. Until the descriptor format exists, `register-service` keeps working as today.

### 5. Data model

- A new CPM table, `capability_sources`: name, kind, location, keyring JSON, added_at, last_synced_at.
- A nullable `source` column on `component_releases` (and later on `service_bindings`). Manually registered releases keep `NULL`.
- Ownership: CPM owns sources and approvals. `cruntime` keeps verification. `grundyctl` writes the index.

### 6. Phases

1. Local directory sources: `source add`, `sync`, `list`; `grundyctl` writes `index.json`. Small: one CPM module, CLI wiring, and an index writer.
2. Revocation: `source remove` and per-release revoke. Revoked releases stop being offered, and their history stays.
3. Remote sources: HTTPS static hosting or an S3-compatible bucket, read-only with the same layout. This is where `vactl`'s object-store publishing could return, in `grundyctl`.
4. Signed service descriptors and local deployment bindings.

## Alternatives considered

- **Point Grundyoke at a git repository and build it.** This is convenient, but it would make Grundyoke a build system that runs arbitrary code from the repository at registration time. Signing would lose its meaning, because nobody reviewed the bytes being trusted. Rejected.
- **A central registry service.** Premature, given one repository on one machine, and it contradicts the component-first invariants. A static index can be served from anywhere later.
- **Keep per-release `register` only.** It works, but it has no notion of origin and does not scale to several repositories.

## Open questions for the human lead

1. **Approval model.** Should `sync` approve automatically (connecting a source is trusting its keys), as proposed? Or should it stage new releases for a separate `source approve` step?
2. **Tool naming across sources.** Tools are named from component IDs. Two sources publishing the same ID would collide; the second is refused today. Should tools be namespaced per source, such as `vact.csv_to_json`?
3. **Which remote transport first:** HTTPS static files, an S3-compatible bucket, or GitLab's package registry?
4. **Sact's path.** Should Sact services become capability repositories that publish service descriptors (phase 4), with the protocol types taken from `capability`? Or should they stay operator-configured bindings?
