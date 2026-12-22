//! Grundyoke's copy of the signed Vact release wire format.
//!
//! `vactl publish` produces these documents. Grundyoke used to take the types
//! from Valle core; it now owns them ([decision 0011]). Only what Grundyoke
//! reads is modelled, and each type must still parse what `vactl` writes:
//!
//! - Field names and serde shapes match Valle core at
//!   `c2d905e94f10cb2eab58ca4b04bf90e20ad7ac00` (`objects.rs`,
//!   `components.rs`, `jobs.rs`, `releases.rs`, `runtime.rs`).
//! - [`descriptor_signature_payload`] must produce the exact bytes `vactl`
//!   signs. A change to [`ObjectRef`]'s serialized field order or names breaks
//!   every signature. The unit test pins those bytes.
//! - Descriptor fields Grundyoke does not use (most of the builder catalog)
//!   are ignored when parsing. They are still covered by the signature and by
//!   the whole-document equality check in `release.rs`.
//!
//! [decision 0011]: ../../../../docs/decisions/0011-own-vact-release-format.md

use std::collections::BTreeSet;

use anyhow::{Result, ensure};
use bytes::Bytes;
use serde::{Deserialize, Serialize};

pub const COMPONENT_DESCRIPTOR_PAYLOAD_KIND: &str = "component_descriptor";
pub const COMPONENT_DESCRIPTOR_SCHEMA_VERSION: u32 = 3;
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
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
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

/// The bytes `vactl` signs: compact JSON of the payload kind, schema version,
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

/// A component ABI such as `valle:vact@1.0.0`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(try_from = "String")]
pub struct AbiVersion(String);

impl AbiVersion {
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

/// Host capabilities a descriptor can require. Every value `vactl` can write
/// is listed so that a release needing one Grundyoke lacks is refused by name
/// (see `release::SUPPORTED_CAPABILITIES`) rather than failing to parse.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HostCapability {
    ReadInputObject,
    WriteOutputObject,
    WriteIntermediateObject,
    ReadClickhouse,
    ReadPostgres,
    HttpApprovedSource,
    EmitProgress,
    StructuredLog,
    MonotonicClock,
}

/// Per-invocation ceilings. The host's limits are authoritative; a
/// descriptor's defaults can only tighten them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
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
        ensure!(self.maximum_fuel > 0, "invocation fuel limit must be positive");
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

/// The part of a descriptor's builder catalog that Grundyoke shows in tool
/// descriptions. Ports, configuration, tags, and builder kind are ignored.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct ComponentCatalog {
    pub display_name: String,
    pub description: String,
}

/// A signed component descriptor, reduced to the fields Grundyoke uses.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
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
        ensure!(self.artifact.size_bytes() > 0, "component artifact is empty");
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

/// A signed release as `vactl publish` prints it. The embedded descriptor is
/// trusted only after `release::verify_release` has matched it to the signed
/// descriptor object.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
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

/// One finalized guest output.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ComponentOutput {
    pub contract: ContractId,
    pub bytes: Bytes,
    pub emitted_records: u64,
}

/// A guest or host failure reported for one invocation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ComponentFailure {
    pub code: String,
    pub message: String,
    pub retryable: bool,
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

    /// The exact bytes Valle core's `descriptor_signature_payload` produced
    /// for this reference at the pinned revision. If this test fails, every
    /// existing `vactl` signature stops verifying.
    #[test]
    fn signature_payload_bytes_match_vactl() -> Result<()> {
        let expected = concat!(
            r#"{"payload_kind":"component_descriptor","schema_version":3,"#,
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
