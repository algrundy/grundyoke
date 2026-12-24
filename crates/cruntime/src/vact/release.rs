//! Verification of signed Vact releases read from a local object directory.
//!
//! The wire format is `capability::release`, written by `grundyctl publish`. The keyring and digest checks were ported from Valle's
//! `vworker/src/adapters/cache/{keyring,aux}.rs`; the WIT and ABI checks match
//! `vworker/src/adapters/wasmtime.rs`. Nothing here touches durable state:
//! CPM decides whether a verified release is approved and records it.

use std::collections::HashMap;
use std::fs::File;
use std::io::Read;
use std::path::{Component as PathComponent, Path};

use anyhow::{Context, Result, ensure};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use ed25519_dalek::{Signature, Verifier, VerifyingKey};
use serde_json::Value;
use sha2::{Digest as _, Sha256};

use capability::release::{
    COMPONENT_DESCRIPTOR_PAYLOAD_KIND, COMPONENT_DESCRIPTOR_SCHEMA_VERSION, ComponentRelease,
    ContentDigest, DigestAlgorithm, IndexEntry, ObjectRef, SOURCE_INDEX_KIND, SignedObjectRef,
    SourceIndex, descriptor_signature_payload,
};

/// Largest single release object (descriptor, WIT, or component) accepted.
pub const MAX_RELEASE_OBJECT_BYTES: u64 = 64 * 1024 * 1024;

#[derive(serde::Deserialize)]
#[serde(untagged, deny_unknown_fields)]
enum Entry {
    Legacy(String),
    Named { name: String, public_key: String },
}

/// Manual registration may still use a bare base64 entry.
pub struct Keyring {
    keys: HashMap<String, (VerifyingKey, String, String)>,
}

impl Keyring {
    pub fn from_json(value: &str) -> Result<Self> {
        Self::parse(value, false)
    }

    pub fn source(value: &str) -> Result<Self> {
        Self::parse(value, true)
    }

    pub fn name(&self, id: &str) -> Result<&str> {
        Ok(&self.keys.get(id).context("unknown signing key")?.2)
    }

    fn parse(value: &str, named: bool) -> Result<Self> {
        let encoded: HashMap<String, Entry> = serde_json::from_str(value)?;
        ensure!(!encoded.is_empty(), "descriptor keyring is empty");
        let mut keys = HashMap::with_capacity(encoded.len());
        for (id, value) in encoded {
            ensure!(
                !id.is_empty()
                    && id
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-')),
                "descriptor key id `{id}` is empty or contains an unsupported character"
            );
            let (name, value) = match value {
                Entry::Legacy(key) => {
                    ensure!(!named, "source key {id} requires a name");
                    (id.clone(), key)
                }
                Entry::Named { name, public_key } => {
                    ensure!(
                        !name.trim().is_empty() && !name.chars().any(char::is_control),
                        "invalid name for key {id}"
                    );
                    (name, public_key)
                }
            };
            let bytes = STANDARD
                .decode(value.trim())
                .with_context(|| format!("invalid descriptor key `{id}`"))?;
            let bytes: [u8; 32] = bytes.try_into().map_err(|bytes: Vec<u8>| {
                anyhow::anyhow!(
                    "descriptor key `{id}` is {} bytes; Ed25519 keys are 32 bytes",
                    bytes.len()
                )
            })?;
            let key = VerifyingKey::from_bytes(&bytes)?;
            keys.insert(id, (key, STANDARD.encode(bytes), name));
        }
        Ok(Self { keys })
    }

    /// Verifies the signature and returns the base64 public key that matched.
    fn verify(&self, reference: &SignedObjectRef, kind: &str) -> Result<&str> {
        reference.validate()?;
        ensure!(reference.payload_kind == kind, "expected signed {kind}");
        ensure!(
            reference.schema_version == COMPONENT_DESCRIPTOR_SCHEMA_VERSION,
            "unsupported component descriptor schema version {}",
            reference.schema_version
        );
        let (key, encoded, _) = self.keys.get(&reference.signing_key_id).with_context(|| {
            format!(
                "descriptor signing key `{}` is not in the operator keyring",
                reference.signing_key_id
            )
        })?;
        let signature = Signature::from_slice(&reference.signature)?;
        key.verify(&descriptor_signature_payload(reference)?, &signature)
            .context("signature does not verify")?;
        Ok(encoded)
    }
}

/// A release whose signature, descriptor, WIT, and component bytes have all
/// been checked. The bytes are retained so CPM can store exactly what was
/// verified.
pub struct VerifiedRelease {
    pub release: ComponentRelease,
    pub signing_public_key: String,
    pub descriptor_bytes: Vec<u8>,
    pub wit_bytes: Vec<u8>,
    pub component_bytes: Vec<u8>,
}

/// Verifies a `grundyctl` release against objects laid out by object key
/// under `objects` (the directory `grundyctl publish --out` writes).
pub fn verify_release(
    release_json: &str,
    objects: &Path,
    keyring: &Keyring,
) -> Result<VerifiedRelease> {
    // Name the format before parsing strictly, so a release from another
    // producer (such as Vact's retired `vactl`) is refused for what it is.
    let document: Value = serde_json::from_str(release_json).context("release is not JSON")?;
    let kind = document["descriptor_ref"]["payload_kind"].as_str();
    ensure!(
        kind == Some(COMPONENT_DESCRIPTOR_PAYLOAD_KIND),
        "not a capability release: payload kind is {}, expected {COMPONENT_DESCRIPTOR_PAYLOAD_KIND}; \
         publish the component with grundyctl (a Valle-era vactl release uses component_descriptor)",
        kind.map_or("missing".to_owned(), |kind| format!("`{kind}`"))
    );
    let release: ComponentRelease =
        serde_json::from_value(document).context("parse capability release")?;
    release.validate()?;
    let signing_public_key = keyring
        .verify(&release.descriptor_ref, COMPONENT_DESCRIPTOR_PAYLOAD_KIND)?
        .to_owned();

    // The signature covers the descriptor object reference. The embedded
    // descriptor is only trusted once it equals that exact signed object.
    // Compare whole JSON documents, so the check does not depend on how the
    // types normalize values. (Map key order does not matter; values must
    // match exactly. `grundyctl` writes both copies from one value.)
    let descriptor_bytes = read_object(objects, &release.descriptor_ref.object, "descriptor")?;
    let signed: Value =
        serde_json::from_slice(&descriptor_bytes).context("parse signed descriptor object")?;
    let embedded = serde_json::from_str::<Value>(release_json)?
        .get_mut("descriptor")
        .map(Value::take);
    ensure!(
        embedded.as_ref() == Some(&signed),
        "release descriptor differs from the signed descriptor object"
    );
    let descriptor = &release.descriptor;
    ensure!(
        descriptor.abi.as_str() == capability::ABI,
        "unsupported component ABI {}; Grundyoke hosts {}",
        descriptor.abi.as_str(),
        capability::ABI
    );
    let wit_bytes = read_object(objects, &descriptor.wit_contract, "WIT contract")?;
    ensure!(
        wit_bytes == capability::WIT.as_bytes(),
        "published WIT contract does not match the {} host bindings",
        capability::ABI
    );
    let component_bytes = read_object(objects, &descriptor.artifact, "component")?;
    ensure!(
        !descriptor.accepts.is_empty(),
        "component accepts no input contract"
    );
    // Every `HostCapability` is implemented by this host. A capability the
    // format does not define (a database client, say) fails to parse above.
    Ok(VerifiedRelease {
        release,
        signing_public_key,
        descriptor_bytes,
        wit_bytes,
        component_bytes,
    })
}

fn read_object(root: &Path, object: &ObjectRef, label: &str) -> Result<Vec<u8>> {
    ensure!(
        object.size_bytes() <= MAX_RELEASE_OBJECT_BYTES,
        "{label} exceeds the {MAX_RELEASE_OBJECT_BYTES}-byte release object limit"
    );
    let key = Path::new(object.object_key());
    ensure!(
        key.components()
            .all(|part| matches!(part, PathComponent::Normal(_))),
        "{label} object key is not a relative path"
    );
    let path = local_path(root, key)?;
    let bytes = read_capped(&path, object.size_bytes())
        .with_context(|| format!("read {label} at {}", path.display()))?;
    verify_bytes(&bytes, object.digest(), object.size_bytes())
        .with_context(|| format!("{label} at {}", path.display()))?;
    Ok(bytes)
}

/// Reads at most `expected` bytes and fails if the file is longer. The size
/// check runs before any allocation proportional to the file.
pub fn read_capped(path: &Path, expected: u64) -> Result<Vec<u8>> {
    let file = File::open(path)?;
    let actual = file.metadata()?.len();
    ensure!(
        actual == expected,
        "size is {actual} bytes; the pinned reference has {expected}"
    );
    let mut bytes = Vec::with_capacity(usize::try_from(expected)?);
    file.take(expected + 1).read_to_end(&mut bytes)?;
    ensure!(bytes.len() as u64 == expected, "size changed while reading");
    Ok(bytes)
}

pub fn verify_bytes(bytes: &[u8], digest: &ContentDigest, size_bytes: u64) -> Result<()> {
    ensure!(
        bytes.len() as u64 == size_bytes,
        "object size does not match its reference"
    );
    ensure!(
        hex_digest(digest.algorithm(), bytes) == digest.hex(),
        "object {} digest mismatch",
        label(digest)
    );
    Ok(())
}

pub fn hex_digest(algorithm: DigestAlgorithm, bytes: &[u8]) -> String {
    match algorithm {
        DigestAlgorithm::Blake3 => blake3::hash(bytes).to_hex().to_string(),
        DigestAlgorithm::Sha256 => format!("{:x}", Sha256::digest(bytes)),
    }
}

pub fn blake3(bytes: &[u8]) -> ContentDigest {
    ContentDigest::of_blake3(bytes)
}

/// Grundyoke's text form of a digest. The algorithm always travels with the
/// value, for example `blake3:07ae…`.
pub fn label(digest: &ContentDigest) -> String {
    let algorithm = match digest.algorithm() {
        DigestAlgorithm::Blake3 => "blake3",
        DigestAlgorithm::Sha256 => "sha256",
    };
    format!("{algorithm}:{}", digest.hex())
}

pub fn parse_label(value: &str) -> Result<ContentDigest> {
    let (algorithm, hex) = value
        .split_once(':')
        .context("digest must be written ALGORITHM:HEX, for example blake3:<64 hex>")?;
    let algorithm = match algorithm {
        "blake3" => DigestAlgorithm::Blake3,
        "sha256" => DigestAlgorithm::Sha256,
        other => anyhow::bail!("unsupported digest algorithm `{other}`"),
    };
    ensure!(
        hex.bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)),
        "digest hex must be lowercase"
    );
    ContentDigest::new(algorithm, hex.to_owned())
}

fn local_path(root: &Path, key: &Path) -> Result<std::path::PathBuf> {
    let root = root.canonicalize()?;
    let path = root.join(key).canonicalize()?;
    ensure!(
        path.starts_with(root) && path.is_file(),
        "expected regular file within source"
    );
    Ok(path)
}

fn document(root: &Path, key: &str) -> Result<Vec<u8>> {
    let path = local_path(root, Path::new(key))?;
    let size = path.metadata()?.len();
    ensure!(
        size <= MAX_RELEASE_OBJECT_BYTES,
        "source document too large"
    );
    read_capped(&path, size)
}

pub fn verify_index(root: &Path, keys: &Keyring) -> Result<(String, SourceIndex)> {
    let reference: SignedObjectRef = serde_json::from_slice(&document(root, "index.json")?)?;
    keys.verify(&reference, SOURCE_INDEX_KIND)
        .context("verify source index")?;
    let object = &reference.object;
    ensure!(
        object.object_key() == format!("indexes/{}.json", object.digest().hex())
            && object.media_type() == "application/json",
        "invalid index object"
    );
    let index: SourceIndex = serde_json::from_slice(&read_object(root, object, "index")?)?;
    index.validate()?;
    Ok((label(object.digest()), index))
}

/// Verify the listed bytes and identity before passing the very same
/// document to the ordinary component verifier.
pub fn listed_release(root: &Path, entry: &IndexEntry) -> Result<String> {
    let bytes = document(root, &entry.release)?;
    ensure!(
        label(&ContentDigest::of_blake3(&bytes)) == entry.digest,
        "release document digest mismatch"
    );
    let release: ComponentRelease = serde_json::from_slice(&bytes)?;
    ensure!(
        entry.component_id == release.component_id && entry.version == release.version,
        "release identity differs from listing"
    );
    Ok(String::from_utf8(bytes)?)
}

pub fn fingerprint(public: &str) -> Result<String> {
    Ok(format!(
        "sha256:{:x}",
        Sha256::digest(STANDARD.decode(public)?)
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn digest_labels_round_trip_and_reject_ambiguity() -> Result<()> {
        let digest = blake3(b"grundyoke");
        assert_eq!(parse_label(&label(&digest))?, digest);
        assert!(parse_label(digest.hex()).is_err());
        assert!(parse_label(&format!("blake3:{}", digest.hex().to_uppercase())).is_err());
        assert!(parse_label(&format!("md5:{}", digest.hex())).is_err());
        Ok(())
    }

    #[test]
    fn capped_reads_refuse_files_that_differ_from_the_reference() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("input");
        std::fs::write(&path, b"abcdef")?;
        assert_eq!(read_capped(&path, 6)?, b"abcdef");
        assert!(read_capped(&path, 5).is_err());
        assert!(verify_bytes(b"abcdef", &blake3(b"abcdeg"), 6).is_err());
        Ok(())
    }
}
