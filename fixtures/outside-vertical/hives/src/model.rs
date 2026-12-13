//! A hive and its weights, as they cross the wire.

use serde::{Deserialize, Serialize};
use surrealdb::types::SurrealValue;

/// serde names the fields for the wire, `SurrealValue` for the database.
#[derive(Debug, Clone, Serialize, Deserialize, SurrealValue)]
#[serde(rename_all = "camelCase")]
pub struct Hive {
    pub id: String,
    pub name: String,
    pub version: i64,
}

/// One weight a hive was given, its kilograms a decimal written out.
#[derive(Debug, Clone, Serialize, Deserialize, SurrealValue)]
#[serde(rename_all = "camelCase")]
pub struct Weight {
    pub hive: String,
    pub at: String,
    pub kilograms: String,
}

/// One weight as a person or a scale sends it.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NewWeight {
    pub at: String,
    pub kilograms: String,
}

/// A weight entered by hand, for one hive.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Weigh {
    pub hive: String,
    #[serde(flatten)]
    pub weight: NewWeight,
}

/// What a scale sends in one call.
#[derive(Debug, Clone, Deserialize)]
pub struct Batch {
    pub readings: Vec<NewWeight>,
}
