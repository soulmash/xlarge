//! The department record as it crosses the wire.

use serde::{Deserialize, Serialize};
use surrealdb::types::SurrealValue;

/// serde names the fields for the wire, `SurrealValue` for the database.
#[derive(Debug, Clone, Serialize, Deserialize, SurrealValue)]
#[serde(rename_all = "camelCase")]
pub struct Record {
    pub id: String,
    pub code: String,
    pub name: String,
    pub description: Option<String>,
    /// Put away rather than deleted: the row is still here, and a list that
    /// asks for it still has it (docs/invariants.md 557).
    pub archived: bool,
    pub version: i64,
}

/// What a caller may set. Deliberately not the same type as the record: a
/// client cannot choose an id, a version, or whether the row is archived.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NewRecord {
    pub code: String,
    pub name: String,
    pub description: Option<String>,
}

/// What a caller may change, and — the point of this type — which of those
/// they actually mentioned.
///
/// The previous system took a full record and wrote every column, so an update
/// that forgot to repeat the description erased it (docs/invariants.md 505).
/// Here the payload is read with three answers per field rather than two:
///
/// | The caller sent | `description` is | What happens |
/// |---|---|---|
/// | nothing | `None` | the stored value is kept |
/// | `null` | `Some(None)` | the stored value is cleared, because they said so |
/// | `"Quality control"` | `Some(Some(..))` | it is replaced |
///
/// Silent data loss is not a rule worth inheriting, and the difference between
/// "I did not mention it" and "remove it" is one only the caller can know.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Change {
    /// The version the caller read. Contract rule 5: no silent overwrite.
    pub version: i64,
    #[serde(default, deserialize_with = "xlarge_platform::wire::mentioned")]
    pub name: Option<String>,
    #[serde(default, deserialize_with = "xlarge_platform::wire::mentioned")]
    pub description: Option<Option<String>>,
}

/// What a list may be widened to, alongside the page.
///
/// Off by default, so a list is the departments a person can still use. An
/// archived one is not gone — `includeArchived` brings it back, and that is
/// the list invariant 557 is about.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Filter {
    #[serde(default)]
    pub include_archived: bool,
}

/// One row by id. A read names a row; it does not have to have read it first.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ById {
    pub id: String,
}

/// One row, at the version the caller read it at. Every write that names a
/// single row takes this shape, and the version is required: a write with no
/// version is a write that would overwrite somebody in silence.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct At {
    pub id: String,
    pub version: i64,
}
