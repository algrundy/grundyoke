//! Table definitions: an ordered list of typed fields and an optional key.
//!
//! A definition describes delimited records whose values are kept verbatim
//! as text. Field types are claims that validation checks against every
//! value. Validation never converts values. Storage and the source format
//! belong to other layers: CPM owns published rows, and the source's tooling
//! owns how physical lines become field values.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum FieldType {
    /// Any characters, at most `max_length` of them.
    Text,
    /// An optionally signed whole number with at most `max_length` digits.
    Integer,
    /// An optionally signed number with at most `max_length` digits in all,
    /// of which at most `scale` follow the decimal point.
    Decimal,
    /// Eight digits forming a calendar date written month, day, year.
    DateMmddyyyy,
}

impl FieldType {
    pub fn name(self) -> &'static str {
        match self {
            Self::Text => "text",
            Self::Integer => "integer",
            Self::Decimal => "decimal",
            Self::DateMmddyyyy => "date_mmddyyyy",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct FieldDefinition {
    /// Field name exactly as the official header spells it.
    pub name: String,
    #[serde(rename = "type")]
    pub field_type: FieldType,
    /// Text: largest character count. Integer or decimal: total digits
    /// (precision). Date: 8.
    pub max_length: u32,
    /// Decimal only: digits allowed after the decimal point. Omit for other
    /// types.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scale: Option<u32>,
    /// True when the field may never be empty.
    pub required: bool,
}

/// A versionable table definition. CPM identifies a definition by the digest
/// of its canonical JSON (`serde_json::to_string` of this struct).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TableDefinition {
    pub name: String,
    pub fields: Vec<FieldDefinition>,
    /// Field whose values identify a row uniquely within one published
    /// revision, if any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub key: Option<String>,
}

/// The first problem found in one record.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RowError {
    pub field: String,
    pub reason: String,
}

impl std::fmt::Display for RowError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}: {}", self.field, self.reason)
    }
}

impl TableDefinition {
    /// Checks the definition's internal consistency, independent of any
    /// data or documentation.
    pub fn check_shape(&self) -> Result<(), Vec<String>> {
        let mut problems = Vec::new();
        if self.fields.is_empty() {
            problems.push("a definition needs at least one field".to_owned());
        }
        for (index, field) in self.fields.iter().enumerate() {
            if field.name.trim().is_empty() {
                problems.push(format!("field {} has no name", index + 1));
            }
            if self.fields[..index].iter().any(|f| f.name == field.name) {
                problems.push(format!("field name {} is repeated", field.name));
            }
            if field.max_length == 0 {
                problems.push(format!("{}: max_length must be positive", field.name));
            }
            match (field.field_type, field.scale) {
                (FieldType::Decimal, None) => {
                    problems.push(format!("{}: a decimal field needs a scale", field.name))
                }
                (FieldType::Decimal, Some(scale)) if scale > field.max_length => problems.push(
                    format!("{}: scale exceeds the field's total digits", field.name),
                ),
                (FieldType::Decimal, Some(_)) => {}
                (_, Some(_)) => {
                    problems.push(format!("{}: only decimal fields take a scale", field.name))
                }
                (_, None) => {}
            }
            if field.field_type == FieldType::DateMmddyyyy && field.max_length != 8 {
                problems.push(format!("{}: a date has max_length 8", field.name));
            }
        }
        if let Some(key) = &self.key {
            match self.field(key) {
                None => problems.push(format!("key {key} is not a field")),
                Some((_, field)) => {
                    if !field.required {
                        problems.push(format!("key {key} must be required"));
                    }
                    if !matches!(field.field_type, FieldType::Text | FieldType::Integer) {
                        problems.push(format!("key {key} must be text or integer"));
                    }
                }
            }
        }
        if problems.is_empty() {
            Ok(())
        } else {
            Err(problems)
        }
    }

    pub fn field(&self, name: &str) -> Option<(usize, &FieldDefinition)> {
        self.fields
            .iter()
            .enumerate()
            .find(|(_, field)| field.name == name)
    }

    pub fn key_index(&self) -> Option<usize> {
        self.key
            .as_deref()
            .and_then(|key| self.field(key))
            .map(|(index, _)| index)
    }

    /// Validates one record's verbatim values against the definition.
    pub fn validate_row(&self, values: &[String]) -> Result<(), RowError> {
        if values.len() != self.fields.len() {
            return Err(RowError {
                field: "(record)".to_owned(),
                reason: format!(
                    "expected {} fields, found {}",
                    self.fields.len(),
                    values.len()
                ),
            });
        }
        for (field, value) in self.fields.iter().zip(values) {
            check_value(field, value).map_err(|reason| RowError {
                field: field.name.clone(),
                reason,
            })?;
        }
        Ok(())
    }
}

/// Checks one value. An empty string is a null.
pub fn check_value(field: &FieldDefinition, value: &str) -> Result<(), String> {
    if value.is_empty() {
        return if field.required {
            Err("required value is empty".to_owned())
        } else {
            Ok(())
        };
    }
    let measured = measure(field.field_type, value)
        .ok_or_else(|| format!("{value:?} is not a valid {}", field.field_type.name()))?;
    if measured.length > field.max_length as usize {
        return Err(format!(
            "length {} exceeds max_length {}",
            measured.length, field.max_length
        ));
    }
    if let Some(scale) = field.scale
        && measured.fraction_digits > scale as usize
    {
        return Err(format!(
            "{} fraction digits exceed scale {scale}",
            measured.fraction_digits
        ));
    }
    if field.field_type == FieldType::Decimal {
        let whole_allowed = field.max_length - field.scale.unwrap_or(0);
        if measured.length - measured.fraction_digits > whole_allowed as usize {
            return Err(format!(
                "more than {whole_allowed} digits before the decimal point"
            ));
        }
    }
    Ok(())
}

/// What validation measures about one nonempty value of a given type.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Measured {
    /// Characters for text, digits for numbers, 8 for a date.
    pub length: usize,
    pub fraction_digits: usize,
}

/// Measures `value` as `field_type`, or returns `None` when it does not
/// parse as that type.
pub fn measure(field_type: FieldType, value: &str) -> Option<Measured> {
    match field_type {
        FieldType::Text => Some(Measured {
            length: value.chars().count(),
            fraction_digits: 0,
        }),
        FieldType::Integer => {
            let digits = value.strip_prefix(['-', '+']).unwrap_or(value);
            (!digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit())).then_some(Measured {
                length: digits.len(),
                fraction_digits: 0,
            })
        }
        FieldType::Decimal => {
            let unsigned = value.strip_prefix(['-', '+']).unwrap_or(value);
            let (whole, fraction) = unsigned.split_once('.').unwrap_or((unsigned, ""));
            let valid = !(whole.is_empty() && fraction.is_empty())
                && whole.bytes().all(|b| b.is_ascii_digit())
                && fraction.bytes().all(|b| b.is_ascii_digit());
            valid.then_some(Measured {
                length: whole.len() + fraction.len(),
                fraction_digits: fraction.len(),
            })
        }
        FieldType::DateMmddyyyy => {
            if value.len() != 8 || !value.bytes().all(|b| b.is_ascii_digit()) {
                return None;
            }
            let month: u32 = value[0..2].parse().ok()?;
            let day: u32 = value[2..4].parse().ok()?;
            let year: u32 = value[4..8].parse().ok()?;
            let leap =
                year.is_multiple_of(4) && (!year.is_multiple_of(100) || year.is_multiple_of(400));
            let days = match month {
                1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
                4 | 6 | 9 | 11 => 30,
                2 if leap => 29,
                2 => 28,
                _ => return None,
            };
            (year > 0 && (1..=days).contains(&day)).then_some(Measured {
                length: 8,
                fraction_digits: 0,
            })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn field(
        name: &str,
        field_type: FieldType,
        max_length: u32,
        scale: Option<u32>,
        required: bool,
    ) -> FieldDefinition {
        FieldDefinition {
            name: name.to_owned(),
            field_type,
            max_length,
            scale,
            required,
        }
    }

    #[test]
    fn rows_are_checked_against_each_claim() {
        let definition = TableDefinition {
            name: "t".to_owned(),
            fields: vec![
                field("ID", FieldType::Text, 9, None, true),
                field("AMT", FieldType::Decimal, 4, Some(2), false),
                field("DT", FieldType::DateMmddyyyy, 8, None, false),
                field("N", FieldType::Integer, 3, None, false),
            ],
            key: Some("ID".to_owned()),
        };
        assert!(definition.check_shape().is_ok());
        let row = |values: [&str; 4]| values.map(str::to_owned).to_vec();
        assert!(
            definition
                .validate_row(&row(["C00000001", "12.50", "02291980", "-12"]))
                .is_ok()
        );
        assert!(
            definition
                .validate_row(&row(["C00000001", "", "", ""]))
                .is_ok()
        );
        let error = |values| definition.validate_row(&row(values)).unwrap_err().field;
        assert_eq!(error(["", "", "", ""]), "ID");
        assert_eq!(error(["C000000010", "", "", ""]), "ID");
        assert_eq!(error(["C1", "123.4", "", ""]), "AMT");
        assert_eq!(error(["C1", "1.234", "", ""]), "AMT");
        assert_eq!(error(["C1", "", "02291981", ""]), "DT");
        assert_eq!(error(["C1", "", "", "1000"]), "N");
        let short = vec!["C1".to_owned(), String::new(), String::new()];
        assert_eq!(
            definition.validate_row(&short).unwrap_err().field,
            "(record)"
        );
    }

    #[test]
    fn shape_rules_reject_inconsistent_definitions() {
        let definition = TableDefinition {
            name: "t".to_owned(),
            fields: vec![
                field("A", FieldType::Text, 9, Some(1), false),
                field("A", FieldType::Decimal, 4, None, false),
            ],
            key: Some("A".to_owned()),
        };
        let problems = definition.check_shape().unwrap_err();
        assert_eq!(problems.len(), 4, "{problems:?}");
    }
}
