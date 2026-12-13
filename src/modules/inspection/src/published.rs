//! What another module may ask of this one, without reading its table.
//!
//! An edition that refuses an assignment — an inspector who is also on a
//! service job for the same item — reads this, and does not read the table.
//! This edition keeps no independence type. Absent is `None`.

use serde::{Deserialize, Serialize};
use xlarge_platform::db::Handle;
use xlarge_platform::error::Result;

use crate::visits;

/// The facts of an assignment: who, the item, the region, the scheme, and
/// where the inspection stands.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Assignment {
    pub id: String,
    pub code: String,
    pub item: String,
    /// The staff card, when one has been given.
    pub employee: Option<String>,
    /// The account that card signs in with, when it has one.
    pub user: Option<String>,
    pub region: String,
    pub scheme: String,
    pub state: String,
}

/// One inspection's assignment, or `None` when there is no such row.
pub async fn assignment(handle: &Handle, id: &str) -> Result<Option<Assignment>> {
    let found = match visits::row(handle, id).await {
        Ok(row) => row,
        Err(err) if err.code == "inspection.no_such" => return Ok(None),
        Err(err) => return Err(err),
    };
    let user = match found.inspector.as_deref() {
        Some(card) => xlarge_module_employees::published::user_of(handle, card).await?,
        None => None,
    };
    Ok(Some(Assignment {
        id: found.id,
        code: found.code,
        item: found.item,
        employee: found.inspector,
        user,
        region: found.region,
        scheme: found.scheme,
        state: found.state,
    }))
}
