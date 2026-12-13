//! The lunch card and its wire shapes.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use surrealdb::types::SurrealValue;

#[derive(Debug, Clone, Serialize, Deserialize, SurrealValue)]
#[serde(rename_all = "camelCase")]
pub struct Supplier {
    pub id: String,
    pub name: String,
    pub email: Option<String>,
    pub phone: Option<String>,
    pub archived: bool,
    pub version: i64,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NewSupplier {
    pub name: String,
    #[serde(default)]
    pub email: Option<String>,
    #[serde(default)]
    pub phone: Option<String>,
}

/// A correction of a supplier. A field left out stays. An empty e-mail or
/// phone clears it.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SupplierEdit {
    pub id: String,
    pub version: i64,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub email: Option<String>,
    #[serde(default)]
    pub phone: Option<String>,
    #[serde(default)]
    pub archived: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize, SurrealValue)]
#[serde(rename_all = "camelCase")]
pub struct Menu {
    pub id: String,
    pub day: String,
    pub supplier: String,
    pub supplier_name: String,
    pub note: Option<String>,
    pub version: i64,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NewMenu {
    pub day: String,
    pub supplier: String,
    #[serde(default)]
    pub note: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, SurrealValue)]
#[serde(rename_all = "camelCase")]
pub struct Item {
    pub id: String,
    pub name: String,
    /// Whole minor currency units.
    pub price: i64,
    pub currency: String,
    pub vegetarian: bool,
    pub version: i64,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NewItem {
    pub day: String,
    pub name: String,
    /// Whole minor currency units, sent as text by a box or a number by a script.
    #[serde(deserialize_with = "xlarge_platform::wire::whole")]
    pub price: i64,
    #[serde(default)]
    pub vegetarian: bool,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ItemEdit {
    pub id: String,
    pub version: i64,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default, deserialize_with = "xlarge_platform::wire::optional_whole")]
    pub price: Option<i64>,
    #[serde(default)]
    pub vegetarian: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize, SurrealValue)]
#[serde(rename_all = "camelCase")]
pub struct Line {
    pub id: String,
    pub item: String,
    pub name: String,
    /// Whole minor currency units, copied when the line was written.
    pub price: i64,
    pub currency: String,
    pub quantity: i64,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NewLine {
    pub item: String,
    #[serde(default = "one", deserialize_with = "xlarge_platform::wire::whole")]
    pub quantity: i64,
}

fn one() -> i64 {
    1
}

#[derive(Debug, Clone, Serialize, Deserialize, SurrealValue)]
#[serde(rename_all = "camelCase")]
pub struct Order {
    pub id: String,
    pub day: String,
    pub person: String,
    pub state: String,
    pub placed_at: DateTime<Utc>,
    pub sent_at: Option<DateTime<Utc>>,
    pub version: i64,
    /// Whole minor currency units.
    pub total: i64,
    pub currency: String,
    pub lines: Vec<Line>,
}

#[derive(Debug, Clone, Serialize, Deserialize, SurrealValue)]
#[serde(rename_all = "camelCase")]
pub struct Day {
    pub day: String,
    pub menu: Option<Menu>,
    pub items: Vec<Item>,
    pub mine: Option<Order>,
    /// This person's balance in whole minor currency units.
    pub balance: i64,
    pub currency: String,
    /// The local time after which an order closes.
    pub closes_at: DateTime<Utc>,
    pub may_order: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, SurrealValue)]
#[serde(rename_all = "camelCase")]
pub struct Balance {
    pub person: String,
    /// Whole minor currency units.
    pub balance: i64,
    pub currency: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, SurrealValue)]
#[serde(rename_all = "camelCase")]
pub struct BalanceRow {
    pub person: String,
    pub name: Option<String>,
    pub balance: i64,
    pub currency: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, SurrealValue)]
#[serde(rename_all = "camelCase")]
pub struct DayOrder {
    pub id: String,
    pub person: String,
    pub name: Option<String>,
    pub state: String,
    pub total: i64,
    pub currency: String,
    pub lines: Vec<Line>,
}

#[derive(Debug, Clone, Deserialize, SurrealValue)]
pub struct DayOrderLite {
    pub id: String,
    pub person: String,
    pub name: Option<String>,
    pub state: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, SurrealValue)]
#[serde(rename_all = "camelCase")]
pub struct DayView {
    pub day: String,
    pub supplier: Option<String>,
    pub supplier_name: Option<String>,
    pub orders: Vec<DayOrder>,
    /// Whole minor currency units.
    pub total: i64,
    pub currency: String,
    pub sent: bool,
    pub closes_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TopUp {
    pub person: String,
    #[serde(deserialize_with = "xlarge_platform::wire::whole")]
    pub amount: i64,
    #[serde(default)]
    pub note: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Cutoff {
    /// `HH:MM`, where the workspace is.
    pub cutoff: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, SurrealValue)]
#[serde(rename_all = "camelCase")]
pub struct Sent {
    pub day: String,
    pub orders: i64,
    /// Whole minor currency units.
    pub total: i64,
    pub currency: String,
    pub address: String,
}
