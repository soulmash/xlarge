//! Weighing tickets as they cross the wire (spec 127).

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use surrealdb::types::SurrealValue;

#[derive(Debug, Clone, Serialize, Deserialize, SurrealValue)]
#[serde(rename_all = "camelCase")]
pub struct TicketRow {
    pub id: String,
    pub company: String,
    pub code: String,
    pub plate: String,
    pub partner: Option<String>,
    /// The partner's name on the day the ticket was written.
    pub partner_name: Option<String>,
    pub product: Option<String>,
    /// The product's name on the day the ticket was written.
    pub product_name: Option<String>,
    pub direction: String,
    pub unit: String,
    #[serde(skip_serializing)]
    pub first_g: i64,
    #[serde(skip_serializing)]
    pub second_g: Option<i64>,
    pub note: Option<String>,
    pub deleted_at: Option<DateTime<Utc>>,
    pub reason: Option<String>,
    pub created_at: DateTime<Utc>,
    pub version: i64,
}

/// A ticket with its net read, |first − second|. The partner and product
/// names are on the row: they were copied when the ticket was written.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Ticket {
    #[serde(flatten)]
    pub row: TicketRow,
    pub first: i64,
    pub second: Option<i64>,
    pub net: Option<i64>,
    /// For the screen: whether the second weight is still to come, and
    /// whether it is still a ticket.
    pub awaiting_second: bool,
    pub live: bool,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NewTicket {
    pub plate: String,
    #[serde(default)]
    pub partner: Option<String>,
    #[serde(default)]
    pub product: Option<String>,
    /// `in` unless said (1047).
    #[serde(default)]
    pub direction: Option<String>,
    #[serde(default)]
    pub unit: Option<String>,
    #[serde(alias = "firstKg", deserialize_with = "xlarge_platform::wire::whole")]
    pub first: i64,
    #[serde(
        default,
        alias = "secondKg",
        deserialize_with = "xlarge_platform::wire::optional_whole"
    )]
    pub second: Option<i64>,
    #[serde(default)]
    pub note: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Second {
    pub id: String,
    pub version: i64,
    #[serde(alias = "secondKg", deserialize_with = "xlarge_platform::wire::whole")]
    pub second: i64,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Deleting {
    pub id: String,
    pub reason: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ById {
    pub id: String,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Filter {
    /// `in`, `out` or `all` (the default).
    #[serde(default)]
    pub direction: Option<String>,
    /// The deleted ones too.
    #[serde(default)]
    pub deleted: Option<bool>,
    #[serde(default)]
    pub query: Option<String>,
    #[serde(default)]
    pub cursor: Option<String>,
    #[serde(default)]
    pub limit: Option<i64>,
}
