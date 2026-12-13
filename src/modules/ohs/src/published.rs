//! What another module may ask of this one, without reading its tables
//! (contract rule 10): how many incidents are not closed (spec 126: the
//! crisis centre).

use xlarge_platform::db::Handle;
use xlarge_platform::error::{AppError, Result};

/// The incidents reported and not yet closed.
pub async fn open_incidents(handle: &Handle) -> Result<i64> {
    let mut found = handle
        .conn()
        .query("SELECT count() AS n FROM ohs_incident WHERE state != 'closed' GROUP ALL")
        .await
        .map_err(AppError::from)?;
    let rows: Vec<serde_json::Value> = found.take(0).map_err(AppError::from)?;
    Ok(rows.first().and_then(|row| row["n"].as_i64()).unwrap_or(0))
}
