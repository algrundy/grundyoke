# 0018 — Investigation threads and their timelines

- Status **Proposed**
- Date 2026-12-23
- Decided by pending

## Context

An investigation can outlast a prompt, a run, and a desktop window. Today the window groups a conversation in memory while CPM records each run independently. CPM can reopen an objective, attempts, and evidence. It cannot identify which prompts belong to a continuing investigation or link a retry to the prompt that prompted it. The Mac timeline can show existing receipts and help us decide which information belongs in a durable trace.

The first case is an FEC investigation. A request for the latest data can trigger `fec_download` even if the state already contains material that could answer the question. The downloader reads the whole response before checking its content hash, so it can deduplicate storage only after transferring the bytes. The existing preamble calls for a catalog check, and `dataset_catalog` lists published revisions and saved results. A retained but unpublished archive and a published prefix are distinct situations. To diagnose the run, inspect the requested cycle and coverage, the catalog selection if present, and the download receipt. The current timeline gives those attempts a place to be inspected. A reuse or freshness rule needs its own design and verification.

## Proposed decision

- A **thread** is a named investigation with an ordered history of prompts and a selected profile. A **prompt** is a submitted objective and its explicitly attached references. A **run** is one execution of that prompt. A retry or comparison creates another run under the same prompt. Tool attempts and evidence remain anchored to their existing run receipts.
- Profiles supply defaults for future runs, beginning with the model tag. Each run records the effective profile revision and settings it used when admitted, including the context setting when known. A thread profile change affects future submissions. Preserve old receipts and leave unavailable metadata visible on historical runs.
- CPM owns durable thread, prompt, profile, and run relationships. The Mac projects them into a timeline ordered by recorded time and backed by read-only inspection. Execution remains on the existing Wallace/CPM path. Provide an ungrouped run view for legacy records and standalone CLI runs.
- Start analytics with per-thread counts of prompts, runs, tool attempts, and outcomes, plus links from each metric to its underlying records. Keep tool and model durations tied to the level that produced them. Model turns, token usage, and annotations are later capture work and should appear only when present in the trace. Thread membership should confer no additional policy permissions.

## Alternatives

- Group by open window. This is enough to try the renderer using existing receipts. It loses membership at close and cannot be the investigation record across devices.
- Group by prompt text or time proximity. Recurring wording and simultaneous investigations make this association unreliable. Record explicit membership at submission instead.

## First durable proof

On the Mac, open an FEC thread, send two related prompts, and rerun one under a second model profile. Close and reopen the client. Verify that the thread has two prompts and three runs, with each run's actual settings, ordered receipts, visible failures, and any saved result linked to its originating run. Inspect a standalone older run through its existing ID. Review storage and the remote submission and inspection contracts before implementing them.
