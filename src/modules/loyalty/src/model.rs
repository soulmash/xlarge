//! Loyalty as it crosses the wire.

use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use surrealdb::types::SurrealValue;

#[derive(Debug, Clone, Serialize, Deserialize, SurrealValue)]
#[serde(rename_all = "camelCase")]
pub struct Program {
    pub id: String,
    pub company: String,
    pub code: String,
    pub name: String,
    pub kind: String,
    pub active: bool,
    pub points_per_kurus: Decimal,
    pub percent: Decimal,
    pub buy_qty: i64,
    pub get_qty: i64,
    pub product: Option<String>,
    pub version: i64,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NewProgram {
    pub code: String,
    pub name: String,
    /// `points`, `buy_x_get_y`, `discount`, `gift_card` or `ewallet`.
    pub kind: String,
    #[serde(default)]
    pub points_per_kurus: Option<Decimal>,
    #[serde(default)]
    pub percent: Option<Decimal>,
    #[serde(default)]
    pub buy_qty: Option<i64>,
    #[serde(default)]
    pub get_qty: Option<i64>,
    #[serde(default)]
    pub product: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ProgramChange {
    pub id: String,
    pub version: i64,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub active: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize, SurrealValue)]
#[serde(rename_all = "camelCase")]
pub struct Rule {
    pub id: String,
    pub program: String,
    pub program_name: String,
    pub name: String,
    pub kind: String,
    /// The minimum spend before this rule applies, in whole minor units.
    pub min_spend_kurus: i64,
    pub points: i64,
    pub percent: Option<Decimal>,
    pub active: bool,
    pub version: i64,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NewRule {
    pub program: String,
    pub name: String,
    /// `earn`, `redeem` or `min_spend`.
    pub kind: String,
    #[serde(default, deserialize_with = "xlarge_platform::wire::optional_whole")]
    pub min_spend_kurus: Option<i64>,
    #[serde(default)]
    pub points: Option<i64>,
    #[serde(default)]
    pub percent: Option<Decimal>,
}

#[derive(Debug, Clone, Serialize, Deserialize, SurrealValue)]
#[serde(rename_all = "camelCase")]
pub struct Reward {
    pub id: String,
    pub program: String,
    pub program_name: String,
    pub name: String,
    pub kind: String,
    pub points_cost: i64,
    pub percent: Option<Decimal>,
    /// A gift's amount, in whole minor units. None for a discount or a free item.
    pub amount_kurus: Option<i64>,
    pub product: Option<String>,
    pub active: bool,
    pub version: i64,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NewReward {
    pub program: String,
    pub name: String,
    /// `discount`, `free_item` or `gift`.
    pub kind: String,
    pub points_cost: i64,
    #[serde(default)]
    pub percent: Option<Decimal>,
    #[serde(default, deserialize_with = "xlarge_platform::wire::optional_whole")]
    pub amount_kurus: Option<i64>,
    #[serde(default)]
    pub product: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, SurrealValue)]
#[serde(rename_all = "camelCase")]
pub struct Card {
    pub id: String,
    pub company: String,
    pub code: String,
    pub program: String,
    pub program_name: String,
    pub partner: Option<String>,
    pub partner_name: Option<String>,
    pub kind: String,
    pub active: bool,
    pub points: i64,
    /// The balance of a gift card or an e-wallet, in whole minor units.
    pub balance_kurus: i64,
    pub version: i64,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NewCard {
    pub code: String,
    pub program: String,
    #[serde(default)]
    pub partner: Option<String>,
    /// The program's kind: `points`, `gift_card` or `ewallet`. Absent means
    /// that kind. A different kind is refused.
    #[serde(default)]
    pub kind: Option<String>,
    #[serde(default)]
    pub points: Option<i64>,
    #[serde(default, deserialize_with = "xlarge_platform::wire::optional_whole")]
    pub balance_kurus: Option<i64>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct TopUp {
    pub id: String,
    pub version: i64,
    /// Whole minor currency units added to a gift card or an e-wallet.
    #[serde(deserialize_with = "xlarge_platform::wire::whole")]
    pub amount_kurus: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, SurrealValue)]
#[serde(rename_all = "camelCase")]
pub struct Code {
    pub id: String,
    pub company: String,
    pub code: String,
    pub program: String,
    pub program_name: String,
    pub partner: Option<String>,
    pub partner_name: Option<String>,
    pub percent: Option<Decimal>,
    pub single_use: bool,
    pub used_on: Option<chrono::DateTime<chrono::Utc>>,
    pub active: bool,
    pub version: i64,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NewCode {
    pub code: String,
    pub program: String,
    #[serde(default)]
    pub partner: Option<String>,
    #[serde(default)]
    pub percent: Option<Decimal>,
    #[serde(default = "once")]
    pub single_use: bool,
}

fn once() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize, SurrealValue)]
#[serde(rename_all = "camelCase")]
pub struct HistoryRow {
    pub id: String,
    pub program: String,
    pub program_name: String,
    pub card: Option<String>,
    pub card_code: Option<String>,
    pub code: Option<String>,
    pub code_text: Option<String>,
    pub kind: String,
    pub points: i64,
    pub amount_kurus: i64,
    pub document_kind: Option<String>,
    pub document: Option<String>,
    pub at: chrono::DateTime<chrono::Utc>,
    pub by: Option<String>,
}

/// One code presented on one document.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Apply {
    pub code: String,
    /// `quote`, `order` or `sale`.
    pub document_kind: String,
    pub document: String,
    /// A part of a gift card's or an e-wallet's balance; all of it when absent.
    #[serde(default, deserialize_with = "xlarge_platform::wire::optional_whole")]
    pub amount_kurus: Option<i64>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Applied {
    pub code: String,
    pub document_kind: String,
    pub document: String,
    /// What the document came to before and after, in the workspace's currency.
    pub gross_before: Decimal,
    pub gross_after: Decimal,
    /// The part taken off, whole minor currency units.
    pub amount_kurus: i64,
    pub points_used: i64,
    pub balance_kurus: i64,
}

/// Points earned on a document by a card.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Earn {
    pub card: String,
    /// `quote`, `order` or `sale`.
    pub document_kind: String,
    pub document: String,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Filter {
    #[serde(default)]
    pub program: Option<String>,
    #[serde(default)]
    pub card: Option<String>,
    #[serde(default)]
    pub code: Option<String>,
    /// A screen read about a card sends its id here (contract rule 10).
    #[serde(default)]
    pub id: Option<String>,
    #[serde(default)]
    pub include_inactive: bool,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CardFilter {
    #[serde(default)]
    pub program: Option<String>,
    #[serde(default)]
    pub partner: Option<String>,
    #[serde(default)]
    pub include_inactive: bool,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CodeFilter {
    #[serde(default)]
    pub program: Option<String>,
    #[serde(default)]
    pub include_inactive: bool,
    #[serde(default)]
    pub include_used: bool,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ByCode {
    pub code: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ById {
    pub id: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RedeemReward {
    #[serde(alias = "id")]
    pub card: String,
    pub reward: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RewardTaken {
    pub reward: String,
    pub card: String,
    pub points: i64,
    pub kind: String,
    pub percent: Option<Decimal>,
    pub amount_kurus: Option<i64>,
    pub product: Option<String>,
}
