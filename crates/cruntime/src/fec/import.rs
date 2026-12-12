use std::fs::{self, File};
use std::io::{BufRead, BufReader, Read};
use std::path::Path;

use anyhow::{Context, Result, ensure};
use rusqlite::{Connection, OptionalExtension, ToSql, Transaction, params, params_from_iter};
use sact::{ImportReceipt, Source};
use sha2::{Digest, Sha256};
use wasmtime::component::{Component, Linker};
use wasmtime::{Config, Engine, Store, StoreLimits, StoreLimitsBuilder};
use zip::ZipArchive;

use super::archive::{MAX_MEMBER_BYTES, member_name, source_path, verify};

wasmtime::component::bindgen!({
    path: "../../components/fec-indiv/wit",
    world: "fec-indiv",
});

const BATCH_SIZE: usize = 256;
const MAX_LINE_BYTES: u64 = 16 * 1024;
const BATCH_FUEL: u64 = 100_000_000;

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

pub fn import(
    tx: &Transaction<'_>,
    directory: &Path,
    component_path: &Path,
    source: &Source,
    max_rows: Option<u64>,
) -> Result<ImportReceipt> {
    ensure!(
        source.dataset == sact::Dataset::IndividualContributions,
        "fec_import reads individual contributions only; publish other datasets with fec_publish_table"
    );
    let component_bytes = fs::read(component_path)
        .with_context(|| format!("read FEC component at {}", component_path.display()))?;
    let component_sha256 = format!("{:x}", Sha256::digest(&component_bytes));
    // Full imports use zero as the key. Valid sample sizes are strictly positive.
    let limit_key = max_rows.unwrap_or(0);
    let mut file = File::open(source_path(directory, &source.sha256))?;
    verify(&mut file, &source.sha256, source.bytes)?;

    let mut receipt = ImportReceipt {
        import_id: 0,
        cycle: source.cycle,
        sha256: source.sha256.clone(),
        url: source.url.clone(),
        member: source.member.clone(),
        component_sha256,
        rows: 0,
        coverage: if max_rows.is_some() {
            "prefix"
        } else {
            "complete"
        },
        max_rows,
    };
    if let Some((id, rows)) = tx.query_row(
        "SELECT id, rows FROM fec_imports WHERE cycle=?1 AND sha256=?2 AND component_sha256=?3 AND limit_key=?4",
        params![source.cycle, source.sha256, receipt.component_sha256, limit_key],
        |row| Ok((row.get(0)?, row.get(1)?)),
    ).optional()? {
        receipt.import_id = id;
        receipt.rows = rows;
        return Ok(receipt);
    }

    let mut zip = ZipArchive::new(file)?;
    ensure!(
        member_name(&mut zip, source.dataset)? == source.member,
        "retained archive member changed"
    );
    let mut input = BufReader::new(zip.by_name(&source.member)?);

    let mut config = Config::new();
    config.consume_fuel(true);
    let engine = Engine::new(&config)?;
    let component = Component::new(&engine, component_bytes)?;
    let linker = Linker::new(&engine);
    let mut store = Store::new(
        &engine,
        StoreLimitsBuilder::new()
            .memory_size(64 * 1024 * 1024)
            .build(),
    );
    store.limiter(|limits: &mut StoreLimits| limits);
    store.set_fuel(BATCH_FUEL)?;
    let guest = FecIndiv::instantiate(&mut store, &component, &linker)?;

    tx.execute(
        "INSERT INTO fec_imports(cycle, sha256, component_sha256, limit_key, rows) VALUES(?1, ?2, ?3, ?4, 0)",
        params![source.cycle, source.sha256, receipt.component_sha256, limit_key],
    )?;
    receipt.import_id = tx.last_insert_rowid();

    let mut insert = tx.prepare(
        "INSERT INTO fec_indiv VALUES (
            ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12,
            ?13, ?14, ?15, ?16, ?17, ?18, ?19, ?20, ?21, ?22, ?23, ?24
        )",
    )?;
    let mut batch = Vec::with_capacity(BATCH_SIZE);
    let mut expanded_bytes = 0;
    while receipt.rows < max_rows.unwrap_or(u64::MAX) {
        batch.clear();
        let remaining = max_rows.unwrap_or(u64::MAX) - receipt.rows;
        for _ in 0..remaining.min(BATCH_SIZE as u64) {
            let mut line = Vec::new();
            let size = (&mut input)
                .take(MAX_LINE_BYTES + 1)
                .read_until(b'\n', &mut line)?;
            if size == 0 {
                break;
            }
            ensure!(
                size as u64 <= MAX_LINE_BYTES,
                "FEC line {} exceeds the line size limit",
                receipt.rows + batch.len() as u64 + 1
            );
            expanded_bytes += size as u64;
            ensure!(
                expanded_bytes <= MAX_MEMBER_BYTES,
                "FEC member exceeds the expanded size limit"
            );
            if line.last() == Some(&b'\n') {
                line.pop();
            }
            if line.last() == Some(&b'\r') {
                line.pop();
            }
            batch.push(line);
        }
        if batch.is_empty() {
            break;
        }

        store.set_fuel(BATCH_FUEL)?;
        let rows = guest.call_normalize(&mut store, &batch)?.map_err(|error| {
            anyhow::anyhow!(
                "{} line {}: {}",
                source.member,
                receipt.rows + u64::from(error.offset) + 1,
                error.reason
            )
        })?;
        ensure!(
            rows.len() == batch.len(),
            "FEC component returned an unexpected row count"
        );
        for row in rows {
            ensure!(
                row.fields.len() == 21,
                "FEC component returned the wrong field count"
            );
            receipt.rows += 1;
            let metadata: [&dyn ToSql; 3] = [&receipt.import_id, &receipt.rows, &row.amount_cents];
            insert.execute(params_from_iter(
                metadata
                    .into_iter()
                    .chain(row.fields.iter().map(|value| value as &dyn ToSql)),
            ))?;
        }
    }
    ensure!(receipt.rows > 0, "FEC archive contains no rows");
    tx.execute(
        "UPDATE fec_imports SET rows=?1 WHERE id=?2",
        params![receipt.rows, receipt.import_id],
    )?;
    Ok(receipt)
}
