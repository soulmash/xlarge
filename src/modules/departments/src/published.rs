//! What another module may ask of this one, without reading its table.
//!
//! Contract rule 10: a module reaches another module's tables only through what
//! that module publishes. This is the Rust half — a read-only lookup that turns
//! the code a person types into the department another module links to — and
//! the other half is `[publishes] fields` in `module.toml`, the columns another
//! module may read through that link.
//!
//! Absent is `None`, never a refusal: the caller knows which of its own fields
//! the code came from, and names its own refusal.

use serde::{Deserialize, Serialize};
use surrealdb::types::SurrealValue;
use xlarge_platform::db::Handle;
use xlarge_platform::error::{AppError, Result};

/// A department, as much of it as another module needs to name it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, SurrealValue)]
pub struct DepartmentRef {
    pub id: String,
    pub code: String,
    pub name: String,
    /// Closed rather than gone. A card from last year still names the
    /// department, and whether a closed one may take somebody new is the
    /// caller's rule. Published as `departments.archived`.
    pub archived: bool,
}

/// The department a code names, whatever case it was typed in.
///
/// Archived ones too: a card from last year still names the department it was
/// in, and whether a closed department may take somebody new is the caller's
/// rule, not this lookup's.
pub async fn by_code(handle: &Handle, code: &str) -> Result<Option<DepartmentRef>> {
    let mut response = handle
        .conn()
        .query(
            "SELECT record::id(id) AS id, code, name, archived FROM departments
             WHERE code = string::uppercase(string::trim($code)) LIMIT 1",
        )
        .bind(("code", code.to_string()))
        .await
        .map_err(AppError::from)?;
    let found: Vec<DepartmentRef> = response.take(0).map_err(AppError::from)?;
    Ok(found.into_iter().next())
}

/// The department with this id (spec 115: where an incident happened).
pub async fn by_id(handle: &Handle, id: &str) -> Result<Option<DepartmentRef>> {
    let mut response = handle
        .conn()
        .query(
            "SELECT record::id(id) AS id, code, name, archived FROM type::record('departments', $id)",
        )
        .bind((
            "id",
            id.trim().trim_start_matches("departments:").to_string(),
        ))
        .await
        .map_err(AppError::from)?;
    let found: Option<DepartmentRef> = response.take(0).map_err(AppError::from)?;
    Ok(found)
}
