//! A bounded, descriptive profile of a retained archive's records. It gives
//! a model or a person summaries instead of rows. Values stay in Grundyoke.

use std::collections::{BTreeMap, HashSet};
use std::path::Path;

use anyhow::Result;
use sact::{FieldType, Source, table::measure};
use serde::Serialize;

use super::lines;

const EXAMPLE_CHARS: usize = 40;
const CANDIDATE_TYPES: [(FieldType, &str); 3] = [
    (FieldType::Integer, "integer"),
    (FieldType::Decimal, "decimal"),
    (FieldType::DateMmddyyyy, "date_mmddyyyy"),
];

#[derive(Debug, Serialize)]
pub struct Profile {
    pub sha256: String,
    pub member: String,
    pub normalizer: &'static str,
    /// Records measured, from line 1.
    pub rows: u64,
    /// True when the member has no records beyond those measured.
    pub complete: bool,
    /// Number of records with each field count.
    pub field_counts: BTreeMap<usize, u64>,
    pub fields: Vec<FieldProfile>,
}

#[derive(Debug, Serialize)]
pub struct FieldProfile {
    pub position: usize,
    /// Longest value in characters.
    pub max_length: usize,
    pub empty: u64,
    pub distinct: u64,
    /// Every nonempty value is distinct, and no value is empty.
    pub unique: bool,
    /// Types that every nonempty value parses as. Text always applies.
    pub parses_as: Vec<&'static str>,
    pub example: Option<String>,
}

struct Accumulator {
    max_length: usize,
    empty: u64,
    values: HashSet<String>,
    duplicate: bool,
    parses: [bool; 3],
    example: Option<String>,
}

pub fn profile(directory: &Path, source: &Source, max_rows: u64) -> Result<Profile> {
    let mut rows = 0;
    let mut field_counts = BTreeMap::new();
    let mut fields: Vec<Accumulator> = Vec::new();
    // Read one record past the bound to learn whether the member continues.
    let visited = lines::each_record(directory, source, Some(max_rows + 1), |_, values| {
        if rows == max_rows {
            return Ok(());
        }
        rows += 1;
        *field_counts.entry(values.len()).or_insert(0) += 1;
        while fields.len() < values.len() {
            fields.push(Accumulator {
                max_length: 0,
                empty: 0,
                values: HashSet::new(),
                duplicate: false,
                parses: [true; 3],
                example: None,
            });
        }
        for (field, value) in fields.iter_mut().zip(values) {
            field.max_length = field.max_length.max(value.chars().count());
            if value.is_empty() {
                field.empty += 1;
                continue;
            }
            for (parses, (field_type, _)) in field.parses.iter_mut().zip(CANDIDATE_TYPES) {
                *parses &= measure(field_type, &value).is_some();
            }
            if field.example.is_none() {
                field.example = Some(value.chars().take(EXAMPLE_CHARS).collect());
            }
            if !field.values.contains(&value) {
                field.values.insert(value);
            } else {
                field.duplicate = true;
            }
        }
        Ok(())
    })?;
    Ok(Profile {
        sha256: source.sha256.clone(),
        member: source.member.clone(),
        normalizer: lines::revision(),
        rows,
        complete: visited <= max_rows,
        field_counts,
        fields: fields
            .into_iter()
            .enumerate()
            .map(|(index, field)| FieldProfile {
                position: index + 1,
                max_length: field.max_length,
                empty: field.empty,
                distinct: field.values.len() as u64,
                unique: !field.duplicate && field.empty == 0 && !field.values.is_empty(),
                parses_as: CANDIDATE_TYPES
                    .iter()
                    .zip(field.parses)
                    .filter(|(_, parses)| *parses && !field.values.is_empty())
                    .map(|((_, name), _)| *name)
                    .collect(),
                example: field.example,
            })
            .collect(),
    })
}
