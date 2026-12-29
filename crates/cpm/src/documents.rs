//! Validate normalized document artifacts and resolve citations through CPM's component receipts.

use crate::diagnostics::ensure_argument;
use std::path::Path;

use anyhow::{Context, Result, anyhow, ensure};
use rusqlite::{Connection, OptionalExtension, params};
use sact::document::{ArtifactReadArgs, DocumentText, MAX_READ_CHARS, PageStatus, TEXT_CONTRACT};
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
    let document = parse(&bytes)?;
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
}
