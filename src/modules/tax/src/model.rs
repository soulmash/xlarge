//! The tax rate as it crosses the wire.

use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use surrealdb::types::SurrealValue;

/// serde names the fields for the wire, `SurrealValue` for the database.
///
/// `rate` is a per cent and a `Decimal` all the way down: `TYPE decimal` in the
/// schema, a string on the wire (docs/module-contract.md rule 13).
#[derive(Debug, Clone, Serialize, Deserialize, SurrealValue)]
#[serde(rename_all = "camelCase")]
pub struct Record {
    pub id: String,
    pub code: String,
    pub name: String,
    pub rate: Decimal,
    /// `sale` or `purchase`.
    pub side: String,
    /// The declaration line this rate feeds. A label, not a form box (spec 178).
    /// Absent until somebody names one.
    #[serde(default)]
    pub declaration_tag: Option<String>,
    /// The tax amount, as a formula. Absent means the per cent. The names it
    /// may use are `base`, `quantity`, `unit_price` and `rate`.
    #[serde(default)]
    pub formula: Option<String>,
    /// Put away rather than deleted: the row is still here, and a document
    /// that used it still names it.
    pub archived: bool,
    pub version: i64,
}

/// What a caller may set. Deliberately not the same type as the record: a
/// client cannot choose an id, a version, or whether the row is put away.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NewRecord {
    pub code: String,
    pub name: String,
    /// The per cent: 20 is twenty per cent. A form sends the text typed.
    pub rate: Decimal,
    pub side: String,
    /// The declaration line this rate feeds. Left out, the rate has none.
    #[serde(default)]
    pub declaration_tag: Option<String>,
    /// The tax amount as a formula. Left out, or empty, the per cent is the amount.
    #[serde(default)]
    pub formula: Option<String>,
}

/// What may change about a rate once it is made: its name. Its code, per cent
/// and side are what documents were priced with, so a new rate is a new row.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Change {
    pub id: String,
    /// The version the caller read. Contract rule 5: no silent overwrite.
    pub version: i64,
    #[serde(default, deserialize_with = "xlarge_platform::wire::mentioned")]
    pub name: Option<String>,
    /// Set, or clear with an empty value. Left out, the tag stays.
    #[serde(default, deserialize_with = "xlarge_platform::wire::mentioned")]
    pub declaration_tag: Option<Option<String>>,
}

/// What a list may be narrowed or widened to, alongside the page.
///
/// A rate put away is left out unless asked for; `side` narrows to the rates
/// for selling or for buying, which is what a document line's picker asks.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Filter {
    #[serde(default)]
    pub include_archived: bool,
    #[serde(default)]
    pub side: Option<String>,
}

/// One row by id. A read names a row; it does not have to have read it first.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ById {
    pub id: String,
}

/// One row, at the version the caller read it at.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct At {
    pub id: String,
    pub version: i64,
}
