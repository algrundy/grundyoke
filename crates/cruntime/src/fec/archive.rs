use std::fs::{self, File};
use std::io::{Read, Seek, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

use anyhow::{Context, Result, ensure};
use regex::Regex;
use reqwest::blocking::Client;
use sact::{Archive, Dataset, Source};
use sha2::{Digest, Sha256};
use tempfile::NamedTempFile;
use zip::ZipArchive;

const ORIGIN: &str = "https://www.fec.gov";
const CATALOG: &str = "https://www.fec.gov/data/browse-data/?tab=bulk-data";
const FEC_BULK_BUCKET: &str =
    "cg-519a459a-0ea3-42c2-b7bc-fa1143481f74.s3-us-gov-west-1.amazonaws.com";
const MAX_CATALOG_BYTES: u64 = 4 * 1024 * 1024;
pub(super) const MAX_MEMBER_BYTES: u64 = 128 * 1024 * 1024 * 1024;

/// Where the FEC publishes one dataset. This is the FEC tooling's knowledge
/// of the bulk catalog's layout; a changed layout is a visible failure.
pub struct Spec {
    /// Archive name prefix: `<prefix><yy>.zip`.
    pub prefix: &'static str,
    /// The single data member inside each archive.
    pub member: &'static str,
    /// Path of the official file description page under the FEC origin.
    pub description: &'static str,
    /// Header file name under `bulk-downloads/data_dictionaries/`.
    pub header: &'static str,
}

pub fn spec(dataset: Dataset) -> Spec {
    match dataset {
        Dataset::IndividualContributions => Spec {
            prefix: "indiv",
            member: "itcont.txt",
            description: "/campaign-finance-data/contributions-individuals-file-description/",
            header: "indiv_header_file.csv",
        },
        Dataset::CommitteeMaster => Spec {
            prefix: "cm",
            member: "cm.txt",
            description: "/campaign-finance-data/committee-master-file-description/",
            header: "cm_header_file.csv",
        },
    }
}

impl Spec {
    pub fn description_url(&self) -> String {
        format!("{ORIGIN}{}", self.description)
    }

    pub fn header_key(&self) -> String {
        format!("/bulk-downloads/data_dictionaries/{}", self.header)
    }
}

/// Links the official catalog gives for one dataset.
#[derive(Debug, serde::Serialize)]
pub struct Catalog {
    pub dataset: Dataset,
    pub description_url: Option<String>,
    pub header_url: Option<String>,
    pub archives: Vec<Archive>,
}

pub(super) fn client(timeout: Duration, redirect: reqwest::redirect::Policy) -> Result<Client> {
    Ok(Client::builder()
        .user_agent("Grundyoke/0.1 (public FEC bulk data importer)")
        .connect_timeout(Duration::from_secs(20))
        .timeout(timeout)
        .redirect(redirect)
        .build()?)
}

pub fn search(dataset: Dataset, cycle: Option<u16>) -> Result<Catalog> {
    let spec = spec(dataset);
    let client = client(Duration::from_secs(45), reqwest::redirect::Policy::none())?;
    let response = client.get(CATALOG).send()?.error_for_status()?;
    ensure!(
        response.status().is_success(),
        "FEC catalog did not return data"
    );
    let mut html = String::new();
    response
        .take(MAX_CATALOG_BYTES + 1)
        .read_to_string(&mut html)?;
    ensure!(
        html.len() as u64 <= MAX_CATALOG_BYTES,
        "FEC catalog exceeded the size limit"
    );

    let links = Regex::new(&format!(
        r#"href="(/files/bulk-downloads/([0-9]{{4}})/{}[0-9]{{2}}\.zip)""#,
        spec.prefix
    ))?;
    let mut results: Vec<_> = links
        .captures_iter(&html)
        .map(|captures| {
            let year = captures[2].parse::<u16>()?;
            Ok(Archive {
                cycle: year,
                url: format!("{ORIGIN}{}", &captures[1]),
            })
        })
        .collect::<Result<_>>()?;
    ensure!(
        !results.is_empty(),
        "official FEC catalog contains no recognizable {} links",
        dataset.name()
    );
    results.sort_unstable_by_key(|archive| std::cmp::Reverse(archive.cycle));
    results.dedup_by_key(|archive| archive.cycle);
    results.retain(|archive| cycle.is_none_or(|year| archive.cycle == year));
    // The catalog links the documentation; record what it actually offers.
    let linked = |path: &str| {
        html.contains(&format!("href=\"{path}\""))
            .then(|| format!("{ORIGIN}{path}"))
    };
    Ok(Catalog {
        dataset,
        description_url: linked(spec.description),
        header_url: linked(&format!("/files{}", spec.header_key())),
        archives: results,
    })
}

/// Fetches an object from the FEC bulk area. The only redirect followed is
/// one hop to the same key in the FEC's current bulk bucket.
pub(super) fn bulk_get(key: String, timeout: Duration) -> Result<reqwest::blocking::Response> {
    let url = format!("{ORIGIN}/files{key}");
    let redirect = reqwest::redirect::Policy::custom(move |attempt| {
        let target = attempt.url();
        if attempt.previous().len() == 1
            && target.scheme() == "https"
            && target.host_str() == Some(FEC_BULK_BUCKET)
            && target.port().is_none()
            && target.path() == key
            && target.query().is_none()
        {
            attempt.follow()
        } else {
            attempt.error("FEC redirect left the expected bulk-download location")
        }
    });
    let client = client(timeout, redirect)?;
    Ok(client.get(&url).send()?.error_for_status()?)
}

pub fn download(directory: &Path, dataset: Dataset, cycle: u16, max_bytes: u64) -> Result<Source> {
    ensure!(
        cycle >= 1980 && cycle.is_multiple_of(2),
        "provide an even election-cycle end year from 1980 onward"
    );
    let spec = spec(dataset);
    let key = format!(
        "/bulk-downloads/{cycle}/{}{:02}.zip",
        spec.prefix,
        cycle % 100
    );
    let url = format!("{ORIGIN}/files{key}");
    let response = bulk_get(key, Duration::from_secs(30 * 60))?;
    ensure!(
        response.status() == reqwest::StatusCode::OK,
        "expected a complete FEC archive"
    );
    let length = response.content_length();
    ensure!(
        length.is_none_or(|length| length <= max_bytes),
        "FEC archive exceeds the configured download limit"
    );

    fs::create_dir_all(directory)?;
    let mut temp = NamedTempFile::new_in(directory)?;
    let mut reader = response.take(max_bytes + 1);
    let (bytes, sha256) = hash_copy(&mut reader, temp.as_file_mut())?;
    ensure!(
        bytes <= max_bytes,
        "FEC archive exceeds the configured download limit"
    );
    ensure!(
        length.is_none_or(|length| length == bytes),
        "incomplete FEC archive"
    );

    let mut zip = ZipArchive::new(temp.reopen()?).context("FEC response is not a ZIP archive")?;
    let member = member_name(&mut zip, dataset)?;
    temp.as_file().sync_all()?;
    let path = source_path(directory, &sha256);
    if let Err(error) = temp.persist_noclobber(&path) {
        if error.error.kind() != std::io::ErrorKind::AlreadyExists {
            return Err(error.into());
        }
        let mut existing = File::open(&path)?;
        verify(&mut existing, &sha256, bytes)?;
    }
    File::open(directory)?.sync_all()?;
    Ok(Source {
        dataset,
        cycle,
        sha256,
        url,
        bytes,
        member,
    })
}

/// The uncompressed size of the retained member, from the ZIP's directory.
/// (Not in `lines.rs`: that file's digest is the normalizer revision.)
pub fn member_bytes(directory: &Path, source: &Source) -> Result<u64> {
    let mut zip = ZipArchive::new(File::open(source_path(directory, &source.sha256))?)?;
    Ok(zip.by_name(&source.member)?.size())
}

pub(super) fn member_name(zip: &mut ZipArchive<File>, dataset: Dataset) -> Result<String> {
    let expected = spec(dataset).member;
    let mut names = zip
        .file_names()
        .filter(|name| name.eq_ignore_ascii_case(expected));
    let name = names
        .next()
        .with_context(|| format!("FEC ZIP has no {expected} member"))?
        .to_owned();
    ensure!(
        names.next().is_none(),
        "FEC ZIP has ambiguous {expected} members"
    );
    drop(names);
    let file = zip.by_name(&name)?;
    ensure!(
        file.is_file() && file.size() <= MAX_MEMBER_BYTES,
        "FEC ZIP member exceeds the size limit or is not a file"
    );
    Ok(name)
}

pub(super) fn source_path(directory: &Path, digest: &str) -> PathBuf {
    directory.join(format!("{digest}.zip"))
}

pub(super) fn verify(file: &mut File, expected_digest: &str, bytes: u64) -> Result<()> {
    ensure!(
        file.metadata()?.len() == bytes,
        "retained archive byte count changed"
    );
    let (_, digest) = hash_copy(file, &mut std::io::sink())?;
    ensure!(
        digest == expected_digest,
        "retained archive SHA-256 changed"
    );
    file.rewind()?;
    Ok(())
}

fn hash_copy(reader: &mut impl Read, writer: &mut impl Write) -> Result<(u64, String)> {
    let mut hash = Sha256::new();
    let mut buffer = [0; 64 * 1024];
    let mut bytes = 0;
    loop {
        let read = reader.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        hash.update(&buffer[..read]);
        writer.write_all(&buffer[..read])?;
        bytes += read as u64;
    }
    Ok((bytes, format!("{:x}", hash.finalize())))
}
