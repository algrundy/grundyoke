# 0042 — Name the publisher tool for what it does

- Status: Proposed
- Date: 2026-12-30
- Decided by: pending. On 2026-12-30 the lead reported that `grundyctl` and `grundyoke` are confusing. A development agent wrote the text.
- Subsystems: `grundyctl`, the `grundy-barn` repository, runbooks
- Invariants: 05
- Builds on / supersedes: would rename the tool named in [0037](0037-capabilities-and-sources.md) and [0030](0030-source-capabilities-leave-grundyoke.md). It changes no behaviour.

## Context

`grundyoke` is the runtime: it holds state, runs Wallace, and is what an operator approves releases with. `grundyctl` makes releases: `keygen`, `package`, `publish` and `index`. It depends only on `capability` and never touches state.

The `ctl` suffix usually means a client that controls a running service, as in `systemctl`. `grundyctl` controls nothing.

## Choices for the lead

| | Question | Recommended |
|---|---|---|
| N1 | Rename, keep, or merge? | Rename the crate and binary to `grundy-publish`. Same commands. |

## Alternatives

- **Keep `grundyctl`** and describe the split in the README. No churn, and the name still misleads.
- **Merge into `grundyoke publish`.** One binary, but signing moves into the runtime, and a capability repository would have to build the whole runtime, DuckDB included, to publish.

## Consequences

`grundy-barn` and publishing scripts change the command name. Release documents, keys and signatures do not change. Archived records keep the old name.

## Where components go (already decided)

No new decision is needed. [0030](0030-source-capabilities-leave-grundyoke.md) §2 puts capability components in `grundy-barn` and leaves Vact's extraction releases usable until the barn replaces them. The move of the document-text extractor is step 2b of [plan 0024](../plans/active/0024-source-capabilities-leave.md).
