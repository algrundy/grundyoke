//! Official FEC file documentation: the description page and header file.
//!
//! `fetch` acquires the bytes; CPM retains them by digest. `parse` reads the
//! retained bytes, so the documented fields can always be re-derived from
//! the evidence a definition cites, never from a later copy of the page.

use std::io::Read;
use std::time::Duration;

use anyhow::{Context, Result, bail, ensure};
use regex::Regex;
use sact::Dataset;
use serde::Serialize;

use super::archive::{bulk_get, client, spec};

const MAX_PAGE_BYTES: u64 = 2 * 1024 * 1024;
const MAX_HEADER_BYTES: u64 = 64 * 1024;
const DESCRIPTION_CHARS: usize = 160;

pub struct Fetched {
    pub description_url: String,
    pub description: Vec<u8>,
    pub header_url: String,
    pub header: Vec<u8>,
}

pub fn fetch(dataset: Dataset) -> Result<Fetched> {
    let spec = spec(dataset);
    let description_url = spec.description_url();
    let response = client(Duration::from_secs(45), reqwest::redirect::Policy::none())?
        .get(&description_url)
        .send()?
        .error_for_status()?;
    ensure!(
        response.status() == reqwest::StatusCode::OK,
        "FEC description page did not return content"
    );
    let description = read_capped(response, MAX_PAGE_BYTES, "description page")?;

    let key = spec.header_key();
    let header_url = format!("https://www.fec.gov/files{key}");
    let response = bulk_get(key, Duration::from_secs(45))?;
    ensure!(
        response.status() == reqwest::StatusCode::OK,
        "FEC header file did not return content"
    );
    let header = read_capped(response, MAX_HEADER_BYTES, "header file")?;
    Ok(Fetched {
        description_url,
        description,
        header_url,
        header,
    })
}

fn read_capped(response: reqwest::blocking::Response, max: u64, what: &str) -> Result<Vec<u8>> {
    let mut bytes = Vec::new();
    response.take(max + 1).read_to_end(&mut bytes)?;
    ensure!(
        bytes.len() as u64 <= max,
        "FEC {what} exceeded the size limit"
    );
    Ok(bytes)
}

/// A field as the official documentation describes it.
#[derive(Debug, Clone, Serialize)]
pub struct DocumentedField {
    pub position: u32,
    /// Column name, as in the header file.
    pub name: String,
    /// Human-readable field name from the description page.
    pub title: String,
    pub nullable: bool,
    /// Data type text exactly as documented, such as `VARCHAR2(9)`.
    pub data_type: String,
    /// The documented description, shortened for display.
    pub description: String,
    #[serde(skip)]
    pub parsed: DocType,
    /// Whether the documentation says values are unique.
    #[serde(skip)]
    pub documented_unique: bool,
}

/// The documented type, as far as this tooling understands it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DocType {
    /// VARCHAR2 with every width the documentation allows.
    Varchar(Vec<u32>),
    Number {
        precision: u32,
        scale: u32,
    },
    /// DATE whose field name documents the MMDDYYYY layout.
    DateMmddyyyy,
    Unknown,
}

#[derive(Debug, Clone, Serialize)]
pub struct Documentation {
    pub header: Vec<String>,
    pub fields: Vec<DocumentedField>,
}

/// Parses the retained header file and description page and checks that
/// they describe the same fields in the same order.
pub fn parse(header: &[u8], description: &[u8]) -> Result<Documentation> {
    let header_text = std::str::from_utf8(header).context("FEC header file is not UTF-8")?;
    let header: Vec<String> = header_text
        .trim_start_matches('\u{feff}')
        .lines()
        .next()
        .context("FEC header file is empty")?
        .split(',')
        .map(|name| name.trim().to_owned())
        .collect();
    ensure!(
        header.iter().all(|name| !name.is_empty()),
        "FEC header file has an empty column name"
    );

    let page = String::from_utf8_lossy(description);
    let table = Regex::new(r"(?is)<table.*?</table>")?
        .find(&page)
        .context("FEC description page has no field table")?
        .as_str();
    let row_pattern = Regex::new(r"(?is)<tr.*?</tr>")?;
    let cell_pattern = Regex::new(r"(?is)<t[dh][^>]*>(.*?)</t[dh]>")?;
    let tag = Regex::new(r"(?s)<[^>]+>")?;
    let rows: Vec<Vec<String>> = row_pattern
        .find_iter(table)
        .map(|row| {
            cell_pattern
                .captures_iter(row.as_str())
                .map(|cell| clean(&tag.replace_all(&cell[1], " ")))
                .collect()
        })
        .filter(|cells: &Vec<String>| !cells.is_empty())
        .collect();
    let (titles, rows) = rows
        .split_first()
        .context("FEC field table has no header row")?;
    let column = |label: &str| {
        titles
            .iter()
            .position(|title| title.eq_ignore_ascii_case(label))
            .with_context(|| format!("FEC field table has no {label:?} column"))
    };
    let (name, title, position, null, data_type, text) = (
        column("Column name")?,
        column("Field name")?,
        column("Position")?,
        column("Null")?,
        column("Data type")?,
        column("Description")?,
    );
    let mut fields = Vec::new();
    for cells in rows {
        let cell = |index: usize| cells.get(index).map(String::as_str).unwrap_or("");
        let nullable = match cell(null) {
            "Y" => true,
            "N" => false,
            other => bail!("{}: unrecognized Null value {other:?}", cell(name)),
        };
        let description = cell(text).to_owned();
        let documented_unique = description.to_ascii_lowercase().contains("unique");
        fields.push(DocumentedField {
            position: cell(position)
                .parse()
                .with_context(|| format!("{}: unreadable position", cell(name)))?,
            name: cell(name).to_owned(),
            title: cell(title).to_owned(),
            nullable,
            data_type: cell(data_type).to_owned(),
            parsed: doc_type(cell(data_type), cell(title)),
            description: shorten(&description),
            documented_unique,
        });
    }
    ensure!(
        fields.len() == header.len(),
        "the header file has {} fields but the description documents {}",
        header.len(),
        fields.len()
    );
    for (index, (field, name)) in fields.iter().zip(&header).enumerate() {
        ensure!(
            field.position as usize == index + 1 && &field.name == name,
            "description field {} ({}) does not match header field {} ({name})",
            field.position,
            field.name,
            index + 1
        );
    }
    Ok(Documentation { header, fields })
}

fn doc_type(data_type: &str, title: &str) -> DocType {
    let upper = data_type.to_ascii_uppercase();
    let widths: Vec<u32> = Regex::new(r"VARCHAR2\s*\(\s*(\d+)\s*\)")
        .expect("valid pattern")
        .captures_iter(&upper)
        .filter_map(|captures| captures[1].parse().ok())
        .collect();
    if !widths.is_empty() {
        return DocType::Varchar(widths);
    }
    if let Some(captures) = Regex::new(r"^NUMBER\s*\(\s*(\d+)\s*(?:,\s*(\d+)\s*)?\)$")
        .expect("valid pattern")
        .captures(upper.trim())
    {
        return DocType::Number {
            precision: captures[1].parse().unwrap_or(0),
            scale: captures
                .get(2)
                .map_or(0, |scale| scale.as_str().parse().unwrap_or(0)),
        };
    }
    if upper.trim() == "DATE" && title.to_ascii_uppercase().contains("MMDDYYYY") {
        return DocType::DateMmddyyyy;
    }
    DocType::Unknown
}

fn clean(html: &str) -> String {
    let mut text = html.to_owned();
    for (entity, value) in [
        ("&nbsp;", " "),
        ("&quot;", "\""),
        ("&#39;", "'"),
        ("&#x27;", "'"),
        ("&rsquo;", "'"),
        ("&lt;", "<"),
        ("&gt;", ">"),
        ("&amp;", "&"),
    ] {
        text = text.replace(entity, value);
    }
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn shorten(text: &str) -> String {
    if text.chars().count() <= DESCRIPTION_CHARS {
        return text.to_owned();
    }
    let short: String = text.chars().take(DESCRIPTION_CHARS).collect();
    format!("{short}…")
}

#[cfg(test)]
mod tests {
    use super::*;

    const PAGE: &str = r#"<html><table class="simple-table"><thead><tr><th>Column name</th><th>Field name</th><th>Position</th><th>Null</th><th>Data type</th><th>Description</th><th>Example data</th></tr></thead>
<tbody><tr><td>CMTE_ID</td><td>Committee identification</td><td>1</td><td>N</td><td>VARCHAR2(9)</td><td>Committee IDs are unique &amp; stable.</td><td>C00100005</td></tr>
<tr><td>AMT</td><td>Amount</td><td>2</td><td>Y</td><td>NUMBER (14,2)</td><td></td><td>1.00</td></tr>
<tr><td>DT</td><td>Date (MMDDYYYY)</td><td>3</td><td>Y</td><td>DATE</td><td></td><td>01011980</td></tr>
<tr><td>IMG</td><td>Image</td><td>4</td><td>Y</td><td>VARCHAR2 (11) or VARCHAR2(18)</td><td></td><td></td></tr></tbody></table></html>"#;

    #[test]
    fn documentation_is_parsed_from_retained_bytes() -> Result<()> {
        let docs = parse(b"CMTE_ID,AMT,DT,IMG\n", PAGE.as_bytes())?;
        assert_eq!(docs.fields[0].parsed, DocType::Varchar(vec![9]));
        assert!(!docs.fields[0].nullable && docs.fields[0].documented_unique);
        assert_eq!(
            docs.fields[0].description,
            "Committee IDs are unique & stable."
        );
        assert_eq!(
            docs.fields[1].parsed,
            DocType::Number {
                precision: 14,
                scale: 2
            }
        );
        assert_eq!(docs.fields[2].parsed, DocType::DateMmddyyyy);
        assert_eq!(docs.fields[3].parsed, DocType::Varchar(vec![11, 18]));
        assert!(parse(b"CMTE_ID,AMT,IMG,DT\n", PAGE.as_bytes()).is_err());
        Ok(())
    }
}
