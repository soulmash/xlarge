//! The unit record as it crosses the wire.

use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use surrealdb::types::SurrealValue;

/// serde names the fields for the wire, `SurrealValue` for the database.
///
/// `factor` is a `Decimal` all the way down: `TYPE decimal` in the schema, a
/// string on the wire. A float would make `0.001` not quite a gram
/// (docs/module-contract.md rule 13).
#[derive(Debug, Clone, Serialize, Deserialize, SurrealValue)]
#[serde(rename_all = "camelCase")]
pub struct Record {
    pub id: String,
    pub code: String,
    pub name: String,
    /// How a document writes it, when somebody said: µS/cm (spec 010).
    pub symbol: Option<String>,
    pub category: String,
    pub factor: Decimal,
    pub version: i64,
}

/// What a caller may set. Deliberately not the same type as the record: a
/// client cannot choose an id or a version.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NewRecord {
    pub code: String,
    pub name: String,
    pub category: String,
    /// How many of the category's base unit one of these is. A base unit is
    /// simply the one whose factor is 1.
    pub factor: Decimal,
    /// How a document writes it; its code when left out.
    #[serde(default)]
    pub symbol: Option<String>,
}

/// What may change about a unit once it is made: its name and its symbol. Its
/// code, what it measures and its factor are what other rows were written
/// against, so they stay.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct UnitEdit {
    pub id: String,
    pub version: i64,
    #[serde(default, deserialize_with = "xlarge_platform::wire::mentioned")]
    pub name: Option<String>,
    /// Absent: left alone. `null` or an empty text: taken away, so the code
    /// is printed again. Any other text: the new symbol.
    #[serde(default, deserialize_with = "xlarge_platform::wire::mentioned")]
    pub symbol: Option<Option<String>>,
}

/// Which unit a screen or a caller is asking about.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ById {
    pub id: String,
}

/// A quantity to convert, and the unit to convert it into.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Conversion {
    pub amount: Decimal,
    pub from: String,
    pub to: String,
}

/// What a conversion answers with.
///
/// The converted amount is returned, never written: a unit row holds its factor
/// and nothing else, and every conversion is worked out again from those
/// (docs/invariants.md 205). A stored conversion is a number that goes stale
/// the day somebody corrects a factor.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Converted {
    pub amount: Decimal,
    pub unit: String,
    pub category: String,
}
