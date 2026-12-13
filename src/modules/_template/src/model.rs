//! The __KEY__ record as it crosses the wire.

use serde::{Deserialize, Serialize};
use surrealdb::types::SurrealValue;

/// serde names the fields for the wire, `SurrealValue` for the database.
#[derive(Debug, Clone, Serialize, Deserialize, SurrealValue)]
#[serde(rename_all = "camelCase")]
pub struct Record {
    pub id: String,
    pub name: String,
    /// Put away rather than deleted: the row is still here, and a list that
    /// asks for it still has it.
    pub archived: bool,
    pub version: i64,
}

/// What a caller may set. Deliberately not the same type as the record: a
/// client cannot choose an id, a version, or whether the row is archived.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NewRecord {
    pub name: String,
}

/// What a caller may change, and — the point of this type — which of those they
/// actually mentioned.
///
/// The previous system took a full record and wrote every column, so an update
/// that forgot to repeat a field erased it (docs/invariants.md 505). Here the
/// payload has three answers per field rather than two:
///
/// | The caller sent | the field is | What happens |
/// |---|---|---|
/// | nothing | `None` | the stored value is kept |
/// | `null` | `Some(None)` | it is cleared, because they said so |
/// | a value | `Some(Some(..))` | it is replaced |
///
/// A field that cannot be emptied — like `name` here — is one `Option` shallower
/// and reads the same way, minus the middle row.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Change {
    /// The version the caller read. Contract rule 5: no silent overwrite.
    pub version: i64,
    #[serde(default, deserialize_with = "xlarge_platform::wire::mentioned")]
    pub name: Option<String>,
}

/// What a list may be widened to, alongside the page.
///
/// Off by default, so a list is what a person can still use. An archived row is
/// not gone; `includeArchived` brings it back.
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
