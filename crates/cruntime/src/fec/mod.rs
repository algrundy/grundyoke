//! FEC bulk data tooling: the catalog layout, acquisition, official
//! documentation, the line normalizer, profiling, and the FEC-specific rules
//! for checking a proposed table definition. CPM owns everything durable;
//! these functions fetch, read retained bytes, and measure.

use anyhow::Result;
use rusqlite::Connection;

mod archive;
pub mod docs;
pub mod lines;
mod profile;
mod tables;

pub use archive::{Catalog, Spec, download, member_bytes, search, spec};
pub use profile::{Profile, profile};
pub use tables::{Report, check_proposal, table_name};

/// Creates the FEC tables CPM's state needs. States that used the retired
/// `fec_import` tool also hold `fec_imports` and `fec_indiv`. Nothing reads or
/// writes those now, and they are never dropped (decisions 0023 and 0030).
pub fn migrate(db: &Connection) -> Result<()> {
    let has_sources: bool = db.query_row(
        "SELECT count(*) > 0 FROM sqlite_schema WHERE name = 'fec_sources'",
        [],
        |row| row.get(0),
    )?;
    if has_sources {
        let has_dataset: bool = db.query_row(
            "SELECT count(*) > 0 FROM pragma_table_info('fec_sources') WHERE name = 'dataset'",
            [],
            |row| row.get(0),
        )?;
        if !has_dataset {
            db.execute_batch(
                "ALTER TABLE fec_sources ADD COLUMN dataset TEXT NOT NULL DEFAULT 'individual_contributions'",
            )?;
        }
    }
    db.execute_batch(include_str!("schema.sql"))?;
    Ok(())
}
