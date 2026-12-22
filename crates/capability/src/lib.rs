//! # capability — the contract between Grundyoke and capability repositories
//!
//! A capability repository (such as Vact's functions) builds WebAssembly
//! components. Grundyoke hosts them. This crate is the single definition of
//! everything the two sides must agree on ([decision 0012]):
//!
//! - [`WIT`]: the component ABI, `grundy:capability@1.0.0`. Guests build
//!   against it through `capability-sdk`; the host links against it through
//!   the [`host`] bindings (feature `host`).
//! - [`release`]: the signed release format. `grundyctl` writes it and
//!   `grundyoke register` verifies it.
//! - [`service`]: the native service protocol (version 1) that Grundyoke
//!   speaks to independently running Sact services.
//!
//! ## Dependencies
//!
//! Deliberately small: `serde`, `serde_json`, `anyhow`, `blake3`, and, only
//! with the `host` feature, `wasmtime`. No internal Grundyoke crate.
//!
//! ## Changing the contract
//!
//! The WIT, [`release::descriptor_signature_payload`], and the service wire
//! shapes are pinned by tests. Changing any of them is an ABI or format
//! version change: bump [`ABI`] or the payload schema version, and record a
//! decision.
//!
//! [decision 0012]: ../../../docs/decisions/0012-capability-contract-in-grundyoke.md

pub mod release;
pub mod service;

/// The component ABI every hosted capability implements.
pub const ABI: &str = "grundy:capability@1.0.0";
/// The canonical WIT for [`ABI`], published byte for byte with every release.
pub const WIT: &str = include_str!("../wit/capability-v1.wit");
/// The interface a component must import.
pub const HOST_INTERFACE: &str = "grundy:capability/host@1.0.0";
/// The interface a component must export.
pub const GUEST_INTERFACE: &str = "grundy:capability/guest@1.0.0";

/// Wasmtime host bindings for [`WIT`]: `Component`, `ComponentPre`, and the
/// `grundy::capability::host` and `exports::grundy::capability::guest`
/// modules.
#[cfg(feature = "host")]
pub mod host {
    wasmtime::component::bindgen!({
        path: "wit/capability-v1.wit",
        world: "component",
        imports: { default: async },
        exports: { default: async },
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wit_declares_the_abi_and_interfaces() {
        let (package, version) = ABI.split_once('@').unwrap();
        assert!(WIT.starts_with(&format!("package {ABI};")));
        assert_eq!(HOST_INTERFACE, format!("{package}/host@{version}"));
        assert_eq!(GUEST_INTERFACE, format!("{package}/guest@{version}"));
        assert!(WIT.contains("world component {\n    import host;\n    export guest;\n}"));
    }
}
