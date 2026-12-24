//! The signed capability release format.
//!
//! `grundyctl publish` writes these documents and `grundyoke register`
//! verifies them. Grundyoke is the only owner of the format
//! ([decision 0012]); capability repositories never handle it directly.
//!
//! - [`descriptor_signature_payload`] defines the exact bytes a release key
//!   signs. Changing [`ObjectRef`]'s serialized field order or names, or the
//!   payload's, invalidates every published signature. A unit test pins them.
//! - Every document type refuses unknown fields, so nothing a publisher wrote
//!   is silently dropped.
//! - The format descends from Valle core's component release (schema 3). It
//!   uses its own payload kind, so a Valle-era release is refused by name.
//!
//! [decision 0012]: ../../../docs/decisions/0012-capability-contract-in-grundyoke.md

use std::collections::BTreeSet;

use anyhow::{Result, ensure};
use serde::{Deserialize, Serialize};

pub const COMPONENT_DESCRIPTOR_PAYLOAD_KIND: &str = "capability_descriptor";
pub const COMPONENT_DESCRIPTOR_SCHEMA_VERSION: u32 = 1;
pub const SOURCE_INDEX_KIND: &str = "capability_source_index";

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SourceIndex {
    pub schema_version: u32,
    pub releases: Vec<IndexEntry>,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct IndexEntry {
    pub component_id: String,
    pub version: String,
    pub release: String,
    pub digest: String,
}

impl IndexEntry {
    pub fn path(id: &str, version: &str) -> Result<String> {
        validate_token("component ID", id)?;
        validate_token("version", version)?;
        ensure!(!matches!(id, "." | ".."), "invalid component directory");
        Ok(format!("releases/{id}/{version}.json"))
    }
    pub fn identity(&self) -> (&str, &str) {
        (&self.component_id, &self.version)
    }
}

impl SourceIndex {
    pub fn validate(&self) -> Result<()> {
        ensure!(self.schema_version == 1, "unsupported index schema");
        for e in &self.releases {
            ensure!(
                e.release == IndexEntry::path(&e.component_id, &e.version)?,
                "invalid release path"
            );
            let hex = e
                .digest
                .strip_prefix("blake3:")
                .ok_or_else(|| anyhow::anyhow!("expected blake3 release digest"))?;
            ensure!(
                ContentDigest::blake3(hex)?.hex() == hex,
                "expected lowercase digest"
            );
        }
        ensure!(
            self.releases
                .windows(2)
                .all(|w| w[0].identity() < w[1].identity()),
            "duplicate or unsorted index entries"
        );
        Ok(())
    }
}

pub const WIT_CONTRACT_MEDIA_TYPE: &str = "application/wit";
const DIGEST_HEX_LENGTH: usize = 64;

/// Identifiers, keys, and object routes: ASCII letters, digits, `.`, `_`,
/// `-`, and `:`.
pub fn validate_token(label: &str, value: &str) -> Result<()> {
    ensure!(!value.trim().is_empty(), "{label} is empty");
    ensure!(
        value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_' | b'-' | b':')),
        "{label} contains an unsupported character"
    );
    Ok(())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DigestAlgorithm {
    Blake3,
    Sha256,
}

/// A content digest. The hex is normalized to lowercase and must be 64
/// characters for both algorithms.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(try_from = "ContentDigestWire")]
pub struct ContentDigest {
    algorithm: DigestAlgorithm,
    hex: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ContentDigestWire {
    algorithm: DigestAlgorithm,
    hex: String,
}

impl TryFrom<ContentDigestWire> for ContentDigest {
    type Error = String;
    fn try_from(value: ContentDigestWire) -> Result<Self, Self::Error> {
        Self::new(value.algorithm, value.hex).map_err(|error| error.to_string())
    }
}

impl ContentDigest {
    pub fn blake3(hex: impl Into<String>) -> Result<Self> {
        Self::new(DigestAlgorithm::Blake3, hex.into())
    }

    pub fn new(algorithm: DigestAlgorithm, hex: String) -> Result<Self> {
        let hex = hex.to_ascii_lowercase();
        ensure!(
            hex.len() == DIGEST_HEX_LENGTH,
            "digest must contain 64 hexadecimal characters"
        );
        ensure!(
            hex.bytes().all(|byte| byte.is_ascii_hexdigit()),
            "digest contains a non-hexadecimal character"
        );
        Ok(Self { algorithm, hex })
    }

    /// The BLAKE3 digest of `bytes`, the algorithm `grundyctl` publishes with.
    pub fn of_blake3(bytes: &[u8]) -> Self {
        Self {
            algorithm: DigestAlgorithm::Blake3,
            hex: blake3::hash(bytes).to_hex().to_string(),
        }
    }

    pub fn algorithm(&self) -> DigestAlgorithm {
        self.algorithm
    }

    pub fn hex(&self) -> &str {
        &self.hex
    }
}

/// An immutable, content-addressed object in a store. The serialized field
/// order is part of the release signature: see [`descriptor_signature_payload`].
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(try_from = "ObjectRefWire")]
pub struct ObjectRef {
    store_id: String,
    bucket: String,
    object_key: String,
    digest: ContentDigest,
    size_bytes: u64,
    media_type: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ObjectRefWire {
    store_id: String,
    bucket: String,
    object_key: String,
    digest: ContentDigest,
    size_bytes: u64,
    media_type: String,
}

impl TryFrom<ObjectRefWire> for ObjectRef {
    type Error = String;
    fn try_from(value: ObjectRefWire) -> Result<Self, Self::Error> {
        Self::immutable(
            value.store_id,
            value.bucket,
            value.object_key,
            value.digest,
            value.size_bytes,
            value.media_type,
        )
        .map_err(|error| error.to_string())
    }
}

impl ObjectRef {
    pub fn immutable(
        store_id: impl Into<String>,
        bucket: impl Into<String>,
        object_key: impl Into<String>,
        digest: ContentDigest,
        size_bytes: u64,
        media_type: impl Into<String>,
    ) -> Result<Self> {
        let reference = Self {
            store_id: store_id.into(),
            bucket: bucket.into(),
            object_key: object_key.into(),
            digest,
            size_bytes,
            media_type: media_type.into(),
        };
        validate_token("object store id", &reference.store_id)?;
        validate_token("bucket", &reference.bucket)?;
        let key = &reference.object_key;
        ensure!(!key.starts_with('/'), "object key must be relative");
        ensure!(
            !key.contains('\\') && !key.contains("://"),
            "object key is unsafe"
        );
        ensure!(
            !key.split('/').any(|part| matches!(part, "" | "." | "..")),
            "object key contains an unsafe path segment"
        );
        let media_type = &reference.media_type;
        ensure!(!media_type.trim().is_empty(), "media type is empty");
        ensure!(
            !media_type.chars().any(char::is_whitespace),
            "media type contains whitespace"
        );
        Ok(reference)
    }

    pub fn store_id(&self) -> &str {
        &self.store_id
    }
    pub fn bucket(&self) -> &str {
        &self.bucket
    }
    pub fn object_key(&self) -> &str {
        &self.object_key
    }
    pub fn digest(&self) -> &ContentDigest {
        &self.digest
    }
    pub fn size_bytes(&self) -> u64 {
        self.size_bytes
    }
    pub fn media_type(&self) -> &str {
        &self.media_type
    }
}

/// An object reference signed by a release key. The signature covers
/// [`descriptor_signature_payload`], not the reference's JSON.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SignedObjectRef {
    pub payload_kind: String,
    pub schema_version: u32,
    pub object: ObjectRef,
    pub signing_key_id: String,
    pub signature: Vec<u8>,
}

impl SignedObjectRef {
    pub fn validate(&self) -> Result<()> {
        validate_token("payload kind", &self.payload_kind)?;
        validate_token("signing key id", &self.signing_key_id)?;
        ensure!(
            self.schema_version > 0,
            "signed object schema version must be positive"
        );
        ensure!(!self.signature.is_empty(), "signature is empty");
        Ok(())
    }
}

/// The bytes a release key signs: compact JSON of the payload kind, schema version,
/// descriptor object reference, and signing key ID, in that order. The
/// signature field itself is excluded.
pub fn descriptor_signature_payload(reference: &SignedObjectRef) -> Result<Vec<u8>> {
    #[derive(Serialize)]
    struct SignaturePayload<'a> {
        payload_kind: &'a str,
        schema_version: u32,
        object: &'a ObjectRef,
        signing_key_id: &'a str,
    }
    reference.validate()?;
    Ok(serde_json::to_vec(&SignaturePayload {
        payload_kind: &reference.payload_kind,
        schema_version: reference.schema_version,
        object: &reference.object,
        signing_key_id: &reference.signing_key_id,
    })?)
}

macro_rules! validated_id {
    ($(#[$doc:meta])* $name:ident, $label:literal) => {
        $(#[$doc])*
        #[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
        #[serde(try_from = "String")]
        pub struct $name(String);

        impl $name {
            pub fn declared(value: impl Into<String>) -> Result<Self> {
                let value = value.into();
                validate_token($label, &value)?;
                Ok(Self(value))
            }

            pub fn as_str(&self) -> &str {
                &self.0
            }
        }

        impl TryFrom<String> for $name {
            type Error = String;
            fn try_from(value: String) -> Result<Self, Self::Error> {
                Self::declared(value).map_err(|error| error.to_string())
            }
        }
    };
}

validated_id!(ComponentId, "component id");
validated_id!(ComponentVersion, "component version");
validated_id!(
    /// A data contract name, such as `document.csv`.
    ContractId,
    "contract id"
);

/// A component ABI such as `grundy:capability@1.0.0`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct AbiVersion(String);

impl From<AbiVersion> for String {
    fn from(value: AbiVersion) -> Self {
        value.0
    }
}

impl AbiVersion {
    pub fn declared(value: impl Into<String>) -> Result<Self> {
        Self::try_from(value.into()).map_err(anyhow::Error::msg)
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl TryFrom<String> for AbiVersion {
    type Error = String;
    fn try_from(value: String) -> Result<Self, Self::Error> {
        if value.trim().is_empty() {
            return Err("ABI version is empty".to_owned());
        }
        if !value.bytes().all(|byte| {
            byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_' | b'-' | b':' | b'@' | b'/')
        }) {
            return Err("ABI version contains an unsupported character".to_owned());
        }
        Ok(Self(value))
    }
}

/// Host functions a component may call. Each maps to functions in the
/// `host` interface of `wit/capability-v1.wit`; the host refuses a call whose
/// capability the descriptor did not declare.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HostCapability {
    /// `read`
    ReadInputObject,
    /// `create-output`, `write`, `finish`
    WriteOutputObject,
    /// `emit-progress`
    EmitProgress,
    /// `log`
    StructuredLog,
    /// `monotonic-milliseconds`
    MonotonicClock,
}

impl HostCapability {
    pub const ALL: [HostCapability; 5] = [
        HostCapability::ReadInputObject,
        HostCapability::WriteOutputObject,
        HostCapability::EmitProgress,
        HostCapability::StructuredLog,
        HostCapability::MonotonicClock,
    ];
}

/// Per-invocation ceilings. The host's limits are authoritative; a
/// descriptor's defaults can only tighten them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InvocationLimits {
    pub maximum_memory_bytes: u64,
    pub maximum_fuel: u64,
    pub timeout_ms: u64,
    pub maximum_output_bytes: u64,
}

impl InvocationLimits {
    pub fn validate(&self) -> Result<()> {
        ensure!(
            self.maximum_memory_bytes > 0,
            "invocation memory limit must be positive"
        );
        ensure!(
            self.maximum_fuel > 0,
            "invocation fuel limit must be positive"
        );
        ensure!(self.timeout_ms > 0, "invocation timeout must be positive");
        ensure!(
            self.maximum_output_bytes > 0,
            "invocation output limit must be positive"
        );
        Ok(())
    }

    /// `self` is the authoritative ceiling; each descriptor default may only
    /// lower the matching limit.
    pub fn effective(&self, descriptor_default: Option<&InvocationLimits>) -> InvocationLimits {
        match descriptor_default {
            None => self.clone(),
            Some(default) => InvocationLimits {
                maximum_memory_bytes: self.maximum_memory_bytes.min(default.maximum_memory_bytes),
                maximum_fuel: self.maximum_fuel.min(default.maximum_fuel),
                timeout_ms: self.timeout_ms.min(default.timeout_ms),
                maximum_output_bytes: self.maximum_output_bytes.min(default.maximum_output_bytes),
            },
        }
    }
}

/// How a capability is presented to Wallace and humans in tool discovery.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ComponentCatalog {
    pub display_name: String,
    pub description: String,
}

/// A signed component descriptor.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ComponentDescriptor {
    pub component_id: ComponentId,
    pub version: ComponentVersion,
    pub abi: AbiVersion,
    /// The exact WIT package the component was built against.
    pub wit_contract: ObjectRef,
    /// The exact WebAssembly component.
    pub artifact: ObjectRef,
    pub accepts: BTreeSet<ContractId>,
    pub emits: BTreeSet<ContractId>,
    pub required_capabilities: BTreeSet<HostCapability>,
    pub default_limits: Option<InvocationLimits>,
    pub catalog: ComponentCatalog,
}

impl ComponentDescriptor {
    pub fn validate(&self) -> Result<()> {
        ensure!(
            self.wit_contract.media_type() == WIT_CONTRACT_MEDIA_TYPE,
            "component WIT contract must use {WIT_CONTRACT_MEDIA_TYPE}"
        );
        ensure!(
            self.wit_contract.size_bytes() > 0,
            "component WIT contract is empty"
        );
        ensure!(
            matches!(
                self.artifact.media_type(),
                "application/wasm" | "application/wasm+component"
            ),
            "component artifact must use a WASM media type"
        );
        ensure!(
            self.artifact.size_bytes() > 0,
            "component artifact is empty"
        );
        let catalog = &self.catalog;
        ensure!(
            !catalog.display_name.trim().is_empty() && catalog.display_name.chars().count() <= 120,
            "component display name must contain 1–120 characters"
        );
        ensure!(
            !catalog.description.trim().is_empty() && catalog.description.chars().count() <= 2_000,
            "component description must contain 1–2000 characters"
        );
        if let Some(limits) = &self.default_limits {
            limits.validate()?;
        }
        Ok(())
    }
}

/// A signed release as `grundyctl publish` prints it. The embedded descriptor
/// is trusted only after the host has matched it to the signed descriptor
/// object.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ComponentRelease {
    pub component_id: String,
    pub version: String,
    pub descriptor_ref: SignedObjectRef,
    pub descriptor: ComponentDescriptor,
}

impl ComponentRelease {
    pub fn validate(&self) -> Result<()> {
        validate_token("component release id", &self.component_id)?;
        validate_token("component release version", &self.version)?;
        ensure!(
            self.component_id == self.descriptor.component_id.as_str(),
            "release component id does not match its descriptor"
        );
        ensure!(
            self.version == self.descriptor.version.as_str(),
            "release version does not match its descriptor"
        );
        self.descriptor.validate()?;
        self.descriptor_ref.validate()?;
        ensure!(
            self.descriptor_ref.payload_kind == COMPONENT_DESCRIPTOR_PAYLOAD_KIND,
            "release descriptor has unsupported payload kind `{}`",
            self.descriptor_ref.payload_kind
        );
        ensure!(
            self.descriptor_ref.schema_version == COMPONENT_DESCRIPTOR_SCHEMA_VERSION,
            "release descriptor has unsupported schema version `{}`",
            self.descriptor_ref.schema_version
        );
        ensure!(
            self.descriptor_ref.object.media_type() == "application/json",
            "release descriptor must use application/json"
        );
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn signed(signature: Vec<u8>) -> SignedObjectRef {
        SignedObjectRef {
            payload_kind: COMPONENT_DESCRIPTOR_PAYLOAD_KIND.to_owned(),
            schema_version: COMPONENT_DESCRIPTOR_SCHEMA_VERSION,
            object: ObjectRef::immutable(
                "primary",
                "virgil-components",
                "descriptors/example/1.0.0/descriptor.json",
                ContentDigest::blake3("AB".repeat(32)).unwrap(),
                512,
                "application/json",
            )
            .unwrap(),
            signing_key_id: "development".to_owned(),
            signature,
        }
    }

    /// The exact signed bytes. If this test fails, every published release
    /// signature stops verifying.
    #[test]
    fn index_signature_payload_bytes_are_stable() -> Result<()> {
        let expected = concat!(
            r#"{"payload_kind":"capability_source_index","schema_version":1,"#,
            r#""object":{"store_id":"primary","bucket":"virgil-components","#,
            r#""object_key":"indexes/abababababababababababababababababababababababababababababababab.json","#,
            r#""digest":{"algorithm":"blake3","hex":"abababababababababababababababababababababababababababababababab"},"#,
            r#""size_bytes":512,"media_type":"application/json"},"#,
            r#""signing_key_id":"development"}"#,
        );
        let mut reference = signed(vec![1; 64]);
        reference.payload_kind = SOURCE_INDEX_KIND.into();
        reference.object = ObjectRef::immutable(
            "primary",
            "virgil-components",
            format!("indexes/{}.json", "ab".repeat(32)),
            ContentDigest::blake3("ab".repeat(32))?,
            512,
            "application/json",
        )?;
        assert_eq!(
            String::from_utf8(descriptor_signature_payload(&reference)?)?,
            expected
        );

        Ok(())
    }

    #[test]
    fn signature_payload_bytes_are_stable() -> Result<()> {
        let expected = concat!(
            r#"{"payload_kind":"capability_descriptor","schema_version":1,"#,
            r#""object":{"store_id":"primary","bucket":"virgil-components","#,
            r#""object_key":"descriptors/example/1.0.0/descriptor.json","#,
            r#""digest":{"algorithm":"blake3","hex":"abababababababababababababababababababababababababababababababab"},"#,
            r#""size_bytes":512,"media_type":"application/json"},"#,
            r#""signing_key_id":"development"}"#,
        );
        assert_eq!(
            String::from_utf8(descriptor_signature_payload(&signed(vec![1; 64]))?)?,
            expected
        );
        assert!(descriptor_signature_payload(&signed(Vec::new())).is_err());
        Ok(())
    }

    #[test]
    fn object_refs_refuse_unsafe_keys_and_digests() {
        let digest = || ContentDigest::blake3("a".repeat(64)).unwrap();
        for key in ["/abs", "a/../b", "a//b", "s3://x", "a\\b"] {
            assert!(ObjectRef::immutable("p", "b", key, digest(), 1, "x/y").is_err());
        }
        assert!(ContentDigest::blake3("a".repeat(63)).is_err());
        assert!(ContentDigest::blake3("g".repeat(64)).is_err());
        let parsed: Result<ObjectRef, _> = serde_json::from_str(
            r#"{"store_id":"p","bucket":"b","object_key":"../x","digest":{"algorithm":"sha256","hex":"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"},"size_bytes":1,"media_type":"x/y"}"#,
        );
        assert!(parsed.is_err(), "deserialization runs the same checks");
    }

    #[test]
    fn documents_refuse_unknown_fields() {
        let catalog = r#"{"display_name":"CSV","description":"Converts.","tags":[]}"#;
        assert!(serde_json::from_str::<ComponentCatalog>(catalog).is_err());
        let digest = r#"{"algorithm":"blake3","hex":"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa","x":1}"#;
        assert!(serde_json::from_str::<ContentDigest>(digest).is_err());
        assert!(serde_json::from_str::<HostCapability>(r#""read_postgres""#).is_err());
    }

    #[test]
    fn descriptor_defaults_only_tighten_host_limits() {
        let host = InvocationLimits {
            maximum_memory_bytes: 10,
            maximum_fuel: 10,
            timeout_ms: 10,
            maximum_output_bytes: 10,
        };
        let loose = InvocationLimits {
            maximum_memory_bytes: 20,
            maximum_fuel: 5,
            timeout_ms: 20,
            maximum_output_bytes: 1,
        };
        let effective = host.effective(Some(&loose));
        assert_eq!(
            (
                effective.maximum_memory_bytes,
                effective.maximum_fuel,
                effective.timeout_ms,
                effective.maximum_output_bytes
            ),
            (10, 5, 10, 1)
        );
        assert_eq!(host.effective(None), host);
    }
}

#[cfg(test)]
mod index_tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn strict_listing_rejects_duplicates_disorder_paths_and_unknown_fields() -> Result<()> {
        let entry = |v: &str| json!({"component_id":"csv","version":v,"release":format!("releases/csv/{v}.json"),"digest":format!("blake3:{}","aa".repeat(32))});
        let parse = |v| serde_json::from_value::<SourceIndex>(v);
        let mut doc = json!({"schema_version":1,"releases":[entry("1"),entry("2")]});
        parse(doc.clone())?.validate()?;
        for v in ["2", "3"] {
            doc["releases"][0] = entry(v);
            assert!(parse(doc.clone())?.validate().is_err());
        }
        doc["releases"][0] = entry("1");
        doc["releases"][0]["release"] = json!("../outside.json");
        assert!(parse(doc.clone())?.validate().is_err());
        doc["releases"][0]["endpoint"] = json!("invalid");
        assert!(parse(doc).is_err());
        assert!(parse(json!({"schema_version":1,"releases":[],"extra":true})).is_err());
        assert!(IndexEntry::path("..", "1").is_err());
        Ok(())
    }
}
