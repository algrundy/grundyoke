//! The line normalizer for retained FEC bulk archives.
//!
//! A record is one physical line of the archive's data member: the bytes up
//! to `\n`, without the `\n` and one trailing `\r`. A line is decoded as
//! UTF-8, or as Windows-1252 if it is not valid UTF-8, and split on `|`.
//! Values are kept verbatim; nothing is trimmed. Line numbers are one-based
//! physical lines, so a value can always be traced back to the archive.
//!
//! The normalizer revision is the SHA-256 of this file's source. Any change
//! here, including to comments, pins a new revision, and a publication
//! under it appends a new snapshot instead of returning an older receipt.

use std::fs::File;
use std::io::{BufRead, BufReader, Read};
use std::path::Path;
use std::sync::OnceLock;

use anyhow::{Result, ensure};
use sact::Source;
use sha2::{Digest, Sha256};
use zip::ZipArchive;

use super::archive::{MAX_MEMBER_BYTES, member_name, source_path, verify};

const MAX_LINE_BYTES: u64 = 16 * 1024;

pub fn revision() -> &'static str {
    static REVISION: OnceLock<String> = OnceLock::new();
    REVISION.get_or_init(|| {
        format!(
            "fec-pipe-lines@sha256:{:x}",
            Sha256::digest(include_str!("lines.rs"))
        )
    })
}

/// Visits physical lines from line 1, verifying the archive first. `visit`
/// returns false to stop. Returns the number of lines visited.
fn each_line(
    directory: &Path,
    source: &Source,
    mut visit: impl FnMut(u64, Vec<u8>) -> Result<bool>,
) -> Result<u64> {
    let mut file = File::open(source_path(directory, &source.sha256))?;
    verify(&mut file, &source.sha256, source.bytes)?;
    let mut zip = ZipArchive::new(file)?;
    ensure!(
        member_name(&mut zip, source.dataset)? == source.member,
        "retained archive member changed"
    );
    let mut input = BufReader::new(zip.by_name(&source.member)?);
    let mut number = 0;
    let mut expanded = 0;
    loop {
        let mut line = Vec::new();
        let size = (&mut input)
            .take(MAX_LINE_BYTES + 1)
            .read_until(b'\n', &mut line)?;
        if size == 0 {
            return Ok(number);
        }
        number += 1;
        ensure!(
            size as u64 <= MAX_LINE_BYTES,
            "{} line {number} exceeds the line size limit",
            source.member
        );
        expanded += size as u64;
        ensure!(
            expanded <= MAX_MEMBER_BYTES,
            "FEC member exceeds the expanded size limit"
        );
        if line.last() == Some(&b'\n') {
            line.pop();
        }
        if line.last() == Some(&b'\r') {
            line.pop();
        }
        if !visit(number, line)? {
            return Ok(number);
        }
    }
}

fn decode(line: &[u8]) -> String {
    match std::str::from_utf8(line) {
        Ok(text) => text.to_owned(),
        Err(_) => encoding_rs::WINDOWS_1252
            .decode_without_bom_handling(line)
            .0
            .into_owned(),
    }
}

/// Visits up to `limit` records as `(source_line, values)`.
pub fn each_record(
    directory: &Path,
    source: &Source,
    limit: Option<u64>,
    mut visit: impl FnMut(u64, Vec<String>) -> Result<()>,
) -> Result<u64> {
    let limit = limit.unwrap_or(u64::MAX);
    if limit == 0 {
        return Ok(0);
    }
    each_line(directory, source, |number, line| {
        visit(
            number,
            decode(&line).split('|').map(str::to_owned).collect(),
        )?;
        Ok(number < limit)
    })
}

/// Returns decoded physical lines `first..first+count`.
pub fn read_lines(
    directory: &Path,
    source: &Source,
    first: u64,
    count: u64,
) -> Result<Vec<(u64, String)>> {
    ensure!(first >= 1, "line numbers start at 1");
    let last = first + count - 1;
    let mut lines = Vec::new();
    each_line(directory, source, |number, line| {
        if number >= first {
            lines.push((number, decode(&line)));
        }
        Ok(number < last)
    })?;
    Ok(lines)
}
