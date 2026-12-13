use std::collections::{BTreeMap, BTreeSet};

use crate::error::{AppError, Result};

use super::Target;

/// A header or a choice as it is compared: no spaces, underscores or dashes,
/// the Turkish I's made one, lower case.
pub fn fold(text: &str) -> String {
    text.trim()
        .chars()
        .filter(|c| !c.is_whitespace() && *c != '_' && *c != '-')
        .map(|c| match c {
            // turkish-on-purpose: the Turkish I's are what this fold exists for.
            'İ' | 'I' | 'ı' => 'i',
            other => other,
        })
        .flat_map(char::to_lowercase)
        .collect()
}

/// Which column feeds which field, and which headers feed nothing.
///
/// A mapping given now wins; then a header that names a field or its label;
/// then the mapping the last job for the same action used, so a file exported
/// the same way twice is recognised the second time.
pub fn resolve(
    headers: &[String],
    target: &Target,
    given: Option<&BTreeMap<String, String>>,
    previous: Option<&BTreeMap<String, String>>,
) -> Result<(BTreeMap<usize, String>, Vec<String>)> {
    let fields: BTreeSet<&str> = target.columns.iter().map(|c| c.field.as_str()).collect();
    for said in given.into_iter().flat_map(BTreeMap::values) {
        if !fields.contains(said.as_str()) {
            return Err(AppError::new("imports.no_such_field")
                .on_field("mapping")
                .with("field", said));
        }
    }
    let mut mapping = BTreeMap::new();
    let mut ignored = vec![];
    for (at, header) in headers.iter().enumerate() {
        let folded = fold(header);
        let named = given
            .and_then(|m| m.iter().find(|(h, _)| fold(h) == folded))
            .map(|(_, field)| field.clone())
            .or_else(|| {
                target
                    .columns
                    .iter()
                    .find(|c| c.names.contains(&folded))
                    .map(|c| c.field.clone())
            })
            .or_else(|| {
                previous
                    .and_then(|m| m.iter().find(|(h, _)| fold(h) == folded))
                    .map(|(_, field)| field.clone())
                    .filter(|field| fields.contains(field.as_str()))
            });
        match named {
            Some(field) => {
                if mapping.values().any(|taken| *taken == field) {
                    return Err(AppError::new("imports.column_twice")
                        .on_field("file")
                        .with("field", field));
                }
                mapping.insert(at, field);
            }
            None if header.trim().is_empty() => {}
            None => ignored.push(header.clone()),
        }
    }
    for column in target.columns.iter().filter(|c| c.required) {
        if !mapping.values().any(|field| *field == column.field) {
            return Err(AppError::new("imports.missing_column")
                .on_field("file")
                .with("field", &column.label));
        }
    }
    Ok((mapping, ignored))
}

/// The apostrophe the export puts before a cell a spreadsheet would read as a
/// formula (`report::to_csv`), taken off again.
pub(super) fn undefused(cell: &str) -> &str {
    match cell.strip_prefix('\'') {
        Some(rest) if crate::report::starts_a_formula(rest) => rest,
        _ => cell,
    }
}

/// One row as the action's input, or the reason it cannot be — shared by the
/// check and the load, so the two cannot disagree about a row.
///
/// Empty cells are left out, so the action decides; a form's default is never
/// applied on the file's behalf.
pub fn row_input(
    cells: &[String],
    mapping: &BTreeMap<usize, String>,
    target: &Target,
    delimiter: u8,
) -> std::result::Result<serde_json::Value, AppError> {
    let mut input = serde_json::Map::new();
    for (at, field) in mapping {
        let Some(column) = target.columns.iter().find(|c| c.field == *field) else {
            continue;
        };
        let raw = cells.get(*at).map(String::as_str).unwrap_or("");
        let cell = undefused(raw.trim()).trim();
        if cell.is_empty() {
            continue;
        }
        let value = match column.kind.as_str() {
            "choice" => {
                let folded = fold(cell);
                let Some(choice) = column.options.iter().find(|o| o.names.contains(&folded)) else {
                    return Err(AppError::new("imports.not_an_option").on_field(field));
                };
                choice.value.clone()
            }
            "date" => {
                day_of(cell).ok_or_else(|| AppError::new("imports.not_a_day").on_field(field))?
            }
            "decimal" | "money" => number_of(cell, delimiter).map_err(|why| why.on_field(field))?,
            // A box ticked or not, in the words a spreadsheet uses for it, in
            // either language; anything else is a question, not a guess.
            "flag" => {
                let folded = fold(cell);
                let answer = if ["yes", "true", "1", "x", "evet", "var", "on"]
                    .contains(&folded.as_str())
                {
                    true
                } else if ["no", "false", "0", "hayir", "yok", "off"].contains(&folded.as_str()) {
                    false
                } else {
                    return Err(AppError::new("imports.not_a_flag").on_field(field));
                };
                input.insert(field.clone(), serde_json::Value::Bool(answer));
                continue;
            }
            _ => cell.to_string(),
        };
        // No address rule of its own here. This used to refuse a cell holding
        // no `@`, which was a third answer to "is this an address": looser than
        // the browser's and looser than the door's, so a spreadsheet loaded
        // what a person typing the same text could not. The rule belongs where
        // every caller meets it — the owning module's schema, which refuses
        // with the same `field.not_an_email` on the same field — and the row's
        // status carries that refusal as it carries any other.
        input.insert(field.clone(), serde_json::Value::String(value));
    }
    for column in target.columns.iter().filter(|c| c.required) {
        if !input.contains_key(&column.field) {
            return Err(AppError::new("field.required").on_field(&column.field));
        }
    }
    Ok(serde_json::Value::Object(input))
}

/// `2026-01-15`, or `15.01.2026` / `15/01/2026` as a Turkish spreadsheet
/// writes it, as `2026-01-15`.
pub(super) fn day_of(cell: &str) -> Option<String> {
    if chrono::NaiveDate::parse_from_str(cell, "%Y-%m-%d").is_ok() {
        return Some(cell.to_string());
    }
    // The year is written in full, or the day is not read. `%Y` takes `26` for
    // the year 26 and a birth date thirty centuries off is worse than a
    // refusal the person can see and fix.
    let year = cell.rsplit(['.', '/']).next().unwrap_or_default();
    if year.len() != 4 || !year.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    for format in ["%d.%m.%Y", "%d/%m/%Y"] {
        if let Ok(day) = chrono::NaiveDate::parse_from_str(cell, format) {
            return Some(day.format("%Y-%m-%d").to_string());
        }
    }
    None
}

/// A decimal as the action reads it, or why it cannot be read.
///
/// A semicolon or a tab file is read the way a Turkish spreadsheet writes
/// one, a comma for the mark. In a comma file the comma is the delimiter, so a
/// point is the only mark there is — and `10.000`, a lone point with three
/// digits behind it, is still the question it cannot answer, and is refused
/// the same way rather than read as ten (the phase-3 audit).
pub(super) fn number_of(cell: &str, delimiter: u8) -> std::result::Result<String, AppError> {
    let text = if delimiter == b',' {
        if cell.matches('.').count() == 1 && groups_thousands(cell) {
            return Err(AppError::new("imports.number_two_ways"));
        }
        cell.to_string()
    } else {
        as_turkish_excel_writes_it(cell)?
    };
    text.parse::<rust_decimal::Decimal>()
        .map(|_| text)
        .map_err(|_| AppError::new("imports.not_a_number"))
}

/// The number as the spreadsheet that chose the semicolon writes it: a comma
/// is the decimal mark and a point groups thousands, which is how the same
/// Excel writes both.
///
/// `12.345` is the hard one. In that sheet it is twelve thousand three hundred
/// and forty-five; from a person used to a point it is twelve and a bit. The
/// two readings are a thousandfold apart, and a mass booked a thousandfold
/// wrong is the mistake this product spent a review on already (ADR 0019), so
/// a lone point with exactly three digits behind it is refused and the person
/// writes it a way that says which they meant.
fn as_turkish_excel_writes_it(cell: &str) -> std::result::Result<String, AppError> {
    let Some((whole, fraction)) = cell.split_once(',') else {
        if cell.matches('.').count() == 1 && groups_thousands(cell) {
            return Err(AppError::new("imports.number_two_ways"));
        }
        // Two points are no question at all, and a point that groups nothing
        // is the decimal mark of somebody who writes them that way.
        return Ok(if cell.matches('.').count() > 1 {
            cell.replace('.', "")
        } else {
            cell.to_string()
        });
    };
    if whole.contains('.') && !groups_thousands(whole) {
        return Err(AppError::new("imports.not_a_number"));
    }
    Ok(format!("{}.{fraction}", whole.replace('.', "")))
}

/// Whether the whole part of a number is written in thousands: one to three
/// digits, then a point and exactly three digits, as often as it takes. A
/// first group that starts with a nought groups nothing — nobody writes a
/// thousand as `0.125` — so `0.125` is a decimal in any file.
fn groups_thousands(whole: &str) -> bool {
    let mut groups = whole.strip_prefix(['+', '-']).unwrap_or(whole).split('.');
    let first = groups.next().unwrap_or_default();
    if first.is_empty()
        || first.len() > 3
        || first.starts_with('0')
        || !first.chars().all(|c| c.is_ascii_digit())
    {
        return false;
    }
    groups.all(|group| group.len() == 3 && group.chars().all(|c| c.is_ascii_digit()))
}
