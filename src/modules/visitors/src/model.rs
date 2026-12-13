//! Visits as they cross the wire (spec 127).

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use surrealdb::types::SurrealValue;

#[derive(Debug, Clone, Serialize, Deserialize, SurrealValue)]
#[serde(rename_all = "camelCase")]
pub struct VisitRow {
    pub id: String,
    pub name: String,
    pub company: Option<String>,
    pub purpose: Option<String>,
    pub host: Option<String>,
    pub host_email: Option<String>,
    pub note: Option<String>,
    pub expected_on: String,
    pub state: String,
    pub in_at: Option<DateTime<Utc>>,
    pub out_at: Option<DateTime<Utc>>,
    pub erased: bool,
    pub version: i64,
}

/// A visit with what may be done with it now, for the screen.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Visit {
    #[serde(flatten)]
    pub row: VisitRow,
    pub expected: bool,
    pub inside: bool,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NewVisit {
    pub name: String,
    #[serde(default)]
    pub company: Option<String>,
    #[serde(default)]
    pub purpose: Option<String>,
    /// Whom they visit, by e-mail.
    #[serde(default)]
    pub host: Option<String>,
    #[serde(default)]
    pub note: Option<String>,
    /// The day expected; today unless given.
    #[serde(default)]
    pub expected_on: Option<String>,
}

/// A visit's name, company, purpose, host or note at the version read; never
/// its state (922).
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct VisitChange {
    pub id: String,
    pub version: i64,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default, deserialize_with = "xlarge_platform::wire::mentioned")]
    pub company: Option<Option<String>>,
    #[serde(default, deserialize_with = "xlarge_platform::wire::mentioned")]
    pub purpose: Option<Option<String>>,
    #[serde(default, deserialize_with = "xlarge_platform::wire::mentioned")]
    pub host: Option<Option<String>>,
    #[serde(default, deserialize_with = "xlarge_platform::wire::mentioned")]
    pub note: Option<Option<String>>,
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
    /// `today` (the default), `inside`, `expected`, `all`.
    #[serde(default)]
    pub show: Option<String>,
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
    pub keep_days: i64,
    pub version: i64,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SettingsChange {
    #[serde(default)]
    pub id: Option<String>,
    #[serde(default)]
    pub version: i64,
    #[serde(deserialize_with = "xlarge_platform::wire::whole")]
    pub keep_days: i64,
}

/// Somebody a visitor may visit.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Pickable {
    pub email: String,
    pub name: String,
}
