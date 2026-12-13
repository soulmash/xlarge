//! Dealers as they cross the wire (spec 086).

use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use surrealdb::types::SurrealValue;

/// The four tiers, cheapest last.
pub const TIERS: [&str; 4] = ["standard", "silver", "gold", "platinum"];

/// A dealer's card.
#[derive(Debug, Clone, Serialize, Deserialize, SurrealValue)]
#[serde(rename_all = "camelCase")]
pub struct Dealer {
    /// The partner's id, which is the card's.
    pub id: String,
    pub partner: String,
    /// The partner's name, through the link partners publishes.
    pub name: String,
    pub territory: Option<String>,
    pub tier: String,
    pub credit_limit: Option<Decimal>,
    pub note: Option<String>,
    pub active: bool,
    /// On the public reseller list. Off until somebody lists the card.
    pub listed: bool,
    pub version: i64,
}

/// A dealer as the screens show it: its card, its link and what it owes.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DealerView {
    #[serde(flatten)]
    pub card: Dealer,
    pub link: Option<Link>,
    /// Open invoices and orders held through the door, in the workspace's
    /// currency.
    pub owed: Decimal,
    /// What the limit still leaves, where there is one.
    pub left: Option<Decimal>,
    pub currency: String,
    /// Whether an invitation may be made now: no link, or a pending or
    /// revoked one.
    pub invitable: bool,
    pub revocable: bool,
    pub archivable: bool,
    pub restorable: bool,
}

/// A partner's slot: its card if it is a dealer.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PartnerCard {
    pub id: String,
    pub dealer: bool,
    pub card: Option<Dealer>,
}

/// A dealer's link, as its business sees it on the dealer's screen.
#[derive(Debug, Clone, Serialize, Deserialize, SurrealValue)]
#[serde(rename_all = "camelCase")]
pub struct Link {
    pub id: String,
    pub state: String,
    pub business_id: Option<String>,
    pub business_name: Option<String>,
    pub invited_at: Option<chrono::DateTime<chrono::Utc>>,
    pub code_until: Option<chrono::DateTime<chrono::Utc>>,
    pub claimed_at: Option<chrono::DateTime<chrono::Utc>>,
    pub revoked_at: Option<chrono::DateTime<chrono::Utc>>,
    pub last_call_at: Option<chrono::DateTime<chrono::Utc>>,
    pub version: i64,
}

/// Marking a partner as a dealer.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NewDealer {
    /// The partner, by id.
    pub partner: String,
    #[serde(default)]
    pub tier: Option<String>,
    #[serde(default)]
    pub territory: Option<String>,
    #[serde(default)]
    pub credit_limit: Option<Decimal>,
    #[serde(default)]
    pub note: Option<String>,
    /// On the public reseller list. Off when the caller leaves it out.
    #[serde(default)]
    pub listed: bool,
}

/// What a card's change names, and only that (contract rule 17). The
/// partner is not here: it is fixed when the card is made.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DealerChange {
    pub id: String,
    pub version: i64,
    #[serde(default, deserialize_with = "xlarge_platform::wire::mentioned")]
    pub tier: Option<String>,
    #[serde(default, deserialize_with = "xlarge_platform::wire::mentioned")]
    pub territory: Option<Option<String>>,
    #[serde(default, deserialize_with = "xlarge_platform::wire::mentioned")]
    pub credit_limit: Option<Option<Decimal>>,
    #[serde(default, deserialize_with = "xlarge_platform::wire::mentioned")]
    pub note: Option<Option<String>>,
    #[serde(default, deserialize_with = "xlarge_platform::wire::mentioned")]
    pub listed: Option<bool>,
}

/// What the public reseller list shows. A name, a city and a tier. No price,
/// no credit and no address.
#[derive(Debug, Clone, Serialize, Deserialize, SurrealValue)]
#[serde(rename_all = "camelCase")]
pub struct Reseller {
    pub id: String,
    pub name: String,
    pub city: Option<String>,
    pub tier: String,
}

/// A city filter for the public list. Empty is every listed reseller.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DirectoryQuery {
    #[serde(default)]
    pub city: String,
}

/// One product in the catalog, as the screen shows it.
#[derive(Debug, Clone, Serialize, Deserialize, SurrealValue)]
#[serde(rename_all = "camelCase")]
pub struct Price {
    /// The product's id, which is the row's.
    pub id: String,
    /// The product's SKU, as a form names it.
    pub product: String,
    pub sku: String,
    pub name: String,
    pub price: Decimal,
    pub vat: String,
    pub active: bool,
    pub version: i64,
}

/// Opening a product to the dealers, or changing its price.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Opening {
    /// The product's SKU.
    pub product: String,
    pub price: Decimal,
    /// A VAT rate's code.
    pub vat: String,
    /// The catalog row's version, as it was read. `0` is a product not opened yet.
    #[serde(default)]
    pub version: i64,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PriceChange {
    pub id: String,
    pub version: i64,
    #[serde(default)]
    pub price: Option<Decimal>,
    #[serde(default)]
    pub vat: Option<String>,
}

/// A tier and what it takes off.
#[derive(Debug, Clone, Serialize, Deserialize, SurrealValue)]
#[serde(rename_all = "camelCase")]
pub struct Tier {
    pub id: String,
    pub discount: Decimal,
    /// `0` when nobody has set this tier yet.
    pub version: i64,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TierChange {
    pub id: String,
    pub discount: Decimal,
    /// The version the caller read. `0` is a tier with no row yet.
    #[serde(default)]
    pub version: i64,
}

/// The brand page's text.
#[derive(Debug, Clone, Serialize, Deserialize, SurrealValue)]
#[serde(rename_all = "camelCase")]
pub struct Brand {
    pub id: String,
    pub text: Option<String>,
    pub version: i64,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BrandChange {
    pub version: i64,
    #[serde(default, deserialize_with = "xlarge_platform::wire::mentioned")]
    pub text: Option<Option<String>>,
}

/// An invitation, made: the code, shown once and never again, and how long
/// it is good for. `secret` is a name the chain always hides.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Invitation {
    pub id: String,
    pub secret: String,
    pub until: chrono::DateTime<chrono::Utc>,
}

/// A claim, as the door hands it to the registry.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Claim {
    /// The invitation's code.
    pub secret: String,
    pub business_id: String,
    pub business_name: String,
}

/// A claim's answer: the key, shown once.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Claimed {
    /// The link's id.
    pub id: String,
    pub secret: String,
}

/// What the door's caller is: a link, its dealer, the dealer's partner and
/// tier. Resolved from a key alone (856).
#[derive(Debug, Clone, Serialize, Deserialize, SurrealValue)]
#[serde(rename_all = "camelCase")]
pub struct Caller {
    pub link: String,
    pub dealer: String,
    pub tier: String,
}

/// One line of an order through the door: a SKU and a quantity, never a
/// price (369).
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct OrderLine {
    pub sku: String,
    pub qty: Decimal,
}

/// An order through the door.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NewOrder {
    pub lines: Vec<OrderLine>,
    #[serde(default)]
    pub note: Option<String>,
    #[serde(default)]
    pub reference: Option<String>,
}

/// One line of an order held, at the server's price.
#[derive(Debug, Clone, Serialize, Deserialize, SurrealValue)]
#[serde(rename_all = "camelCase")]
pub struct HeldLine {
    pub product: String,
    pub sku: String,
    pub qty: Decimal,
    pub price: Decimal,
    pub vat: String,
    pub rate: Decimal,
}

/// An order through the door, as kept here.
#[derive(Debug, Clone, Serialize, Deserialize, SurrealValue)]
#[serde(rename_all = "camelCase")]
pub struct Held {
    pub id: String,
    pub dealer: String,
    pub link: String,
    pub reference: Option<String>,
    pub note: Option<String>,
    pub amount: Decimal,
    pub currency: String,
    pub lines: Vec<HeldLine>,
    pub state: String,
    pub sales_order: Option<String>,
    pub created_at: chrono::DateTime<chrono::Utc>,
}

/// The sales order an order through the door became.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Made {
    pub id: String,
    pub sales_order: String,
}

/// A website lead offered to one reseller. The place stays off the wire.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Assignment {
    /// The lead's id, which is the row's.
    pub id: String,
    pub dealer: String,
    /// `place` when the country, city and province named the reseller, or
    /// `manual` when a person did.
    pub how: String,
    /// `offered`, `accepted` or `declined`.
    pub state: String,
    pub version: i64,
}

/// Offering a website lead: by its place, or to the reseller a person names.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct AssignIn {
    pub lead: String,
    /// Set to name the reseller. Left out, the place names one.
    #[serde(default)]
    pub dealer: Option<String>,
    #[serde(default)]
    pub country: Option<String>,
    #[serde(default)]
    pub city: Option<String>,
    #[serde(default)]
    pub province: Option<String>,
}

/// The reseller's answer, at the version they were shown.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct LeadAnswer {
    pub id: String,
    pub version: i64,
    pub accept: bool,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ById {
    pub id: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct At {
    pub id: String,
    pub version: i64,
}

/// What a list may be widened to.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Filter {
    #[serde(default)]
    pub include_archived: bool,
}
