//! Announcements as they cross the wire (spec 128).

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use surrealdb::types::SurrealValue;

#[derive(Debug, Clone, Serialize, Deserialize, SurrealValue)]
#[serde(rename_all = "camelCase")]
pub struct AnnouncementRow {
    pub id: String,
    pub title: String,
    pub body: String,
    pub audience: String,
    pub target: Option<String>,
    pub from_on: String,
    pub until_on: Option<String>,
    pub pinned: bool,
    pub withdrawn_on: Option<String>,
    pub written_by: String,
    pub writer_email: Option<String>,
    pub created_at: DateTime<Utc>,
    pub version: i64,
}

/// An announcement as one person sees it: whether they have read it, and
/// what may be done with it now.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Announcement {
    #[serde(flatten)]
    pub row: AnnouncementRow,
    /// The department's or the team's name, where it is for one.
    pub for_whom: Option<String>,
    pub read: bool,
    /// `coming`, `running`, `ended` or `withdrawn`, read.
    pub standing: String,
    /// The writer's or a manager's, and still to begin: it may be changed.
    pub may_change: bool,
    pub may_withdraw: bool,
    pub mine: bool,
}

/// Who of an announcement's audience has read it, and who has not.
#[derive(Debug, Clone, Serialize, Deserialize, SurrealValue)]
#[serde(rename_all = "camelCase")]
pub struct Reader {
    pub person: String,
    pub email: Option<String>,
    pub name: Option<String>,
    pub read_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Receipts {
    pub id: String,
    pub audience_count: usize,
    pub read_count: usize,
    #[serde(rename = "items")]
    pub readers: Vec<Reader>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NewAnnouncement {
    pub title: String,
    pub body: String,
    /// `all` (the default), `department` or `team`.
    #[serde(default)]
    pub audience: Option<String>,
    #[serde(default)]
    pub department: Option<String>,
    #[serde(default)]
    pub team: Option<String>,
    /// Today unless given.
    #[serde(default)]
    pub from_on: Option<String>,
    #[serde(default)]
    pub until_on: Option<String>,
    #[serde(default)]
    pub pinned: Option<bool>,
}

/// An announcement's words or days before its first day, at the version
/// read; who wrote it never changes (923).
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Change {
    pub id: String,
    pub version: i64,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub body: Option<String>,
    #[serde(default)]
    pub from_on: Option<String>,
    #[serde(default, deserialize_with = "xlarge_platform::wire::mentioned")]
    pub until_on: Option<Option<String>>,
    #[serde(default)]
    pub pinned: Option<bool>,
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

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Filter {
    /// `running` (the default), `coming`, `ended`, `mine` (written by me) or
    /// `all`.
    #[serde(default)]
    pub show: Option<String>,
    #[serde(default)]
    pub query: Option<String>,
    /// Where the page before stopped, as the answer said.
    #[serde(default)]
    pub cursor: Option<String>,
    #[serde(default)]
    pub limit: Option<i64>,
}
