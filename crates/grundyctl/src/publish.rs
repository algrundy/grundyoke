//! Packaging, validation, signing, and immutable publication.
//!
//! Component validation and object-key layout are ported from Vact's
//! `vactl/src/publisher.rs` at `f32f4bd`. A release directory has the same
//! layout `vactl` wrote to its bucket, and `grundyoke register --objects`
//! reads:
//!
//! ```text
//! contracts/blake3/<2 hex>/<digest>.wit          the exact WIT contract
//! objects/blake3/<2 hex>/<digest>.wasm           the validated component
//! descriptors/<component>/<version>/<digest>.json the signed descriptor
//! ```

use std::collections::BTreeSet;
use std::io::Write;
use std::path::Path;

use anyhow::{Context, Result, bail, ensure};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use capability::release::{
    AbiVersion, COMPONENT_DESCRIPTOR_PAYLOAD_KIND, COMPONENT_DESCRIPTOR_SCHEMA_VERSION,
    ComponentCatalog, ComponentDescriptor, ComponentId, ComponentRelease, ComponentVersion,
    ContentDigest, ContractId, HostCapability, ObjectRef, SignedObjectRef, WIT_CONTRACT_MEDIA_TYPE,
    descriptor_signature_payload,
};
use ed25519_dalek::{Signer as _, SigningKey};
use wasmparser::{Parser, Payload, Validator};

const COMPONENT_MEDIA_TYPE: &str = "application/wasm+component";
const DESCRIPTOR_MEDIA_TYPE: &str = "application/json";

/// What the publisher declares about a component.
pub struct Spec {
    pub component_id: String,
    pub version: String,
    pub input_contracts: Vec<String>,
    pub output_contracts: Vec<String>,
    pub capabilities: Vec<String>,
    pub catalog: ComponentCatalog,
    pub store_id: String,
    pub bucket: String,
}

pub struct Packaged {
    pub descriptor: ComponentDescriptor,
}

pub struct Signer {
    key_id: String,
    key: SigningKey,
}

/// Release key IDs: ASCII letters, digits, `.`, `_`, `-` (the keyring's rule).
pub fn checked_key_id(key_id: &str) -> Result<&str> {
    ensure!(
        !key_id.is_empty()
            && key_id
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-')),
        "signing key id must be letters, digits, `.`, `_`, or `-`"
    );
    Ok(key_id)
}

/// A new Ed25519 key pair from the operating system's RNG: (secret, public).
pub fn generate_key() -> Result<([u8; 32], [u8; 32])> {
    let mut secret = [0_u8; 32];
    getrandom::fill(&mut secret).map_err(|error| anyhow::anyhow!("OS RNG failed: {error}"))?;
    let public = SigningKey::from_bytes(&secret).verifying_key().to_bytes();
    Ok((secret, public))
}

impl Signer {
    pub fn from_base64(key_id: impl Into<String>, secret: &str) -> Result<Self> {
        let key_id = key_id.into();
        checked_key_id(&key_id)?;
        let bytes = STANDARD
            .decode(secret.trim())
            .context("signing key is not valid base64")?;
        let bytes: [u8; 32] = bytes.try_into().map_err(|bytes: Vec<u8>| {
            anyhow::anyhow!(
                "signing key is {} bytes; Ed25519 secret keys are 32 bytes",
                bytes.len()
            )
        })?;
        Ok(Self {
            key_id,
            key: SigningKey::from_bytes(&bytes),
        })
    }

    fn sign(&self, object: ObjectRef) -> Result<SignedObjectRef> {
        self.sign_kind(object, COMPONENT_DESCRIPTOR_PAYLOAD_KIND)
    }
    fn sign_kind(&self, object: ObjectRef, kind: &str) -> Result<SignedObjectRef> {
        let mut reference = SignedObjectRef {
            payload_kind: kind.to_owned(),
            schema_version: COMPONENT_DESCRIPTOR_SCHEMA_VERSION,
            object,
            signing_key_id: self.key_id.clone(),
            // Replaced below; the payload excludes the signature.
            signature: vec![1],
        };
        reference.signature = self
            .key
            .sign(&descriptor_signature_payload(&reference)?)
            .to_bytes()
            .to_vec();
        Ok(reference)
    }
}

/// Validates the component and builds its descriptor.
pub fn package(component: &[u8], spec: &Spec) -> Result<Packaged> {
    validate_component(component)?;
    let wit = capability::WIT.as_bytes();
    let component_digest = ContentDigest::of_blake3(component);
    let wit_digest = ContentDigest::of_blake3(wit);
    let artifact = ObjectRef::immutable(
        &spec.store_id,
        &spec.bucket,
        component_key(&component_digest),
        component_digest,
        component.len() as u64,
        COMPONENT_MEDIA_TYPE,
    )?;
    let wit_contract = ObjectRef::immutable(
        &spec.store_id,
        &spec.bucket,
        wit_key(&wit_digest),
        wit_digest,
        wit.len() as u64,
        WIT_CONTRACT_MEDIA_TYPE,
    )?;
    let contracts = |names: &[String]| -> Result<BTreeSet<ContractId>> {
        names.iter().map(ContractId::declared).collect()
    };
    let accepts = contracts(&spec.input_contracts)?;
    ensure!(
        !accepts.is_empty(),
        "a component must accept an input contract"
    );
    let descriptor = ComponentDescriptor {
        component_id: ComponentId::declared(&spec.component_id)?,
        version: ComponentVersion::declared(&spec.version)?,
        abi: AbiVersion::declared(capability::ABI)?,
        wit_contract,
        artifact,
        accepts,
        emits: contracts(&spec.output_contracts)?,
        required_capabilities: required_capabilities(&spec.capabilities)?,
        default_limits: None,
        catalog: spec.catalog.clone(),
    };
    descriptor.validate()?;
    Ok(Packaged { descriptor })
}

/// Packages, writes the WIT, component, and descriptor into `out`, and signs
/// the release. Objects are written before the release is returned, so a
/// printed release always refers to objects that exist.
pub fn publish(
    component: &[u8],
    spec: &Spec,
    signer: &Signer,
    out: &Path,
) -> Result<ComponentRelease> {
    ensure!(
        spec.catalog.display_name.trim() != spec.component_id,
        "publish requires --catalog or --display-name distinct from the component ID"
    );
    let descriptor = package(component, spec)?.descriptor;
    write_object(out, &descriptor.wit_contract, capability::WIT.as_bytes())?;
    write_object(out, &descriptor.artifact, component)?;

    let descriptor_bytes = serde_json::to_vec(&descriptor)?;
    let digest = ContentDigest::of_blake3(&descriptor_bytes);
    let descriptor_object = ObjectRef::immutable(
        &spec.store_id,
        &spec.bucket,
        descriptor_key(
            descriptor.component_id.as_str(),
            descriptor.version.as_str(),
            &digest,
        )?,
        digest,
        descriptor_bytes.len() as u64,
        DESCRIPTOR_MEDIA_TYPE,
    )?;
    write_object(out, &descriptor_object, &descriptor_bytes)?;

    let release = ComponentRelease {
        component_id: descriptor.component_id.as_str().to_owned(),
        version: descriptor.version.as_str().to_owned(),
        descriptor_ref: signer.sign(descriptor_object)?,
        descriptor,
    };
    release.validate()?;
    let path = IndexEntry::path(&release.component_id, &release.version)?;
    let bytes = serde_json::to_vec_pretty(&release)?;
    let document = ObjectRef::immutable(
        &spec.store_id,
        &spec.bucket,
        path,
        ContentDigest::of_blake3(&bytes),
        bytes.len() as u64,
        DESCRIPTOR_MEDIA_TYPE,
    )?;
    write_object(out, &document, &bytes)?;
    index(out, signer)?;
    Ok(release)
}

fn required_capabilities(extra: &[String]) -> Result<BTreeSet<HostCapability>> {
    let mut capabilities = BTreeSet::from([
        HostCapability::ReadInputObject,
        HostCapability::WriteOutputObject,
    ]);
    for name in extra {
        let capability =
            serde_json::from_value(serde_json::Value::String(name.clone())).map_err(|_| {
                anyhow::anyhow!(
                    "unknown host capability `{name}`; known: {}",
                    HostCapability::ALL
                        .iter()
                        .map(|c| serde_json::to_string(c).unwrap_or_default())
                        .collect::<Vec<_>>()
                        .join(", ")
                )
            })?;
        capabilities.insert(capability);
    }
    Ok(capabilities)
}

/// Writes `bytes` at the object's key under `root`. An existing object must
/// already hold exactly these bytes; objects are never replaced.
fn write_object(root: &Path, object: &ObjectRef, bytes: &[u8]) -> Result<()> {
    ensure!(
        object.size_bytes() == bytes.len() as u64
            && ContentDigest::of_blake3(bytes) == *object.digest(),
        "object {} does not match its reference",
        object.object_key()
    );
    let path = root.join(object.object_key());
    if path.exists() {
        let existing = std::fs::read(&path)?;
        ensure!(
            existing == bytes,
            "{} already exists with different bytes; release objects are immutable",
            path.display()
        );
        return Ok(());
    }
    let parent = path.parent().context("object key has no parent")?;
    std::fs::create_dir_all(parent)?;
    let mut tmp = tempfile::NamedTempFile::new_in(parent)?;
    tmp.write_all(bytes)?;
    tmp.as_file().sync_all()?;
    if let Err(err) = tmp.persist_noclobber(&path)
        && (err.error.kind() != std::io::ErrorKind::AlreadyExists || std::fs::read(&path)? != bytes)
    {
        return Err(err.error.into());
    }
    Ok(())
}

use capability::release::{IndexEntry, SOURCE_INDEX_KIND, SourceIndex};

/// Only the signed pointer is mutable. Readers always see a complete generation.
pub fn index(out: &Path, signer: &Signer) -> Result<SignedObjectRef> {
    let root = out.join("releases");
    std::fs::create_dir_all(&root)?;
    let mut releases = vec![];
    for dir in std::fs::read_dir(&root)? {
        let dir = dir?;
        if !dir.file_type()?.is_dir() {
            continue;
        }
        for file in std::fs::read_dir(dir.path())? {
            let file = file?;
            if !file.file_type()?.is_file() || file.path().extension().is_none_or(|e| e != "json") {
                continue;
            }
            let bytes = std::fs::read(file.path())?;
            let doc: ComponentRelease = serde_json::from_slice(&bytes)?;
            doc.validate()?;
            let release = IndexEntry::path(&doc.component_id, &doc.version)?;
            ensure!(
                file.path() == out.join(&release),
                "misplaced release {}",
                file.path().display()
            );
            releases.push(IndexEntry {
                component_id: doc.component_id,
                version: doc.version,
                release,
                digest: format!("blake3:{}", ContentDigest::of_blake3(&bytes).hex()),
            });
        }
    }
    releases.sort_by(|a, b| a.identity().cmp(&b.identity()));
    let listing = SourceIndex {
        schema_version: 1,
        releases,
    };
    listing.validate()?;
    let bytes = serde_json::to_vec(&listing)?;
    let digest = ContentDigest::of_blake3(&bytes);
    let object = ObjectRef::immutable(
        "local",
        "capabilities",
        format!("indexes/{}.json", digest.hex()),
        digest,
        bytes.len() as u64,
        DESCRIPTOR_MEDIA_TYPE,
    )?;
    write_object(out, &object, &bytes)?;
    let reference = signer.sign_kind(object, SOURCE_INDEX_KIND)?;
    let mut temp = tempfile::NamedTempFile::new_in(out)?;
    serde_json::to_writer_pretty(&mut temp, &reference)?;
    temp.as_file().sync_all()?;
    temp.persist(out.join("index.json"))?;
    Ok(reference)
}

fn validate_component(bytes: &[u8]) -> Result<()> {
    ensure!(!bytes.is_empty(), "component artifact is empty");
    ensure!(
        bytes.starts_with(b"\0asm\x0d\0\x01\0"),
        "artifact is a core WebAssembly module, not a WebAssembly component \
         (wrap it with `wasm-tools component new`)"
    );
    Validator::new()
        .validate_all(bytes)
        .context("artifact is not a valid WebAssembly component")?;

    let mut imports_host = false;
    let mut exports_guest = false;
    let mut depth = 0_u32;
    for payload in Parser::new(0).parse_all(bytes) {
        match payload? {
            Payload::Version { .. } => depth = depth.saturating_add(1),
            Payload::End(_) => depth = depth.saturating_sub(1),
            Payload::ImportSection(imports) => {
                for import in imports.into_imports() {
                    let module = import?.module;
                    ensure!(
                        !module.starts_with("wasi"),
                        "component contains an unapproved core WASI import `{module}`"
                    );
                }
            }
            Payload::ComponentImportSection(imports) if depth == 1 => {
                for import in imports {
                    let name = import?.name.0;
                    if name.starts_with("wasi:") {
                        bail!("component imports unapproved WASI interface `{name}`");
                    }
                    imports_host |= name == capability::HOST_INTERFACE;
                }
            }
            Payload::ComponentExportSection(exports) if depth == 1 => {
                for export in exports {
                    exports_guest |= export?.name.0 == capability::GUEST_INTERFACE;
                }
            }
            _ => {}
        }
    }
    ensure!(
        imports_host,
        "component does not import {} (build it against capability-sdk)",
        capability::HOST_INTERFACE
    );
    ensure!(
        exports_guest,
        "component does not export {}",
        capability::GUEST_INTERFACE
    );
    Ok(())
}

fn component_key(digest: &ContentDigest) -> String {
    format!(
        "objects/blake3/{}/{}.wasm",
        &digest.hex()[..2],
        digest.hex()
    )
}

fn wit_key(digest: &ContentDigest) -> String {
    format!(
        "contracts/blake3/{}/{}.wit",
        &digest.hex()[..2],
        digest.hex()
    )
}

fn descriptor_key(component_id: &str, version: &str, digest: &ContentDigest) -> Result<String> {
    for (label, value) in [("component ID", component_id), ("version", version)] {
        ensure!(
            !value.is_empty()
                && value
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_')),
            "{label} contains characters unsafe for an object key"
        );
    }
    Ok(format!(
        "descriptors/{component_id}/{version}/{}.json",
        digest.hex()
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use ed25519_dalek::{Signature, Verifier, VerifyingKey};

    #[test]
    fn signed_references_verify_with_the_generated_public_key() -> Result<()> {
        let (secret, public) = generate_key()?;
        let signer = Signer::from_base64("dev", &STANDARD.encode(secret))?;
        let object = ObjectRef::immutable(
            "local",
            "capabilities",
            "descriptors/x/1/a.json",
            ContentDigest::of_blake3(b"descriptor"),
            10,
            DESCRIPTOR_MEDIA_TYPE,
        )?;
        let signed = signer.sign(object)?;
        VerifyingKey::from_bytes(&public)?.verify(
            &descriptor_signature_payload(&signed)?,
            &Signature::from_slice(&signed.signature)?,
        )?;
        Ok(())
    }

    #[test]
    fn objects_are_immutable() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let reference = |bytes: &[u8]| {
            ObjectRef::immutable(
                "local",
                "capabilities",
                "objects/blake3/aa/x.wasm",
                ContentDigest::of_blake3(bytes),
                bytes.len() as u64,
                COMPONENT_MEDIA_TYPE,
            )
        };
        write_object(dir.path(), &reference(b"one")?, b"one")?;
        write_object(dir.path(), &reference(b"one")?, b"one")?;
        assert!(write_object(dir.path(), &reference(b"two")?, b"two").is_err());
        assert!(write_object(dir.path(), &reference(b"one")?, b"two").is_err());
        Ok(())
    }

    #[test]
    fn refuses_core_modules_and_unknown_capabilities() {
        assert!(validate_component(b"\0asm\x01\0\0\0").is_err());
        assert!(required_capabilities(&["read_postgres".into()]).is_err());
        assert_eq!(
            required_capabilities(&["emit_progress".into()])
                .unwrap()
                .len(),
            3
        );
    }

    #[test]
    fn keys_are_content_addressed() -> Result<()> {
        let digest = ContentDigest::blake3("a".repeat(64))?;
        assert_eq!(
            descriptor_key("virgil.csv-to-json", "0.2.0", &digest)?,
            format!(
                "descriptors/virgil.csv-to-json/0.2.0/{}.json",
                "a".repeat(64)
            )
        );
        assert!(descriptor_key("a/b", "1", &digest).is_err());
        assert_eq!(
            wit_key(&digest),
            format!("contracts/blake3/aa/{}.wit", "a".repeat(64))
        );
        Ok(())
    }
}
