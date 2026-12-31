# Retained document text

Use `artifact_read` to quote a retained passage and reopen the source it came from. The signed Vextract document-text component reads retained UTF-8 HTML or a PDF text layer and writes `document-text-v1`. HTML is one logical page. A PDF keeps its physical page order, including pages with `no_text` status.

Decisions [0028](../../decisions/0028-retained-document-retrieval.md), [0022](../../decisions/0037-capabilities-and-sources.md), and [0016](../../decisions/0037-capabilities-and-sources.md) cover the document contract and component distribution. The [capabilities runbook](capabilities.md) explains signing, trust, and approval.

## Install on Smackstation

From the Mac, once, after deploying the code:

```sh
scripts/install-document-extractor.sh
```

It copies the signed release from `.grundyoke/0028-html-proof/`, then adds, syncs, and approves it in the server's state, asking for your `sudo` password on Smackstation. Running it is the approval. The release is signed with the proof key kept there (`signing.key`): later versions of `vextract.document-text` must use the same key, so keep it. The extractor reads at most 4 MiB, which is also the default `--max-input-kib`.

## Retain, extract, and read

Publish the guest from Vact with `scripts/publish-document-text.sh`. Set `SIGNING_KEY`, `SIGNING_KEY_ID`, and `RELEASE_DIR` as in the capabilities runbook. The same release accepts `document.html` and `document.pdf`, so specify the input contract in the call. Add the signed release directory as a source and approve its staged release before the first extraction.

```sh
grundyoke source add vextract --dir "$RELEASE_DIR" --keyring keyring.json
grundyoke source sync vextract
grundyoke source approve vextract --release vextract.document-text@0.1.0
grundyoke artifact add saved-page.html
grundyoke call vextract_document-text '{"input":"blake3:<original digest>","contract":"document.html"}'
grundyoke call artifact_read '{"digest":"blake3:<output digest>","page":1,"offset":0,"length":500,"extraction_attempt_id":123}'
grundyoke artifact get 'blake3:<source_digest from citation>' > original.html
```

`artifact_read` needs only `digest` and `page`; `offset` defaults to 0 and `length` to 4,096. It reads extracted text, not the original file.

Use the digest from `receipt.outputs[0].digest` and the extractor's `attempt_id` in the read call. The read returns the text, its half-open `start` and `end` offsets, and `next_offset` when another window is available. Offsets count Unicode scalar values in the stored text. For HTML, the citation identifies the retained HTML and the range in its normalized text. A PDF citation also identifies its physical page. Read a standalone `document-text-v1` fixture by omitting `extraction_attempt_id`. That result has no source citation.

## Search a thread

`artifact_search` finds text in every document extracted in one thread, ignoring case. An operator names the thread; Wallace searches its own.

```sh
grundyoke call artifact_search '{"query":"acme holdings","thread":1}'
grundyoke call artifact_search '{"query":"\\$[0-9,]{4,}","regex":true,"thread":1}'
```

Add `digest` (the original file's or the extracted text's) or `extraction_attempt_id` to search one document. Matches close enough to share a snippet come back as one hit with a `matches` count; snippets show each run of whitespace as one space, while offsets refer to the stored text.

A space in a literal query also matches a line break. `coverage.pages_without_text` counts scanned pages search cannot see. Documents extracted with `grundyoke call` belong to no thread, so no thread search finds them; have Wallace extract in the thread.

## Ownership and failure handling

- The signed guest operates on a retained input handle. Vextract's Xberg workflow supplied the HTML parser and the original invoice fixture. The guest invokes that parser directly in plain-text mode and uses Lopdf for the PDF text layer. It reads 4 MiB of input at most, applies the same cap to a decompressing PDF stream, and runs under the existing host memory, fuel, time, and output limits. It processes static source bytes. Pages built by client-side JavaScript need to be captured as HTML first.
- CPM validates any component output declared as `document-text-v1` before committing the component's output receipt. That receipt already records the input digest, output digest, and release. The run inspector exposes the read's citation as `text_location`.
- The reader verifies the artifact digest under the recorded `read_source` policy. It accepts a document artifact up to the host's default component output ceiling of 8 MiB and returns up to 4,096 Unicode scalars per call. Invalid documents, invalid page requests, and mismatched extraction attempts produce failed attempts. The PDF reader reports parser errors with the page when known. `no_text` indicates an empty extracted page. The reader does not verify rendered layout or infer text from images.
- Replace the extractor by publishing and approving a new signed version. Existing citations use the original extraction attempt and still resolve through its old receipt.

[Verification and open work](../../plans/active/0008-unstructured-retrieval.md#verification)
