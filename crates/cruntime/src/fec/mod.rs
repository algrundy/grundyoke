//! FEC bulk data tooling: the catalog layout, acquisition, official
//! documentation, the line normalizer, profiling, and the FEC-specific rules
//! for checking a proposed table definition. CPM owns everything durable;
//! these functions fetch, read retained bytes, and measure.

mod archive;
pub mod docs;
mod import;
pub mod lines;
mod profile;
mod tables;

pub use archive::{Catalog, Spec, download, search, spec};
pub use import::{import, migrate};
pub use profile::{Profile, profile};
pub use tables::{Report, check_proposal, table_name};
