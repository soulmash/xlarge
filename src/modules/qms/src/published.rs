//! What another module may ask of a risk, without reading its table.
//!
//! The question is whether an id is a risk. An opportunity is not. A closed
//! risk still is. Absent is `false`.

use xlarge_platform::db::Handle;
use xlarge_platform::error::{AppError, Result};

/// Whether `id` is a risk in this workspace. An opportunity is not. A closed
/// risk still is. An empty id is not.
pub async fn is_a_risk(handle: &Handle, id: &str) -> Result<bool> {
    let id = id.trim();
    if id.is_empty() {
        return Ok(false);
    }
    let mut response = handle
        .conn()
        .query(
            "SELECT VALUE record::id(id) FROM risk
             WHERE id = type::record('risk', $id) AND kind = 'risk'
             LIMIT 1",
        )
        .bind(("id", id.to_string()))
        .await
        .map_err(AppError::from)?;
    let rows: Vec<String> = response.take(0).map_err(AppError::from)?;
    Ok(!rows.is_empty())
}
