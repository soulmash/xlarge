//! The helpdesk as it crosses the wire (spec 121).

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use surrealdb::types::SurrealValue;

#[derive(Debug, Clone, Serialize, Deserialize, SurrealValue)]
#[serde(rename_all = "camelCase")]
pub struct TicketRow {
    pub id: String,
    pub company: String,
    pub code: String,
    pub partner: String,
    pub partner_name: String,
    pub title: String,
    pub priority: String,
    pub due_on: String,
    pub assignee: Option<String>,
    pub assignee_email: Option<String>,
    pub state: String,
    pub settled_on: Option<String>,
    pub articles: Vec<String>,
    pub from_portal: bool,
    /// Opened from a letter whose sender the receiving server did not prove
    /// (SPF, DKIM and DMARC not all passing): it may not be this partner's.
    pub sender_unproved: bool,
    pub created_at: DateTime<Utc>,
    pub version: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, SurrealValue)]
#[serde(rename_all = "camelCase")]
pub struct Message {
    pub id: String,
    pub body: String,
    pub internal: bool,
    pub from_portal: bool,
    /// Who wrote it: a person of the workspace by their address, or none for
    /// the customer.
    pub author: Option<String>,
    pub files: Vec<String>,
    pub created_at: DateTime<Utc>,
}

/// A ticket as its screen shows it: its row, the thread, its articles and
/// what may be done now.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Ticket {
    #[serde(flatten)]
    pub row: TicketRow,
    /// Not `rows`: an answer with rows is read as a list.
    #[serde(rename = "items")]
    pub messages: Vec<Message>,
    pub linked: Vec<ArticleRef>,
    /// Past its due day and not settled.
    pub late: bool,
    pub settled: bool,
    pub may_reopen: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, SurrealValue)]
#[serde(rename_all = "camelCase")]
pub struct ArticleRef {
    pub id: String,
    pub title: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NewTicket {
    pub partner: String,
    pub title: String,
    #[serde(default)]
    pub priority: Option<String>,
    /// The first message, where there is one.
    #[serde(default)]
    pub body: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct At {
    pub id: String,
    pub version: i64,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Moving {
    pub id: String,
    pub version: i64,
    pub to: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Assigning {
    pub id: String,
    pub version: i64,
    /// The person, by their account's id; none to take it off them.
    #[serde(default)]
    pub assignee: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Replying {
    pub id: String,
    pub body: String,
    #[serde(default)]
    pub internal: bool,
    #[serde(default)]
    pub file: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Linking {
    pub id: String,
    pub version: i64,
    pub article: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ById {
    pub id: String,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TicketFilter {
    #[serde(default)]
    pub state: Option<String>,
    #[serde(default)]
    pub query: Option<String>,
    #[serde(default)]
    pub cursor: Option<String>,
    #[serde(default)]
    pub limit: Option<i64>,
}

/// What a customer opens in the portal: a subject and what they write.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PortalOpening {
    pub title: String,
    pub body: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PortalWriting {
    pub id: String,
    pub body: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, SurrealValue)]
#[serde(rename_all = "camelCase")]
pub struct Article {
    pub id: String,
    pub company: String,
    pub title: String,
    pub category: Option<String>,
    pub tags: Vec<String>,
    pub body: String,
    pub published_title: Option<String>,
    pub published_body: Option<String>,
    pub revision: i64,
    pub published_on: Option<String>,
    pub archived: bool,
    pub version: i64,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ArticleWriting {
    /// The article; none for a new one.
    #[serde(default)]
    pub id: Option<String>,
    #[serde(default)]
    pub version: Option<i64>,
    /// Needed for a new article; a field not sent keeps what it was.
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub category: Option<String>,
    /// Comma-separated.
    #[serde(default)]
    pub tags: Option<String>,
    #[serde(default)]
    pub body: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ArticleFilter {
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
    pub hours_low: i64,
    pub hours_normal: i64,
    pub hours_high: i64,
    pub hours_urgent: i64,
    pub reopen_days: i64,
    pub portal_articles: bool,
    pub version: i64,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            hours_low: 120,
            hours_normal: 48,
            hours_high: 24,
            hours_urgent: 4,
            reopen_days: 14,
            portal_articles: false,
            version: 0,
        }
    }
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SettingsChange {
    #[serde(default)]
    pub id: Option<String>,
    #[serde(default)]
    pub version: i64,
    #[serde(default, deserialize_with = "xlarge_platform::wire::optional_whole")]
    pub reopen_days: Option<i64>,
    #[serde(default)]
    pub portal_articles: Option<bool>,
    /// Hours to answer, by priority. Absent leaves the stored number.
    #[serde(default, deserialize_with = "xlarge_platform::wire::optional_whole")]
    pub hours_low: Option<i64>,
    #[serde(default, deserialize_with = "xlarge_platform::wire::optional_whole")]
    pub hours_normal: Option<i64>,
    #[serde(default, deserialize_with = "xlarge_platform::wire::optional_whole")]
    pub hours_high: Option<i64>,
    #[serde(default, deserialize_with = "xlarge_platform::wire::optional_whole")]
    pub hours_urgent: Option<i64>,
}

/// A person who may be given a ticket.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Pickable {
    pub id: String,
    pub email: String,
    pub name: String,
}
