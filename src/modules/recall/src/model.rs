//! A recall, as it is kept and as it crosses the wire (spec 108).

use serde::{Deserialize, Serialize};
use surrealdb::types::SurrealValue;

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ById {
    pub id: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Filter {
    #[serde(default)]
    pub cursor: Option<String>,
    #[serde(default)]
    pub limit: Option<i64>,
    #[serde(default)]
    pub query: Option<String>,
}

/// Opening a recall of a stock lot. `kind` is `lot` or `standard`; empty is a lot.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Opening {
    pub lot: String,
    #[serde(default)]
    pub kind: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, SurrealValue)]
#[serde(rename_all = "camelCase")]
pub struct RecallRow {
    pub id: String,
    pub code: String,
    pub source: String,
    pub source_code: String,
    pub source_kind: String,
    pub state: String,
}

/// One frozen result or certificate.
#[derive(Debug, Clone, Serialize, Deserialize, SurrealValue)]
#[serde(rename_all = "camelCase")]
pub struct Finding {
    pub id: String,
    pub kind: String,
    pub subject: String,
    pub sample_code: Option<String>,
    pub method_code: Option<String>,
    pub parameter: Option<String>,
    pub value_text: Option<String>,
    pub result_state: Option<String>,
    pub used_on: Option<String>,
    pub number: Option<String>,
    pub revision: Option<i64>,
    pub lot_code: Option<String>,
    pub day: Option<String>,
}

/// One customer of this recall, and whether they have been told.
#[derive(Debug, Clone, Serialize, Deserialize, SurrealValue)]
#[serde(rename_all = "camelCase")]
pub struct Notice {
    pub id: String,
    pub partner: String,
    pub partner_name: String,
    pub address: Option<String>,
    pub queued: bool,
    pub mail: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Recall {
    #[serde(flatten)]
    pub row: RecallRow,
    pub findings: Vec<Finding>,
    pub notices: Vec<Notice>,
}

/// Asking for one lot's pack. The pages are made later, by the job.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Asking {
    pub lot: String,
}

/// One traceability pack. The link and the files are empty until it is made,
/// and cleared when it expires.
#[derive(Debug, Clone, Serialize, Deserialize, SurrealValue)]
#[serde(rename_all = "camelCase")]
pub struct PackRow {
    pub id: String,
    pub code: String,
    pub lot: String,
    pub lot_code: String,
    pub state: String,
    #[serde(default)]
    pub pdf: Option<String>,
    #[serde(default)]
    pub archive: Option<String>,
    #[serde(default)]
    pub token: Option<String>,
    #[serde(default)]
    pub until: Option<chrono::DateTime<chrono::Utc>>,
    pub asked_by: String,
}
