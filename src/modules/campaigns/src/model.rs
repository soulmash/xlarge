//! Campaigns as they cross the wire (spec 123).

use chrono::{DateTime, Utc};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use surrealdb::types::SurrealValue;

#[derive(Debug, Clone, Serialize, Deserialize, SurrealValue)]
#[serde(rename_all = "camelCase")]
pub struct CampaignRow {
    pub id: String,
    pub company: String,
    pub title: String,
    pub subject: String,
    pub body: String,
    pub state: String,
    pub send_at: Option<DateTime<Utc>>,
    pub cost: Decimal,
    pub created_at: DateTime<Utc>,
    pub version: i64,
    pub readers: String,
    pub purpose: Option<String>,
    pub retention_until: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Serialize, Deserialize, SurrealValue)]
#[serde(rename_all = "camelCase")]
pub struct Recipient {
    /// None once its person was erased.
    pub address: Option<String>,
    pub name: Option<String>,
    pub state: String,
    pub reason: Option<String>,
}

/// A campaign as its screen shows it: its row, its recipients by where they
/// stand, and what it brought back.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Campaign {
    #[serde(flatten)]
    pub row: CampaignRow,
    /// Not `rows`: an answer with rows is read as a list.
    #[serde(rename = "items")]
    pub recipients: Vec<Recipient>,
    pub waiting: usize,
    pub queued: usize,
    pub skipped: usize,
    /// Per-mailing statistics (gap B43): how many of its recipients opened it,
    /// clicked a link, or bounced, and the two shares out of those queued.
    pub opened: usize,
    pub clicked: usize,
    pub bounced: usize,
    pub hard_bounced: usize,
    pub soft_bounced: usize,
    pub open_rate: Option<Decimal>,
    pub click_rate: Option<Decimal>,
    /// What the leads and sales orders naming it are worth.
    pub value: Decimal,
    pub brought: usize,
    /// (value − cost) ÷ cost, as a share; none while it cost nothing.
    pub roi: Option<Decimal>,
    pub draft: bool,
    pub scheduled: bool,
    /// Whether the owner has turned sending on, and the other way round for
    /// the screen to say so.
    pub sending_on: bool,
    pub sending_off: bool,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NewCampaign {
    pub title: String,
    pub subject: String,
    pub body: String,
    #[serde(default)]
    pub cost: Option<Decimal>,
    pub purpose: String,
    pub retention_until: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Change {
    pub id: String,
    pub version: i64,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub subject: Option<String>,
    #[serde(default)]
    pub body: Option<String>,
    #[serde(default)]
    pub cost: Option<Decimal>,
}

/// Recipients added to a draft: the partners of a kind and a city that have
/// an address, and addresses typed one a line.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Adding {
    pub id: String,
    #[serde(default)]
    pub kind: Option<String>,
    #[serde(default)]
    pub city: Option<String>,
    #[serde(default)]
    pub addresses: Option<String>,
    /// A mailing list or a saved segment to take the recipients from; only
    /// the addresses whose consent stands are added.
    #[serde(default)]
    pub list: Option<String>,
    #[serde(default)]
    pub segment: Option<String>,
}

/// One mailing list as the screen reads it.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MailingList {
    pub id: String,
    pub company: String,
    pub name: String,
    pub description: Option<String>,
    pub archived: bool,
    pub version: i64,
    /// How many addresses it holds. Not a stored number.
    pub members: i64,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NewList {
    pub name: String,
    #[serde(default)]
    pub description: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ListChange {
    pub id: String,
    pub version: i64,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub description: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ListAdding {
    pub list: String,
    #[serde(default)]
    pub kind: Option<String>,
    #[serde(default)]
    pub city: Option<String>,
    #[serde(default)]
    pub addresses: Option<String>,
}

/// A saved filter over contacts who agreed.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Segment {
    pub id: String,
    pub company: String,
    pub name: String,
    pub list: Option<String>,
    pub kind: Option<String>,
    pub city: Option<String>,
    pub query: Option<String>,
    pub archived: bool,
    pub version: i64,
    pub members: i64,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NewSegment {
    pub name: String,
    #[serde(default)]
    pub list: Option<String>,
    #[serde(default)]
    pub kind: Option<String>,
    #[serde(default)]
    pub city: Option<String>,
    #[serde(default)]
    pub query: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SegmentChange {
    pub id: String,
    pub version: i64,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub list: Option<String>,
    #[serde(default)]
    pub kind: Option<String>,
    #[serde(default)]
    pub city: Option<String>,
    #[serde(default)]
    pub query: Option<String>,
}

/// A bounce the mail server reported: a hard one marks the address, a soft
/// one is counted.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Bounce {
    pub address: String,
    pub hard: bool,
    #[serde(default)]
    pub why: Option<String>,
    /// The campaign it came from, when the mail server named it.
    #[serde(default)]
    pub id: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Scheduling {
    pub id: String,
    pub version: i64,
    /// When it goes, the workspace's local time `2026-10-20T09:00`.
    pub send_at: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct At {
    pub id: String,
    pub version: i64,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ById {
    pub id: String,
}

/// Two subjects for one campaign. Subject A is the campaign's own subject.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct TrialStart {
    pub id: String,
    pub subject_b: String,
    pub sample: i64,
    pub wait_hours: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, SurrealValue)]
#[serde(rename_all = "camelCase")]
pub struct Consent {
    #[serde(skip_serializing)]
    pub id: String,
    #[serde(skip_serializing)]
    pub company: String,
    /// None once its person was erased.
    pub address: Option<String>,
    #[serde(skip_serializing)]
    pub partner: Option<String>,
    pub given_on: String,
    pub how: String,
    pub withdrawn_on: Option<String>,
    #[serde(skip_serializing)]
    pub version: i64,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Consenting {
    pub address: String,
    #[serde(default)]
    pub partner: Option<String>,
    pub given_on: String,
    pub how: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Withdrawing {
    pub address: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Attributing {
    /// The campaign: the screen's own record, as its forms send it.
    #[serde(alias = "campaign")]
    pub id: String,
    /// `lead` or `order`.
    pub kind: String,
    pub r#ref: String,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Filter {
    #[serde(default)]
    pub state: Option<String>,
    #[serde(default)]
    pub query: Option<String>,
    #[serde(default)]
    pub cursor: Option<String>,
    #[serde(default)]
    pub limit: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, SurrealValue)]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    pub sending_on: bool,
    pub version: i64,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SettingsChange {
    #[serde(default)]
    pub id: Option<String>,
    #[serde(default)]
    pub version: i64,
    pub sending_on: bool,
}

/// What one pass of the sending did.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Sent {
    pub started: usize,
    pub queued: usize,
    pub skipped: usize,
    pub finished: usize,
}
