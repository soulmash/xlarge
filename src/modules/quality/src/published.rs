//! What another module may ask of this one, without reading its tables.
//!
//! Contract rule 10: a job (spec 110) is named on a nonconformity, an
//! incident or a complaint through this module, which writes its own record,
//! and lists those that name it by asking this module for them. A CAPA
//! (`qms`, spec 100) copies a record's title, follows the nonconformity a
//! check or a result opened, says on the record that it was opened, and a
//! management review or the annual report counts complaints, all through
//! here.

use serde::{Deserialize, Serialize};
use surrealdb::types::SurrealValue;
use xlarge_platform::company::{self, READ_IN};
use xlarge_platform::db::Handle;
use xlarge_platform::error::{AppError, Result};

/// A record that names a job: its kind, its id, its number and its title.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, SurrealValue)]
pub struct NamesAJob {
    pub kind: String,
    pub id: String,
    pub number: String,
    pub title: String,
}

/// Every nonconformity, incident and complaint that names this job, by kind
/// and number.
pub async fn of_work_order(handle: &Handle, job: &str) -> Result<Vec<NamesAJob>> {
    let (open, companies) = company::bound(handle);
    let mut response = handle
        .company_read()
        .conn()
        .query(format!(
            "SELECT 'nonconformity' AS kind, record::id(id) AS id, number, title
                 FROM nonconformity WHERE work_order = $job AND {READ_IN} ORDER BY number;
             SELECT 'incident' AS kind, record::id(id) AS id, number, title
                 FROM incident WHERE work_order = $job AND {READ_IN} ORDER BY number;
             SELECT 'complaint' AS kind, record::id(id) AS id, number, title
                 FROM complaint WHERE work_order = $job AND {READ_IN} ORDER BY number;"
        ))
        .bind(("xl_open", open))
        .bind(("xl_companies", companies))
        .bind(("job", job.to_string()))
        .await
        .map_err(AppError::from)?;
    let mut named = Vec::new();
    for at in 0..3 {
        let found: Vec<NamesAJob> = response.take(at).map_err(AppError::from)?;
        named.extend(found);
    }
    Ok(named)
}

/// Name the job that answers a nonconformity, an incident or a complaint, or
/// take it off (spec 110): quality's own write, done where its records are
/// written (`work_orders_link`). None when the id is none of the three.
pub async fn name_work_order(
    handle: &Handle,
    id: &str,
    job: Option<&str>,
) -> Result<Option<NamesAJob>> {
    crate::work_orders_link::name_work_order(handle, id, job).await
}

/// The title of a nonconformity, an incident or a complaint, which a CAPA
/// copies when it is opened (spec 100). None when `kind` is not one of the
/// three or no such record is in the companies this handle reads.
pub async fn title_of(handle: &Handle, kind: &str, id: &str) -> Result<Option<String>> {
    let query = match kind {
        "nonconformity" => {
            "SELECT VALUE title FROM nonconformity WHERE id = type::record('nonconformity', $id)"
        }
        "incident" => "SELECT VALUE title FROM incident WHERE id = type::record('incident', $id)",
        "complaint" => {
            "SELECT VALUE title FROM complaint WHERE id = type::record('complaint', $id)"
        }
        _ => return Ok(None),
    };
    let (open, companies) = company::bound(handle);
    let mut response = handle
        .company_read()
        .conn()
        .query(format!("{query} AND {READ_IN}"))
        .bind(("xl_open", open))
        .bind(("xl_companies", companies))
        .bind(("id", id.to_string()))
        .await
        .map_err(AppError::from)?;
    let found: Vec<String> = response.take(0).map_err(AppError::from)?;
    Ok(found.into_iter().next())
}

/// The nonconformity a failing check opened (spec 022), when it opened one.
pub async fn nonconformity_of_check(handle: &Handle, check: &str) -> Result<Option<String>> {
    let (open, companies) = company::bound(handle);
    let mut response = handle
        .company_read()
        .conn()
        .query(format!(
            "SELECT VALUE record::id(id) FROM nonconformity
             WHERE from_check = type::record('quality_check', $check) AND {READ_IN} LIMIT 1"
        ))
        .bind(("xl_open", open))
        .bind(("xl_companies", companies))
        .bind(("check", check.to_string()))
        .await
        .map_err(AppError::from)?;
    let found: Vec<String> = response.take(0).map_err(AppError::from)?;
    Ok(found.into_iter().next())
}

/// The nonconformity opened for a result out of specification, by the
/// result's id as the vertical that wrote it named it, when one was opened.
pub async fn nonconformity_of_result(handle: &Handle, result: &str) -> Result<Option<String>> {
    let (open, companies) = company::bound(handle);
    let mut response = handle
        .company_read()
        .conn()
        .query(format!(
            "SELECT VALUE record::id(id) FROM nonconformity
             WHERE from_result = $result AND {READ_IN} LIMIT 1"
        ))
        .bind(("xl_open", open))
        .bind(("xl_companies", companies))
        .bind(("result", result.to_string()))
        .await
        .map_err(AppError::from)?;
    let found: Vec<String> = response.take(0).map_err(AppError::from)?;
    Ok(found.into_iter().next())
}

/// Say on a nonconformity or a complaint that a CAPA was opened for it (spec
/// 100, ADR 0027): quality's own write, done where its records are written
/// (`capa_link`), once and only while the record is still being worked.
pub async fn mark_capa_opened(handle: &Handle, kind: &str, id: &str) -> Result<()> {
    crate::capa_link::mark_capa_opened(handle, kind, id).await
}

/// Complaints still being worked and complaints closed or rejected, now: a
/// management review's input (spec 101).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ComplaintsNow {
    pub open: i64,
    pub closed: i64,
}

/// How many complaints are open and how many are closed or rejected.
pub async fn complaints_now(handle: &Handle) -> Result<ComplaintsNow> {
    let (open, companies) = company::bound(handle);
    let mut response = handle
        .company_read()
        .conn()
        .query(format!(
            "SELECT VALUE count() FROM complaint
                 WHERE state NOT IN ['closed', 'rejected'] AND {READ_IN} GROUP ALL;
             SELECT VALUE count() FROM complaint
                 WHERE state IN ['closed', 'rejected'] AND {READ_IN} GROUP ALL;"
        ))
        .bind(("xl_open", open))
        .bind(("xl_companies", companies))
        .await
        .map_err(AppError::from)?;
    let still: Vec<i64> = response.take(0).map_err(AppError::from)?;
    let done: Vec<i64> = response.take(1).map_err(AppError::from)?;
    Ok(ComplaintsNow {
        open: still.first().copied().unwrap_or(0),
        closed: done.first().copied().unwrap_or(0),
    })
}

/// How many complaints were received from one day to another, both
/// included (`YYYY-MM-DD`): the annual quality report's count (spec 102).
pub async fn complaints_received(handle: &Handle, from: &str, to: &str) -> Result<i64> {
    let (open, companies) = company::bound(handle);
    let mut response = handle
        .company_read()
        .conn()
        .query(format!(
            "SELECT VALUE count() FROM complaint
             WHERE received_on >= $from AND received_on <= $to AND {READ_IN} GROUP ALL"
        ))
        .bind(("xl_open", open))
        .bind(("xl_companies", companies))
        .bind(("from", from.to_string()))
        .bind(("to", to.to_string()))
        .await
        .map_err(AppError::from)?;
    let found: Vec<i64> = response.take(0).map_err(AppError::from)?;
    Ok(found.first().copied().unwrap_or(0))
}
