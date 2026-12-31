//! Validate normalized document artifacts, search them within a thread, and
//! resolve citations through CPM's component receipts.

use crate::diagnostics::{InvalidArguments, ensure_argument, ensure_scope};
use std::collections::HashSet;
use std::path::Path;

use anyhow::{Context, Result, anyhow, ensure};
use regex::{Regex, RegexBuilder};
use rusqlite::{Connection, OptionalExtension, params};
use sact::document::{
    ArtifactReadArgs, ArtifactSearchArgs, DEFAULT_SEARCH_HITS, DocumentText, MAX_QUERY_CHARS,
    MAX_READ_CHARS, MAX_SEARCH_HITS, PageStatus, TEXT_CONTRACT,
};
use serde_json::{Value, json};

use crate::components::read_recorded_bounded;

pub(crate) fn parse(bytes: &[u8]) -> Result<DocumentText> {
    let document: DocumentText = serde_json::from_slice(bytes).map_err(|error| {
        anyhow!(
            "invalid {TEXT_CONTRACT} at line {}, column {}",
            error.line(),
            error.column()
        )
    })?;
    ensure!(document.version == 1, "unsupported {TEXT_CONTRACT} version");
    ensure!(!document.pages.is_empty(), "document has no pages");
    for (index, page) in document.pages.iter().enumerate() {
        ensure!(
            page.page as usize == index + 1,
            "document pages must be consecutive starting at 1"
        );
        let valid_status = match page.status {
            PageStatus::Text => !page.text.trim().is_empty(),
            PageStatus::NoText => page.text.is_empty(),
        };
        ensure!(
            valid_status,
            "page {} text disagrees with its status",
            page.page
        );
        if let Some(spans) = &page.spans {
            let length = page.text.chars().count();
            for span in spans {
                let [left, top, right, bottom] = span.bbox;
                ensure!(
                    span.start < span.end && span.end <= length,
                    "invalid text span on page {}",
                    page.page
                );
                ensure!(
                    span.bbox
                        .iter()
                        .all(|coordinate| (0.0..=1.0).contains(coordinate))
                        && left < right
                        && top < bottom
                        && (0.0..=1.0).contains(&span.confidence),
                    "invalid OCR box or confidence on page {}",
                    page.page
                );
            }
        }
    }
    Ok(document)
}

pub(crate) fn read(state: &Path, db: &Connection, args: ArtifactReadArgs) -> Result<Value> {
    ensure_argument!(
        (1..=MAX_READ_CHARS).contains(&args.length),
        "length must be between 1 and {MAX_READ_CHARS}"
    );
    let page_index = args
        .page
        .checked_sub(1)
        .context("page must be at least 1")? as usize;
    let bytes = read_recorded_bounded(
        state,
        db,
        &args.digest,
        cruntime::vact::DEFAULT_LIMITS.maximum_output_bytes,
    )?;
    let document = parse(&bytes).map_err(|error| {
        anyhow!(
            "{} is not extracted text ({error}). For a PDF or web page, call a document \
             extraction tool with this digest as its input, then read the digest it outputs",
            args.digest
        )
    })?;
    let page = document
        .pages
        .get(page_index)
        .with_context(|| format!("document has no page {}", args.page))?;
    let mut characters = page.text.chars();
    if let Some(previous) = args.offset.checked_sub(1) {
        ensure_argument!(
            characters.nth(previous).is_some(),
            "offset exceeds page length"
        );
    }
    let text: String = characters.by_ref().take(args.length).collect();
    let end = args.offset + text.chars().count();
    let next_offset = characters.next().map(|_| end);

    let citation = args.extraction_attempt_id.map(|attempt| -> Result<Value> {
        let source_digest: String = db.query_row(
            "SELECT c.input_digest FROM component_calls c
             JOIN attempts a ON a.id=c.attempt_id
             WHERE a.id=?1 AND a.status='completed' AND EXISTS (
                 SELECT 1 FROM component_outputs o
                 WHERE o.attempt_id=c.attempt_id AND o.digest=?2 AND o.contract=?3
             )",
            params![attempt, args.digest, TEXT_CONTRACT],
            |row| row.get(0),
        ).optional()?.with_context(|| format!("completed extraction attempt {attempt} did not emit this {TEXT_CONTRACT} digest"))?;
        Ok(json!({
            "extraction_attempt_id": attempt, "text_digest": args.digest,
            "source_digest": source_digest, "page": args.page, "start": args.offset, "end": end,
        }))
    }).transpose()?;

    Ok(json!({
        "text_digest": args.digest, "page": args.page, "status": page.status,
        "start": args.offset, "end": end, "next_offset": next_offset, "text": text,
        "citation": citation,
    }))
}

/// The most one search scans. A larger thread fails instead of being searched
/// in part, so "no hits" always means the whole thread was read.
#[derive(Clone, Copy)]
pub(crate) struct SearchLimits {
    pub documents: usize,
    pub bytes: u64,
}

pub(crate) const SEARCH_LIMITS: SearchLimits = SearchLimits {
    documents: 500,
    bytes: 64 * 1024 * 1024,
};

/// Bounds a compiled pattern, and with it the cost of matching each character.
const MAX_PATTERN_BYTES: usize = 256 * 1024;
const SNIPPET_LEAD_CHARS: usize = 60;
const MAX_SNIPPET_CHARS: usize = 200;

/// A snippet starting a little before `from`, with each run of whitespace
/// shown as one space, and the byte of the page where it stops.
fn snippet(text: &str, from: usize) -> (String, usize) {
    let lead = text[..from]
        .char_indices()
        .rev()
        .nth(SNIPPET_LEAD_CHARS - 1)
        .map_or(0, |(index, _)| index);
    let (mut shown, mut length, mut end) = (String::new(), 0, lead);
    for (index, character) in text[lead..].char_indices() {
        if length == MAX_SNIPPET_CHARS {
            break;
        }
        if !character.is_whitespace() {
            shown.push(character);
            length += 1;
        } else if !shown.is_empty() && !shown.ends_with(' ') {
            shown.push(' ');
            length += 1;
        }
        end = lead + index + character.len_utf8();
    }
    shown.truncate(shown.trim_end().len());
    (shown, end)
}

pub(crate) struct Search {
    /// What the caller sees.
    pub result: Value,
    /// What only the receipt keeps: the scope, inputs, and limits.
    pub record: Value,
}

fn pattern(query: &str, is_regex: bool) -> Result<Regex> {
    ensure_argument!(
        !query.trim().is_empty() && query.chars().count() <= MAX_QUERY_CHARS,
        "query must be 1 to {MAX_QUERY_CHARS} characters and not only spaces"
    );
    // Extracted text wraps lines wherever the source did, so the words of a
    // literal query may be separated by any whitespace.
    let expression = if is_regex {
        query.to_owned()
    } else {
        query
            .split_whitespace()
            .map(regex::escape)
            .collect::<Vec<_>>()
            .join(r"\s+")
    };
    RegexBuilder::new(&expression)
        .case_insensitive(true)
        .multi_line(true)
        .size_limit(MAX_PATTERN_BYTES)
        .build()
        .map_err(|error| InvalidArguments(format!("invalid regular expression: {error}")).into())
}

/// `scope` is the calling run's thread, or `None` for an operator.
pub(crate) fn search(
    state: &Path,
    db: &Connection,
    args: ArtifactSearchArgs,
    scope: Option<i64>,
    limits: SearchLimits,
) -> Result<Search> {
    let limit = args.limit.unwrap_or(DEFAULT_SEARCH_HITS);
    ensure_argument!(
        (1..=MAX_SEARCH_HITS).contains(&limit),
        "limit must be between 1 and {MAX_SEARCH_HITS}"
    );
    let pattern = pattern(&args.query, args.regex)?;
    let thread = match scope {
        Some(own) => {
            ensure_scope!(
                args.thread.is_none_or(|thread| thread == own),
                "artifact_search is scoped to the active thread"
            );
            own
        }
        None => {
            let thread = args
                .thread
                .ok_or_else(|| InvalidArguments("name the thread to search".into()))?;
            ensure_argument!(
                db.prepare("SELECT 1 FROM threads WHERE id=?1")?
                    .exists([thread])?,
                "there is no thread {thread}"
            );
            thread
        }
    };

    // Extracting the same source again adds nothing to find: keep the first
    // attempt for each (source, text). Different sources with identical text
    // stay separate, because each is its own citation.
    let mut rows = db.prepare(
        "SELECT c.attempt_id, c.input_digest, o.digest, o.bytes
         FROM component_outputs o
         JOIN component_calls c ON c.attempt_id=o.attempt_id
         JOIN attempts a ON a.id=c.attempt_id
         JOIN runs r ON r.id=a.run_id
         WHERE r.thread_id=?1 AND a.status='completed' AND o.contract=?2
         ORDER BY c.attempt_id, o.ordinal",
    )?;
    let mut seen = HashSet::new();
    let mut documents = Vec::new();
    let mut bytes = 0u64;
    for row in rows.query_map(params![thread, TEXT_CONTRACT], |row| {
        Ok((
            row.get::<_, i64>(0)?,
            row.get::<_, String>(1)?,
            row.get::<_, String>(2)?,
            row.get::<_, u64>(3)?,
        ))
    })? {
        let (attempt, source, text, size) = row?;
        let named = args
            .digest
            .as_ref()
            .is_none_or(|d| *d == source || *d == text)
            && args.extraction_attempt_id.is_none_or(|a| a == attempt);
        if named && seen.insert((source.clone(), text.clone())) {
            bytes = bytes.saturating_add(size);
            documents.push((attempt, source, text));
        }
    }
    ensure_argument!(
        !documents.is_empty() || (args.digest.is_none() && args.extraction_attempt_id.is_none()),
        "thread {thread} has no extracted document matching that digest or extraction attempt"
    );
    ensure!(
        documents.len() <= limits.documents && bytes <= limits.bytes,
        "thread {thread} holds {} documents ({bytes} bytes of text), more than one search scans \
         ({} documents, {} bytes); nothing was searched",
        documents.len(),
        limits.documents,
        limits.bytes
    );

    let mut hits: Vec<Value> = Vec::new();
    let mut has_more = false;
    let (mut pages, mut pages_without_text) = (0usize, 0usize);
    for (attempt, source, text) in &documents {
        let content = read_recorded_bounded(
            state,
            db,
            text,
            cruntime::vact::DEFAULT_LIMITS.maximum_output_bytes,
        )?;
        for page in parse(&content)?.pages {
            pages += 1;
            pages_without_text += usize::from(matches!(page.status, PageStatus::NoText));
            if has_more {
                continue;
            }
            // Offsets are Unicode scalar values, counted forward from the
            // previous match.
            let (mut counted_bytes, mut counted_chars) = (0, 0);
            // Where the last snippet of this page stops.
            let mut shown = 0;
            for found in pattern.find_iter(&page.text).filter(|m| !m.is_empty()) {
                if found.end() <= shown
                    && let Some(last) = hits.last_mut()
                {
                    last["matches"] = json!(last["matches"].as_u64().unwrap_or(1) + 1);
                    continue;
                }
                if hits.len() == limit {
                    has_more = true;
                    break;
                }
                counted_chars += page.text[counted_bytes..found.start()].chars().count();
                counted_bytes = found.start();
                let (snippet, end) = snippet(&page.text, found.start());
                shown = end;
                hits.push(json!({
                    "location": {
                        "extraction_attempt_id": attempt, "text_digest": text,
                        "source_digest": source, "page": page.page,
                        "start": counted_chars,
                        "end": counted_chars + found.as_str().chars().count(),
                    },
                    "snippet": snippet,
                    "matches": 1,
                }));
            }
        }
    }

    let mut attempts: Vec<i64> = documents.iter().map(|document| document.0).collect();
    attempts.dedup();
    Ok(Search {
        result: json!({
            "thread": thread, "regex": args.regex, "case_sensitive": false,
            "hits": hits, "has_more": has_more,
            "coverage": {
                "documents": documents.len(), "pages": pages,
                "pages_without_text": pages_without_text,
            },
        }),
        record: json!({
            "thread": thread, "extraction_attempts": attempts, "text_bytes": bytes,
            "limits": {"hits": limit, "documents": limits.documents, "bytes": limits.bytes},
        }),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn document_contract_rejects_invalid_pages_and_spans() {
        let mut document = json!({"version": 1, "pages": [
            {"page": 1, "text": "Café", "status": "text", "spans": [
                {"start": 0, "end": 4, "bbox": [0.1, 0.1, 0.4, 0.2], "confidence": 0.8}
            ]},
            {"page": 2, "text": "", "status": "no_text"}
        ]});
        let validate = |value: &Value| parse(value.to_string().as_bytes()).map(|_| ());
        assert!(validate(&document).is_ok());
        document["pages"][1]["page"] = json!(3);
        assert!(
            validate(&document)
                .unwrap_err()
                .to_string()
                .contains("consecutive")
        );
        document["pages"][1]["page"] = json!(2);
        document["pages"][1]["text"] = json!("visible");
        assert!(
            validate(&document)
                .unwrap_err()
                .to_string()
                .contains("status")
        );
        document["pages"][1]["text"] = json!("");
        document["pages"][0]["spans"][0]["end"] = json!(5);
        assert!(
            validate(&document)
                .unwrap_err()
                .to_string()
                .contains("span")
        );
    }

    use crate::{Actor, Coordinator, Prompt, Run};
    use sact::Capability;
    use std::sync::Arc;

    fn wallace(c: &Coordinator, thread: Option<i64>) -> (Run, i64) {
        let (run, admission) = c
            .begin_prompt(
                Actor::Wallace,
                "look",
                false,
                &Prompt {
                    thread,
                    model: Some("test"),
                    preamble: "fixed",
                    rerun_of: None,
                },
            )
            .unwrap();
        (run, admission.thread)
    }

    /// Records an extraction the way a completed component call leaves it.
    fn extract(c: &Coordinator, dir: &Path, run: &Run, source: &str, pages: &[&str]) -> i64 {
        let add = |name: &str, content: &str| {
            let path = dir.join(name);
            std::fs::write(&path, content).unwrap();
            c.add_artifact(&path).unwrap()["digest"]
                .as_str()
                .unwrap()
                .to_owned()
        };
        let pages: Vec<Value> = pages
            .iter()
            .enumerate()
            .map(|(i, text)| {
                let status = if text.is_empty() { "no_text" } else { "text" };
                json!({"page": i + 1, "text": text, "status": status})
            })
            .collect();
        let input = add("source", source);
        let output = add("text", &json!({"version": 1, "pages": pages}).to_string());
        let db = c.lock().unwrap();
        db.execute(
            "INSERT OR IGNORE INTO component_releases(id, component_id, version, tool, abi,
                effect, descriptor_digest, artifact_digest, wit_digest, signing_key_id,
                signing_public_key, release, approved_by, approved_at)
             VALUES(1,'test.text','1','t','a','derive_artifact',?1,?1,?1,'k','p','{}','t','now')",
            [&input],
        )
        .unwrap();
        db.execute(
            "INSERT INTO attempts(run_id, capability, version, arguments, effect, status)
             VALUES(?1, 't', '1', '{}', 'derive_artifact', 'completed')",
            [run.id],
        )
        .unwrap();
        let attempt = db.last_insert_rowid();
        db.execute(
            "INSERT INTO component_calls(attempt_id, release_id, input_digest, input_bytes,
                input_contract) VALUES(?1, 1, ?2, 1, 'document.html')",
            params![attempt, input],
        )
        .unwrap();
        db.execute(
            "INSERT INTO component_outputs(attempt_id, ordinal, contract, digest, bytes,
                emitted_records)
             SELECT ?1, 0, ?2, digest, bytes, 1 FROM artifacts WHERE digest=?3",
            params![attempt, TEXT_CONTRACT, output],
        )
        .unwrap();
        attempt
    }

    fn find(c: &Coordinator, run: &Run, arguments: Value) -> Value {
        c.call(run, Capability::ArtifactSearch, arguments).unwrap()["result"].clone()
    }

    #[test]
    fn search_ignores_case_and_stays_in_its_thread() {
        let dir = tempfile::tempdir().unwrap();
        let c: Arc<Coordinator> = crate::thread_isolation::open(&dir.path().join("state")).unwrap();
        let (run, thread) = wallace(&c, None);
        let (other, other_thread) = wallace(&c, None);

        let text = "Café 𐐷 paid ACME\nHoldings $1,200.";
        let first = extract(&c, dir.path(), &run, "one", &[text, ""]);
        // The same source again adds no hits; another source with the same
        // text is its own citation.
        extract(&c, dir.path(), &run, "one", &[text, ""]);
        let second = extract(&c, dir.path(), &run, "two", &[text, ""]);
        extract(
            &c,
            dir.path(),
            &other,
            "three",
            &["acme holdings elsewhere"],
        );

        let found = find(&c, &run, json!({"query": "acme holdings"}));
        let hits = found["hits"].as_array().unwrap();
        let attempts: Vec<_> = hits
            .iter()
            .map(|h| h["location"]["extraction_attempt_id"].as_i64().unwrap())
            .collect();
        assert_eq!(attempts, [first, second]);
        assert_eq!(
            found["coverage"],
            json!({"documents": 2, "pages": 4, "pages_without_text": 2})
        );

        // A hit's location reopens exactly the matched text, past non-ASCII.
        let at = &hits[0]["location"];
        let (start, end) = (at["start"].as_u64().unwrap(), at["end"].as_u64().unwrap());
        let read = c
            .call(
                &run,
                Capability::ArtifactRead,
                json!({"digest": at["text_digest"], "page": at["page"], "offset": start,
                       "length": end - start, "extraction_attempt_id": first}),
            )
            .unwrap();
        assert_eq!(read["result"]["text"], "ACME\nHoldings");
        assert_eq!(
            read["result"]["citation"]["source_digest"],
            at["source_digest"]
        );

        let regex = find(
            &c,
            &run,
            json!({"query": r"\$[\d,]+", "regex": true, "limit": 1}),
        );
        assert!(
            regex["hits"][0]["snippet"]
                .as_str()
                .unwrap()
                .contains("$1,200")
        );
        assert_eq!(regex["has_more"], true);
        // Literal text is never read as a pattern.
        assert_eq!(find(&c, &run, json!({"query": "a.me"}))["hits"], json!([]));
        assert_eq!(
            find(&c, &run, json!({"query": "x*", "regex": true}))["hits"],
            json!([])
        );

        for (arguments, message) in [
            (
                json!({"query": "("  , "regex": true}),
                "invalid regular expression",
            ),
            (json!({"query": "  "}), "not only spaces"),
            (json!({"query": "acme", "limit": 21}), "limit must be"),
            (
                json!({"query": "acme", "thread": other_thread}),
                "active thread",
            ),
        ] {
            let error = c
                .call(&run, Capability::ArtifactSearch, arguments)
                .unwrap_err();
            assert!(format!("{error:#}").contains(message), "{error:#}");
        }

        // An operator names the thread.
        let human = c.begin(Actor::Human, "artifact_search", false).unwrap();
        let named = find(&c, &human, json!({"query": "acme", "thread": thread}));
        assert_eq!(named["hits"].as_array().unwrap().len(), 2);
        assert!(
            c.call(&human, Capability::ArtifactSearch, json!({"query": "acme"}))
                .is_err()
        );

        // The receipt keeps what was scanned; the response does not.
        assert!(found.get("extraction_attempts").is_none());
        let receipt: String = c
            .lock()
            .unwrap()
            .query_row(
                "SELECT output FROM attempts WHERE capability='artifact_search'
                 AND status='completed' ORDER BY id LIMIT 1",
                [],
                |row| row.get(0),
            )
            .unwrap();
        let receipt: Value = serde_json::from_str(&receipt).unwrap();
        assert_eq!(receipt["search"]["thread"], thread);
        assert_eq!(
            receipt["search"]["extraction_attempts"],
            json!([first, second])
        );

        // Matches that one snippet shows are one hit, on one line, and a
        // search can be held to one document.
        let (long, long_thread) = wallace(&c, None);
        let packed = format!("Acme\n\n \n Acme  ACME {} acme", "x ".repeat(200));
        let filing = extract(&c, dir.path(), &long, "filing", &[&packed]);
        extract(&c, dir.path(), &long, "exhibit", &["acme"]);
        let all = find(&c, &long, json!({"query": "acme"}));
        assert_eq!(all["hits"].as_array().unwrap().len(), 3);
        assert_eq!(all["hits"][0]["matches"], 3);
        assert!(
            all["hits"][0]["snippet"]
                .as_str()
                .unwrap()
                .starts_with("Acme Acme ACME x")
        );
        let source = all["hits"][0]["location"]["source_digest"].clone();
        for filter in [
            json!({"query": "acme", "extraction_attempt_id": filing}),
            json!({"query": "acme", "digest": source}),
            json!({"query": "acme", "digest": all["hits"][0]["location"]["text_digest"]}),
        ] {
            let one = find(&c, &long, filter);
            assert_eq!(one["coverage"]["documents"], 1);
            assert_eq!(one["hits"].as_array().unwrap().len(), 2);
        }
        let none = c
            .call(
                &long,
                Capability::ArtifactSearch,
                json!({"query": "acme", "extraction_attempt_id": first, "thread": long_thread}),
            )
            .unwrap_err();
        assert!(
            format!("{none:#}").contains("no extracted document"),
            "{none:#}"
        );

        // Only the digest and page are needed, and a file that was never
        // extracted says what to do about it.
        let read = |digest: &Value| {
            c.call(
                &run,
                Capability::ArtifactRead,
                json!({"digest": digest, "page": 1}),
            )
        };
        assert_eq!(
            read(&at["text_digest"]).unwrap()["result"]["text"],
            "Café 𐐷 paid ACME\nHoldings $1,200."
        );
        let error = read(&at["source_digest"]).unwrap_err();
        assert!(
            format!("{error:#}").contains("extraction tool"),
            "{error:#}"
        );

        // Over budget, nothing is searched.
        let args: ArtifactSearchArgs = serde_json::from_value(json!({"query": "acme"})).unwrap();
        let db = c.lock().unwrap();
        let error = search(
            &dir.path().join("state"),
            &db,
            args,
            Some(thread),
            SearchLimits {
                documents: 1,
                bytes: u64::MAX,
            },
        )
        .err()
        .unwrap();
        assert!(error.to_string().contains("nothing was searched"));
    }
}
