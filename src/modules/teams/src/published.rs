//! What another module may ask of this one, without reading its table.
//!
//! An event or a job for a team (spec 111) asks who is on it.

use xlarge_platform::db::Handle;
use xlarge_platform::error::{AppError, Result};

/// The accounts on a team, its lead among them; none when there is no such
/// team.
pub async fn members_of(handle: &Handle, team: &str) -> Result<Vec<String>> {
    let mut found = handle
        .conn()
        .query(
            "SELECT VALUE array::distinct(array::concat(
                 members.map(|$m| record::id($m)),
                 IF lead = NONE THEN [] ELSE [record::id(lead)] END
             )) FROM type::record('team', $team)",
        )
        .bind(("team", team.to_string()))
        .await
        .map_err(AppError::from)?;
    let found: Vec<Vec<String>> = found.take(0).map_err(AppError::from)?;
    Ok(found.into_iter().next().unwrap_or_default())
}

/// A team's name, when there is such a team.
pub async fn name_of(handle: &Handle, team: &str) -> Result<Option<String>> {
    let mut found = handle
        .conn()
        .query("SELECT VALUE name FROM type::record('team', $team)")
        .bind(("team", team.to_string()))
        .await
        .map_err(AppError::from)?;
    let found: Vec<String> = found.take(0).map_err(AppError::from)?;
    Ok(found.into_iter().next())
}
