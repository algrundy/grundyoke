//! # grundyctl — package, sign, and publish capability components
//!
//! The producer side of the capability release format. A capability
//! repository builds a WebAssembly component against `capability-sdk`;
//! `grundyctl` validates it, describes it, signs the description, and writes
//! the release into a directory that `grundyoke register` reads.
//!
//! Ported from Vact's `vactl` ([decision 0012]). Differences: releases are
//! written to a local directory instead of MinIO, there is no VGate handoff,
//! the ABI is fixed to `capability::ABI`, and `keygen` creates signing keys.
//!
//! ```sh
//! grundyctl keygen --key-id dev --secret-key-out dev.key > keyring.json
//! grundyctl publish --wasm csv.component.wasm --component-id virgil.csv-to-json \
//!   --version 0.2.0 --input document.csv --output records.csv.json \
//!   --catalog catalog/csv-to-json.json \
//!   --out releases --signing-key-id dev --signing-key-file dev.key > release.json
//! grundyoke register --release release.json --objects releases --keyring keyring.json
//! ```
//!
//! [decision 0012]: ../../../docs/decisions/0012-capability-contract-in-grundyoke.md

mod publish;

use std::path::PathBuf;

use anyhow::{Context, Result};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use clap::{Args, Parser, Subcommand};

use publish::{Signer, Spec};

#[derive(Parser)]
#[command(about = "Package, sign, and publish Grundyoke capability components")]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Create an Ed25519 release signing key. Writes the secret key to a new
    /// file (mode 0600) and prints the keyring entry Grundyoke trusts.
    Keygen {
        #[arg(long)]
        key_id: String,
        /// Human-readable owner name. Omit only for legacy manual keyrings.
        #[arg(long)]
        name: Option<String>,
        #[arg(long)]
        secret_key_out: PathBuf,
    },
    /// Rebuild the signed listing from release documents.
    Index {
        #[arg(long)]
        out: PathBuf,
        #[arg(long)]
        signing_key_id: String,
        #[arg(long)]
        signing_key_file: PathBuf,
    },
    /// Validate a component and print its descriptor without publishing.
    Package(ComponentArgs),
    /// Validate, sign, and write a release into a release directory. Prints
    /// the signed release JSON.
    Publish {
        #[command(flatten)]
        component: ComponentArgs,
        /// Release directory. Objects are written by object key and are
        /// immutable: an existing object with different bytes is an error.
        #[arg(long)]
        out: PathBuf,
        #[arg(long)]
        signing_key_id: String,
        /// File holding the base64 32-byte Ed25519 secret key (from `keygen`).
        #[arg(long)]
        signing_key_file: PathBuf,
    },
}

#[derive(Args)]
struct ComponentArgs {
    /// The WebAssembly component (not a core module).
    #[arg(long)]
    wasm: PathBuf,
    #[arg(long)]
    component_id: String,
    #[arg(long)]
    version: String,
    /// Input contract the component accepts. Repeatable; at least one.
    #[arg(long = "input", required = true)]
    input_contracts: Vec<String>,
    /// Output contract the component may emit. Repeatable.
    #[arg(long = "output")]
    output_contracts: Vec<String>,
    /// Extra host capability beyond read_input_object and write_output_object:
    /// emit_progress, structured_log, or monotonic_clock. Repeatable.
    #[arg(long)]
    capability: Vec<String>,
    #[arg(long, conflicts_with = "catalog")]
    display_name: Option<String>,
    /// JSON file with `display_name` and `description`.
    #[arg(long)]
    catalog: Option<PathBuf>,
    /// Object-reference labels recorded in the release. They name where the
    /// objects live; Grundyoke resolves object keys inside the directory it
    /// is given.
    #[arg(long, default_value = "local")]
    store_id: String,
    #[arg(long, default_value = "capabilities")]
    bucket: String,
}

impl ComponentArgs {
    fn spec(&self) -> Result<Spec> {
        let catalog = match &self.catalog {
            Some(path) => serde_json::from_slice(
                &std::fs::read(path).with_context(|| format!("read {}", path.display()))?,
            )
            .with_context(|| format!("parse catalog {}", path.display()))?,
            None => capability::release::ComponentCatalog {
                display_name: self
                    .display_name
                    .clone()
                    .unwrap_or_else(|| self.component_id.clone()),
                description: format!("{} component", self.component_id),
            },
        };
        Ok(Spec {
            component_id: self.component_id.clone(),
            version: self.version.clone(),
            input_contracts: self.input_contracts.clone(),
            output_contracts: self.output_contracts.clone(),
            capabilities: self.capability.clone(),
            catalog,
            store_id: self.store_id.clone(),
            bucket: self.bucket.clone(),
        })
    }

    fn component(&self) -> Result<Vec<u8>> {
        std::fs::read(&self.wasm).with_context(|| format!("read {}", self.wasm.display()))
    }
}

fn main() -> Result<()> {
    match Cli::parse().command {
        Command::Keygen {
            key_id,
            name,
            secret_key_out,
        } => {
            publish::checked_key_id(&key_id)?;
            anyhow::ensure!(
                name.as_ref()
                    .is_none_or(|n| !n.trim().is_empty() && !n.chars().any(char::is_control)),
                "invalid key name"
            );
            let (secret, public) = publish::generate_key()?;
            write_secret(&secret_key_out, &STANDARD.encode(secret))?;
            let mut keyring = serde_json::Map::new();
            keyring.insert(
                publish::checked_key_id(&key_id)?.to_owned(),
                match name {
                    Some(name) => {
                        serde_json::json!({"name":name,"public_key":STANDARD.encode(public)})
                    }
                    None => STANDARD.encode(public).into(),
                },
            );
            println!("{}", serde_json::to_string_pretty(&keyring)?);
        }
        Command::Index {
            out,
            signing_key_id,
            signing_key_file,
        } => {
            let signer =
                Signer::from_base64(signing_key_id, &std::fs::read_to_string(signing_key_file)?)?;
            println!(
                "{}",
                serde_json::to_string_pretty(&publish::index(&out, &signer)?)?
            );
        }
        Command::Package(component) => {
            let packaged = publish::package(&component.component()?, &component.spec()?)?;
            println!("{}", serde_json::to_string_pretty(&packaged.descriptor)?);
        }
        Command::Publish {
            component,
            out,
            signing_key_id,
            signing_key_file,
        } => {
            let secret = std::fs::read_to_string(&signing_key_file)
                .with_context(|| format!("read {}", signing_key_file.display()))?;
            let signer = Signer::from_base64(signing_key_id, &secret)?;
            let release =
                publish::publish(&component.component()?, &component.spec()?, &signer, &out)?;
            println!("{}", serde_json::to_string_pretty(&release)?);
        }
    }
    Ok(())
}

/// Creates the secret key file; never overwrites one.
fn write_secret(path: &PathBuf, secret: &str) -> Result<()> {
    use std::io::Write;
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    let mut file = options
        .open(path)
        .with_context(|| format!("create {} (it must not already exist)", path.display()))?;
    writeln!(file, "{secret}")?;
    Ok(())
}
