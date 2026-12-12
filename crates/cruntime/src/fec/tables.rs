//! Checks a proposed FEC table definition against the retained official
//! documentation and a bounded pass over the retained archive.
//!
//! The FEC-specific rules live here: how a documented `VARCHAR2`, `NUMBER`,
//! or `DATE` maps to a field type, and that header names are authoritative.
//! The report keeps three things apart for every field: what was proposed,
//! what the documentation says, and what the archive measured.

use std::collections::HashMap;
use std::path::Path;

use anyhow::Result;
use sact::table::{check_value, measure};
use sact::{Dataset, FieldDefinition, FieldType, Source, TableDefinition};
use serde_json::{Value, json};

use super::docs::{DocType, Documentation, DocumentedField};
use super::lines;

/// The table every definition for a dataset belongs to.
pub fn table_name(dataset: Dataset) -> String {
    format!("fec_{}", dataset.name())
}

pub struct Report {
    pub passed: bool,
    pub evidence: Value,
}

pub fn check_proposal(
    definition: &TableDefinition,
    documentation: &Documentation,
    directory: &Path,
    source: &Source,
    bound: u64,
) -> Result<Report> {
    let mut problems = definition.check_shape().err().unwrap_or_default();
    if definition.fields.len() != documentation.fields.len() {
        problems.push(format!(
            "the header documents {} fields; the proposal has {}",
            documentation.fields.len(),
            definition.fields.len()
        ));
    }

    // Measure the proposal against the archive prefix.
    let mut measured = vec![Measurement::default(); definition.fields.len()];
    let mut malformed = Measurement::default();
    let key_index = definition.key_index();
    let mut keys: HashMap<String, u64> = HashMap::new();
    let mut duplicates = 0_u64;
    let mut first_duplicate = None;
    let mut rows = 0_u64;
    let visited = lines::each_record(directory, source, Some(bound + 1), |line, values| {
        if rows == bound {
            return Ok(());
        }
        rows += 1;
        if values.len() != definition.fields.len() {
            malformed.note(
                line,
                &format!("{} fields", values.len()),
                "wrong field count",
            );
            return Ok(());
        }
        for ((field, value), measurement) in
            definition.fields.iter().zip(&values).zip(&mut measured)
        {
            measurement.observe(line, field, value);
        }
        if let Some(index) = key_index {
            let value = &values[index];
            if !value.is_empty()
                && let Some(first) = keys.insert(value.clone(), line)
            {
                duplicates += 1;
                first_duplicate.get_or_insert(json!({
                    "value": value, "line": line, "first_line": first
                }));
            }
        }
        Ok(())
    })?;
    let complete = visited <= bound;
    if malformed.invalid > 0 {
        problems.push(format!(
            "{} profiled records do not have {} fields",
            malformed.invalid,
            definition.fields.len()
        ));
    }

    let mut fields = Vec::new();
    for (index, field) in definition.fields.iter().enumerate() {
        let documented = documentation.fields.get(index);
        let mut field_problems = Vec::new();
        match documented {
            None => field_problems.push("no documented field at this position".to_owned()),
            Some(documented) => compare(field, documented, &mut field_problems),
        }
        let measurement = &measured[index];
        if measurement.invalid > 0 {
            field_problems.push(format!(
                "{} profiled values violate the proposal",
                measurement.invalid
            ));
        }
        problems.extend(
            field_problems
                .iter()
                .map(|p| format!("{}: {p}", field.name)),
        );
        fields.push(json!({
            "position": index + 1,
            "name": field.name,
            "proposed": field,
            "documented": documented.map(|d| json!({
                "header_name": documentation.header[index],
                "title": d.title,
                "data_type": d.data_type,
                "nullable": d.nullable,
                "expected": expected(d).map(|(field_type, widths, scale)| json!({
                    "type": field_type, "max_length": widths, "scale": scale,
                })),
            })),
            "measured": measurement.report(),
            "problems": field_problems,
        }));
    }

    let key = definition.key.as_ref().map(|key| {
        let documented_unique = key_index
            .and_then(|index| documentation.fields.get(index))
            .is_some_and(|field| field.documented_unique);
        if duplicates > 0 {
            problems.push(format!(
                "key {key}: {duplicates} duplicate values in the profiled rows"
            ));
        }
        json!({
            "field": key,
            "documented_unique": documented_unique,
            "measured": {
                "distinct": keys.len(),
                "duplicates": duplicates,
                "first_duplicate": first_duplicate,
            },
        })
    });

    Ok(Report {
        passed: problems.is_empty(),
        evidence: json!({
            "passed": problems.is_empty(),
            "problems": problems,
            "profile": {
                "sha256": source.sha256,
                "member": source.member,
                "normalizer": lines::revision(),
                "rows": rows,
                "bound": bound,
                "complete": complete,
                "malformed": malformed.report(),
            },
            "fields": fields,
            "key": key,
        }),
    })
}

/// The field type, allowed max_length values, and scale the documentation
/// implies, or `None` when this tooling cannot read the documented type.
fn expected(field: &DocumentedField) -> Option<(FieldType, Vec<u32>, Option<u32>)> {
    match &field.parsed {
        DocType::Varchar(widths) => Some((FieldType::Text, widths.clone(), None)),
        DocType::Number {
            precision,
            scale: 0,
        } => Some((FieldType::Integer, vec![*precision], None)),
        DocType::Number { precision, scale } => {
            Some((FieldType::Decimal, vec![*precision], Some(*scale)))
        }
        DocType::DateMmddyyyy => Some((FieldType::DateMmddyyyy, vec![8], None)),
        DocType::Unknown => None,
    }
}

fn compare(field: &FieldDefinition, documented: &DocumentedField, problems: &mut Vec<String>) {
    if field.name != documented.name {
        problems.push(format!("the header names this field {}", documented.name));
    }
    if field.required == documented.nullable {
        problems.push(format!(
            "required must be {} because the documentation says Null = {}",
            !documented.nullable,
            if documented.nullable { "Y" } else { "N" }
        ));
    }
    let Some((field_type, widths, scale)) = expected(documented) else {
        problems.push(format!(
            "documented type {:?} is not understood by the FEC tooling",
            documented.data_type
        ));
        return;
    };
    if field.field_type != field_type {
        problems.push(format!(
            "documented {} requires type {}",
            documented.data_type,
            field_type.name()
        ));
        return;
    }
    if !widths.contains(&field.max_length) {
        problems.push(format!(
            "documented {} allows max_length {widths:?}",
            documented.data_type
        ));
    }
    if field.scale != scale {
        problems.push(format!(
            "documented {} requires scale {scale:?}",
            documented.data_type
        ));
    }
}

#[derive(Clone, Default)]
struct Measurement {
    empty: u64,
    max_length: usize,
    invalid: u64,
    first_invalid: Option<Value>,
}

impl Measurement {
    fn observe(&mut self, line: u64, field: &FieldDefinition, value: &str) {
        if value.is_empty() {
            self.empty += 1;
        } else if let Some(measured) = measure(field.field_type, value) {
            self.max_length = self.max_length.max(measured.length);
        }
        if let Err(reason) = check_value(field, value) {
            self.note(line, value, &reason);
        }
    }

    fn note(&mut self, line: u64, value: &str, reason: &str) {
        self.invalid += 1;
        self.first_invalid.get_or_insert_with(|| {
            json!({"line": line, "value": value.chars().take(60).collect::<String>(), "reason": reason})
        });
    }

    fn report(&self) -> Value {
        json!({
            "empty": self.empty,
            "max_length": self.max_length,
            "invalid": self.invalid,
            "first_invalid": self.first_invalid,
        })
    }
}
