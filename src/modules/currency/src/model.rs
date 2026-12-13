//! A currency and a day's rate, as they cross the wire.

use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use surrealdb::types::SurrealValue;

/// A currency. `base` is whether it is the workspace's own, which lives on the
/// workspace and is worked out when the row is read.
#[derive(Debug, Clone, Serialize, Deserialize, SurrealValue)]
#[serde(rename_all = "camelCase")]
pub struct Record {
    pub id: String,
    pub code: String,
    pub name: String,
    pub places: i64,
    /// Offered for a document. The workspace's own is offered either way.
    pub in_use: bool,
    pub base: bool,
    pub version: i64,
}

/// A day's rate: what one of `currency` was worth in the workspace's own.
#[derive(Debug, Clone, Serialize, Deserialize, SurrealValue)]
#[serde(rename_all = "camelCase")]
pub struct Rate {
    pub id: String,
    pub currency: String,
    pub day: String,
    pub rate: Decimal,
    /// `manual` or `tcmb`.
    pub source: String,
    pub entered_by: String,
}

/// Which currencies a list shows: those offered for a document, unless asked
/// for every one.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Filter {
    /// `all` for every currency on the list; anything else, the ones in use.
    #[serde(default)]
    pub show: Option<String>,
}

/// A day's rate, typed in. The currency is named by its row — what a form on
/// the currency's own screen sends — or by its code, which is what anybody
/// else sends. The day is the workspace's today when left out.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SettingRate {
    #[serde(default)]
    pub id: Option<String>,
    #[serde(default)]
    pub currency: Option<String>,
    #[serde(default)]
    pub day: Option<String>,
    pub rate: Decimal,
}

/// Whose rates a list shows: one currency's, by its row, or everybody's.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RatesOf {
    #[serde(default)]
    pub id: Option<String>,
}

/// One row by id.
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
