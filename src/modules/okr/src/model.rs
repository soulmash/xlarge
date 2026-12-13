//! Objectives and key results as they cross the wire (spec 124).

use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use surrealdb::types::SurrealValue;

#[derive(Debug, Clone, Serialize, Deserialize, SurrealValue)]
#[serde(rename_all = "camelCase")]
pub struct ObjectiveRow {
    pub id: String,
    pub title: String,
    pub description: Option<String>,
    pub period: String,
    pub owner: Option<String>,
    pub state: String,
    /// Counted from its key results each time (1067).
    pub key_results: i64,
    pub version: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, SurrealValue)]
#[serde(rename_all = "camelCase")]
pub struct KeyResultRow {
    pub id: String,
    pub objective: String,
    pub objective_title: Option<String>,
    pub title: String,
    pub unit: Option<String>,
    pub start: Decimal,
    pub target: Decimal,
    pub current: Decimal,
    pub current_on: Option<String>,
    pub version: i64,
}

/// A key result with how far it has come, read (1068): (current − start) ÷
/// (target − start), between 0 and 1, exact; and the same as a percentage
/// to one place for the screen.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct KeyResult {
    #[serde(flatten)]
    pub row: KeyResultRow,
    pub progress: Decimal,
    pub percent: Decimal,
}

/// An objective with its owner's name, its key results and its progress,
/// their mean; none while it has no key result.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Objective {
    #[serde(flatten)]
    pub row: ObjectiveRow,
    pub owner_name: Option<String>,
    pub progress: Option<Decimal>,
    pub percent: Option<Decimal>,
    /// Not `rows`: an answer with rows is read as a list.
    #[serde(rename = "items")]
    pub results: Vec<KeyResult>,
    /// For the screen: what may be done with it now.
    pub active: bool,
    pub achieved: bool,
}

/// An objective as its list shows it.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ObjectiveLine {
    #[serde(flatten)]
    pub row: ObjectiveRow,
    pub owner_name: Option<String>,
    pub percent: Option<Decimal>,
}

/// A value written, with its day and who wrote it.
#[derive(Debug, Clone, Serialize, Deserialize, SurrealValue)]
#[serde(rename_all = "camelCase")]
pub struct Value {
    pub id: String,
    pub value: Decimal,
    pub measured_on: String,
    /// Who wrote it, by e-mail.
    pub written_by: Option<String>,
}

/// One key result open, with its history, newest first.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct KeyResultOpen {
    #[serde(flatten)]
    pub result: KeyResult,
    #[serde(rename = "items")]
    pub values: Vec<Value>,
    /// True when more values were written than this history read.
    pub more: bool,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NewObjective {
    pub title: String,
    pub period: String,
    #[serde(default)]
    pub owner: Option<String>,
    #[serde(default)]
    pub description: Option<String>,
    /// Asked for and never taken: a new objective is active (1119).
    #[serde(default)]
    pub state: Option<String>,
}

/// An objective's words, period or owner at the version read; never its
/// state (1078).
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ObjectiveChange {
    pub id: String,
    pub version: i64,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default, deserialize_with = "xlarge_platform::wire::mentioned")]
    pub description: Option<Option<String>>,
    #[serde(default)]
    pub period: Option<String>,
    #[serde(default, deserialize_with = "xlarge_platform::wire::mentioned")]
    pub owner: Option<Option<String>>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Moving {
    pub id: String,
    pub version: i64,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NewKeyResult {
    /// The objective, as its screen sends it.
    pub id: String,
    pub title: String,
    #[serde(default)]
    pub unit: Option<String>,
    #[serde(default)]
    pub start: Option<Decimal>,
    pub target: Decimal,
    /// The value now; the start unless given.
    #[serde(default)]
    pub current: Option<Decimal>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Recording {
    /// The key result.
    pub id: String,
    pub version: i64,
    pub value: Decimal,
    /// The day it was measured; today unless given.
    #[serde(default)]
    pub on: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ById {
    pub id: String,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ObjectiveFilter {
    #[serde(default)]
    pub state: Option<String>,
    #[serde(default)]
    pub period: Option<String>,
    #[serde(default)]
    pub query: Option<String>,
    #[serde(default)]
    pub cursor: Option<String>,
    #[serde(default)]
    pub limit: Option<i64>,
}
