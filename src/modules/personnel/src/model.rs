//! The personnel card as it crosses the wire (spec 118).

use serde::{Deserialize, Serialize};
use surrealdb::types::SurrealValue;

/// One school a person went to.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, SurrealValue)]
#[serde(rename_all = "camelCase")]
pub struct School {
    pub school: String,
    pub field: Option<String>,
    pub year: Option<i64>,
}

/// A card's row as it is kept.
#[derive(Debug, Clone, Serialize, Deserialize, SurrealValue)]
pub struct Row {
    pub id: String,
    pub work_email: Option<String>,
    pub birth_day: Option<String>,
    pub emergency_name: Option<String>,
    pub emergency_relation: Option<String>,
    pub emergency_phone: Option<String>,
    pub notes: Option<String>,
    pub photo: Option<String>,
    pub version: i64,
}

/// What a staff card's screen is shown of it: everything to the person
/// themself and to `personnel.admin`, nothing to anybody else (`shown`).
#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Extended {
    /// The staff card, by its id.
    pub id: String,
    pub shown: bool,
    /// One's own card asked for by an account with no staff card.
    pub no_card: bool,
    /// The card has left: no emergency contact is kept or written.
    pub left: bool,
    pub work_email: Option<String>,
    /// Read here by the person themself and `personnel.admin` alone; the
    /// directory's readers see the day and month of a coming birthday, never
    /// the year.
    pub birth_day: Option<String>,
    pub emergency_name: Option<String>,
    pub emergency_relation: Option<String>,
    pub emergency_phone: Option<String>,
    /// Read and written by `personnel.admin` alone.
    pub notes: Option<String>,
    pub admin: bool,
    /// The photo's attachment, by its id.
    pub photo: Option<String>,
    pub has_photo: bool,
    /// Not `rows`: an answer with rows is read as a list.
    #[serde(rename = "items")]
    pub education: Vec<Numbered>,
    /// Nought before the card has a row of its own.
    pub version: i64,
}

/// A school with its place in the list, from one, which taking one off
/// names.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Numbered {
    pub position: usize,
    #[serde(flatten)]
    pub school: School,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NewSchool {
    /// The staff card; one's own where none is named.
    #[serde(default)]
    pub id: Option<String>,
    pub version: i64,
    pub school: String,
    #[serde(default)]
    pub field: Option<String>,
    #[serde(default, deserialize_with = "xlarge_platform::wire::optional_whole")]
    pub year: Option<i64>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SchoolAt {
    /// The staff card; one's own where none is named.
    #[serde(default)]
    pub id: Option<String>,
    pub version: i64,
    /// From one, as the list shows it.
    #[serde(deserialize_with = "xlarge_platform::wire::whole")]
    pub position: i64,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Photo {
    /// The staff card; one's own where none is named.
    #[serde(default)]
    pub id: Option<String>,
    pub version: i64,
    /// The attachment, uploaded first.
    pub photo: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ById {
    pub id: String,
}

/// A birthday in the coming week: the name and the day it falls on, never
/// the year somebody was born.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Birthday {
    pub id: String,
    pub name: String,
    pub on: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Birthdays {
    pub count: usize,
    #[serde(rename = "items")]
    pub birthdays: Vec<Birthday>,
}
