//! A repair order as it crosses the wire (spec 094).

use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use surrealdb::types::SurrealValue;

/// One line of a repair: a spare part off its shelf, or hours of labour.
#[derive(Debug, Clone, Serialize, Deserialize, SurrealValue)]
#[serde(rename_all = "camelCase")]
pub struct Used {
    pub kind: String,
    pub sku: Option<String>,
    /// The part's batch or serial, where it is kept so.
    pub lot: Option<String>,
    pub name: String,
    pub qty: Decimal,
    pub price: Decimal,
    pub vat: String,
    pub rate: Decimal,
    pub chargeable: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, SurrealValue)]
#[serde(rename_all = "camelCase")]
pub struct OrderRow {
    pub id: String,
    pub code: String,
    pub product: String,
    pub sku: String,
    pub product_name: String,
    pub lot: Option<String>,
    pub partner: Option<String>,
    pub partner_name: Option<String>,
    pub priority: i64,
    pub reference: Option<String>,
    pub description: String,
    pub planned_at: Option<chrono::DateTime<chrono::Utc>>,
    pub shelf: String,
    pub state: String,
    pub used: Vec<Used>,
    pub parts_cost: Option<Decimal>,
    pub repaired_at: Option<chrono::DateTime<chrono::Utc>>,
    pub reason: Option<String>,
    pub invoice: Option<String>,
    pub warranty_months: Option<i64>,
    pub version: i64,
}

/// One row of the repairs list. An open order also says what its parts are
/// expected to cost today (spec 094, decision 5).
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ListedOrder {
    #[serde(flatten)]
    pub row: OrderRow,
    pub expected_cost: Option<Decimal>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UsedView {
    pub position: usize,
    #[serde(flatten)]
    pub line: Used,
    pub net: Decimal,
    pub tax: Decimal,
    pub gross: Decimal,
}

/// The warranty of the unit an order names, where it is known.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Warranty {
    pub delivered_on: String,
    pub until: String,
    pub under: bool,
}

/// One step of a repair order's fixed way through the workshop (spec 178),
/// and whether the order is at it or past it.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StageStep {
    pub key: String,
    pub position: usize,
    pub current: bool,
    pub reached: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Order {
    #[serde(flatten)]
    pub row: OrderRow,
    #[serde(rename = "items")]
    pub views: Vec<UsedView>,
    pub net: Decimal,
    pub vat: Decimal,
    pub gross: Decimal,
    pub charged: Decimal,
    /// What the parts are expected to cost at today's average, while open.
    pub expected_cost: Option<Decimal>,
    pub warranty: Option<Warranty>,
    /// "Under warranty until 2027-03-10", or since, for the card.
    pub warranty_text: Option<String>,
    /// The order's way through the workshop, draft to repaired (spec 178).
    pub stages: Vec<StageStep>,
    pub draft: bool,
    pub confirmed: bool,
    pub under_repair: bool,
    pub open: bool,
    pub invoiceable: bool,
}

/// What an order's printed label says (spec 178): its number is the first
/// column, and so the thing its QR code carries.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LabelRow {
    pub code: String,
    pub sku: String,
    pub lot: Option<String>,
    pub partner_name: Option<String>,
    pub description: String,
    pub state: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NewOrder {
    /// The product brought in, by SKU.
    pub product: String,
    pub description: String,
    /// The unit's batch or serial code.
    #[serde(default)]
    pub lot: Option<String>,
    #[serde(default)]
    pub partner: Option<String>,
    #[serde(default, deserialize_with = "xlarge_platform::wire::optional_whole")]
    pub priority: Option<i64>,
    #[serde(default)]
    pub reference: Option<String>,
    /// A day and a time where the workspace is.
    #[serde(default)]
    pub planned_at: Option<String>,
    /// An internal place of stock's, by code; the first one when none.
    #[serde(default)]
    pub shelf: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct OrderChange {
    pub id: String,
    pub version: i64,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default, deserialize_with = "xlarge_platform::wire::optional_whole")]
    pub priority: Option<i64>,
    #[serde(default, deserialize_with = "xlarge_platform::wire::mentioned")]
    pub reference: Option<Option<String>>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NewPart {
    pub id: String,
    pub version: i64,
    /// The part, by SKU or barcode.
    pub product: String,
    pub qty: rust_decimal::Decimal,
    /// The part's batch or serial, where it is kept so.
    #[serde(default)]
    pub lot: Option<String>,
    #[serde(default)]
    pub price: Option<Decimal>,
    #[serde(default)]
    pub vat: Option<String>,
    /// Not charged under warranty unless said.
    #[serde(default)]
    pub chargeable: Option<bool>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NewLabour {
    pub id: String,
    pub version: i64,
    pub description: String,
    pub hours: Decimal,
    pub rate: Decimal,
    pub vat: String,
    #[serde(default)]
    pub chargeable: Option<bool>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct LineGone {
    pub id: String,
    pub version: i64,
    #[serde(deserialize_with = "xlarge_platform::wire::whole")]
    pub position: i64,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct At {
    pub id: String,
    pub version: i64,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Cancelling {
    pub id: String,
    pub version: i64,
    pub reason: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ById {
    pub id: String,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OrderFilter {
    #[serde(default)]
    pub state: Option<String>,
}

/// A product's warranty months, set by a manager.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct WarrantyMonths {
    /// The product, by SKU.
    pub product: String,
    #[serde(default, deserialize_with = "xlarge_platform::wire::optional_whole")]
    pub months: Option<i64>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Invoiced {
    pub invoice: String,
    pub lines: usize,
}

/// The quote sent for a repair's chargeable lines.
#[derive(Debug, Clone, Serialize, Deserialize, SurrealValue)]
#[serde(rename_all = "camelCase")]
pub struct CustomerQuote {
    pub id: String,
    pub order: String,
    /// The sales quote, by id.
    pub quote: String,
    /// `draft`, `sent`, `accepted`, `rejected` or `superseded`.
    pub state: String,
    pub accepted: bool,
    pub lines: i64,
    pub gross: Decimal,
    pub version: i64,
}

/// A part taken off the product.
#[derive(Debug, Clone, Serialize, Deserialize, SurrealValue)]
#[serde(rename_all = "camelCase")]
pub struct Removed {
    pub id: String,
    pub order: String,
    pub sku: String,
    pub name: String,
    pub qty: Decimal,
    pub lot: Option<String>,
    /// `stock` or `scrap`.
    pub destination: String,
    pub shelf: String,
    pub posted: bool,
    pub version: i64,
}

/// The product received, and sent back.
#[derive(Debug, Clone, Serialize, Deserialize, SurrealValue)]
#[serde(rename_all = "camelCase")]
pub struct Goods {
    pub id: String,
    pub order: String,
    pub received: bool,
    pub returned: bool,
    pub version: i64,
}

/// A part taken off: back to a shelf, or to scrap.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RemovePart {
    pub id: String,
    pub version: i64,
    /// The part, by SKU or barcode.
    pub product: String,
    pub qty: Decimal,
    #[serde(default)]
    pub lot: Option<String>,
    /// `stock` or `scrap`.
    pub destination: String,
    /// The shelf it returns to, or leaves; the order's shelf when none.
    #[serde(default)]
    pub shelf: Option<String>,
}
