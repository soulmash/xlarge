//! The company wall for quotes and orders (spec 189).
//!
//! A row written before the field is `company:the`. The company session
//! cannot read `app_user` (spec 177), so an address is resolved afterwards
//! on the editor connection.

use xlarge_platform::company;
use xlarge_platform::db::Handle;
use xlarge_platform::error::{AppError, Result};

pub(crate) use xlarge_platform::company::READ_IN;

/// The address `fn::who` would have read.
pub(crate) async fn address(handle: &Handle, id: &str) -> String {
    if id.contains('@') {
        return id.to_string();
    }
    xlarge_platform::identity::get_by_id(handle, id)
        .await
        .map(|user| user.email)
        .unwrap_or_else(|_| id.to_string())
}

/// The company stored on this quote. A company this request cannot see is
/// the same as no quote. The statement is written here: a query built in
/// another function and handed over is text the boundary scan cannot see.
pub(crate) async fn quote_company(handle: &Handle, id: &str) -> Result<String> {
    let (open, companies) = company::bound(handle);
    let mut response = handle
        .company_read()
        .conn()
        .query(format!(
            "SELECT VALUE record::id(company ?? type::record('company', 'the')) \
             FROM type::record('quote', $id) WHERE {READ_IN}"
        ))
        .bind(("id", id.trim().to_string()))
        .bind(("xl_open", open))
        .bind(("xl_companies", companies))
        .await
        .map_err(AppError::from)?;
    let found: Option<String> = response.take(0).map_err(AppError::from)?;
    found.ok_or_else(|| AppError::not_found("sales.quote_not_found"))
}
