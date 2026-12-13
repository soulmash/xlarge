//! Emergency plans, drills, contacts and the crisis centre as they cross the
//! wire (spec 126).

use serde::{Deserialize, Serialize};
use surrealdb::types::SurrealValue;

#[derive(Debug, Clone, Serialize, Deserialize, SurrealValue)]
#[serde(rename_all = "camelCase")]
pub struct PlanRow {
    pub id: String,
    pub hazard: String,
    pub title: String,
    pub steps: Option<String>,
    pub assembly_point: Option<String>,
    pub leader: Option<String>,
    pub leader_email: Option<String>,
    pub interval_months: i64,
    pub due_on: String,
    /// Its last drill's day, read from its drills.
    pub last_drill_on: Option<String>,
    pub written_on: String,
    pub active: bool,
    pub created_by: String,
    pub version: i64,
}

/// A plan with where it stands today: `overdue`, `due` (within 30 days) or
/// `ok`, read.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlanLine {
    #[serde(flatten)]
    pub row: PlanRow,
    pub standing: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, SurrealValue)]
#[serde(rename_all = "camelCase")]
pub struct Drill {
    pub id: String,
    pub held_on: String,
    pub participants: i64,
    pub learnt: Option<String>,
    pub written_by: Option<String>,
}

/// One plan open: its drills, newest first, and its contacts.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Plan {
    #[serde(flatten)]
    pub line: PlanLine,
    #[serde(rename = "items")]
    pub drills: Vec<Drill>,
    /// Set when older drills remain after this page of the latest 200.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub drills_cursor: Option<String>,
    pub contacts: Vec<Contact>,
}

#[derive(Debug, Clone, Serialize, Deserialize, SurrealValue)]
#[serde(rename_all = "camelCase")]
pub struct Contact {
    pub id: String,
    pub kind: String,
    pub name: String,
    pub phone: String,
    pub note: Option<String>,
    pub plan: Option<String>,
    pub plan_title: Option<String>,
    pub archived: bool,
    pub version: i64,
    /// Kind, then name: where a page stopped. Not sent.
    #[serde(default, skip_serializing)]
    pub list_key: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NewPlan {
    pub hazard: String,
    pub title: String,
    #[serde(default)]
    pub steps: Option<String>,
    #[serde(default)]
    pub assembly_point: Option<String>,
    /// Who leads it, by e-mail.
    #[serde(default)]
    pub leader: Option<String>,
    #[serde(default, deserialize_with = "xlarge_platform::wire::optional_whole")]
    pub interval_months: Option<i64>,
}

/// A plan's words, who leads it, its interval, or it put away, at the
/// version read; never who wrote it (918).
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PlanChange {
    pub id: String,
    pub version: i64,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default, deserialize_with = "xlarge_platform::wire::mentioned")]
    pub steps: Option<Option<String>>,
    #[serde(default, deserialize_with = "xlarge_platform::wire::mentioned")]
    pub assembly_point: Option<Option<String>>,
    #[serde(default, deserialize_with = "xlarge_platform::wire::mentioned")]
    pub leader: Option<Option<String>>,
    #[serde(default, deserialize_with = "xlarge_platform::wire::optional_whole")]
    pub interval_months: Option<i64>,
    #[serde(default)]
    pub active: Option<bool>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NewDrill {
    /// The plan, as its screen sends it.
    pub id: String,
    pub held_on: String,
    #[serde(default, deserialize_with = "xlarge_platform::wire::optional_whole")]
    pub participants: Option<i64>,
    #[serde(default)]
    pub learnt: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NewContact {
    pub kind: String,
    pub name: String,
    pub phone: String,
    #[serde(default)]
    pub note: Option<String>,
    /// The plan it belongs to, where it is one plan's.
    #[serde(default)]
    pub plan: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ContactChange {
    pub id: String,
    pub version: i64,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub phone: Option<String>,
    #[serde(default, deserialize_with = "xlarge_platform::wire::mentioned")]
    pub note: Option<Option<String>>,
    #[serde(default)]
    pub archived: Option<bool>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ById {
    pub id: String,
    /// The drills page, when the previous read said older drills remain.
    #[serde(default)]
    pub cursor: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlanFilter {
    /// `active` (the default), `overdue` or `all`.
    #[serde(default)]
    pub standing: Option<String>,
    #[serde(default)]
    pub query: Option<String>,
    #[serde(default)]
    pub cursor: Option<String>,
    #[serde(default)]
    pub limit: Option<i64>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ContactFilter {
    #[serde(default)]
    pub kind: Option<String>,
    #[serde(default)]
    pub query: Option<String>,
    #[serde(default)]
    pub cursor: Option<String>,
    #[serde(default)]
    pub limit: Option<i64>,
}

/// One figure of the crisis centre: what it counts, how many, the screen it
/// opens, its colour by the owner's thresholds, and whether it could be read.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Figure {
    pub id: String,
    pub label: String,
    pub count: Option<i64>,
    pub amber: i64,
    pub red: i64,
    /// `red`, `amber`, `clear`, or `failed` when its module did not answer.
    pub tone: String,
    pub screen: Option<String>,
}

/// The crisis centre: every figure, and how many are red and amber.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Board {
    pub id: String,
    #[serde(rename = "items")]
    pub figures: Vec<Figure>,
    pub reds: usize,
    pub ambers: usize,
    pub failed: usize,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Thresholds {
    /// The board's own id, as its screen's forms send it; the board is one.
    #[serde(default)]
    pub id: Option<String>,
    /// The figure, by its id.
    pub figure: String,
    #[serde(deserialize_with = "xlarge_platform::wire::whole")]
    pub amber: i64,
    #[serde(deserialize_with = "xlarge_platform::wire::whole")]
    pub red: i64,
}

/// Somebody who may lead a plan.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Pickable {
    pub email: String,
    pub name: String,
}
