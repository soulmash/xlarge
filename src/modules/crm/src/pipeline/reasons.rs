// ───────────────────────────── reasons ───────────────────────────────

use xlarge_platform::company::{self, READ_IN_REF};
use xlarge_platform::db::Handle;
use xlarge_platform::error::{AppError, Result};
use xlarge_platform::ids;
use xlarge_platform::page::Listing;

use crate::model::{At, NewReason, Reason};

use super::REASON_FIELDS;

pub async fn reasons(handle: &Handle) -> Result<Vec<Reason>> {
    let (open, companies) = company::bound(handle);
    let mut response = handle
        .company_read()
        .conn()
        .query(format!(
            "SELECT {REASON_FIELDS} FROM crm_reason WHERE {READ_IN_REF}
             ORDER BY archived, name"
        ))
        .bind(("xl_open", open))
        .bind(("xl_companies", companies))
        .await
        .map_err(AppError::from)?;
    response.take(0).map_err(AppError::from)
}

pub async fn open_reasons(handle: &Handle) -> Result<Listing<Reason>> {
    Ok(Listing {
        rows: reasons(handle)
            .await?
            .into_iter()
            .filter(|reason| !reason.archived)
            .collect(),
        next_cursor: None,
    })
}

pub async fn add_reason(handle: &Handle, input: NewReason) -> Result<Reason> {
    let id = ids::new_id();
    let company = company::write_company(handle, None)?;
    handle
        .guarded(
            "CREATE type::record('crm_reason', $id) SET
                 company_ref = type::record('company', $company), name = $name;",
        )
        .bind("company", company)
        .bind("id", &id)
        .bind("name", input.name.trim())
        .run()
        .await?;
    reasons(handle)
        .await?
        .into_iter()
        .find(|reason| reason.id == id)
        .ok_or_else(|| AppError::internal("crm.not_written"))
}

pub(crate) async fn reason_company(handle: &Handle, id: &str) -> Result<String> {
    let (open, companies) = company::bound(handle);
    let mut response = handle
        .company_read()
        .conn()
        .query(format!(
            "SELECT VALUE record::id(company_ref ?? type::record('company', 'the'))
             FROM type::record('crm_reason', $id) WHERE {READ_IN_REF}"
        ))
        .bind(("id", id.to_string()))
        .bind(("xl_open", open))
        .bind(("xl_companies", companies))
        .await
        .map_err(AppError::from)?;
    let rows: Vec<String> = response.take(0).map_err(AppError::from)?;
    rows.into_iter()
        .next()
        .ok_or_else(|| AppError::not_found("crm.no_such_reason").on_field("reason"))
}

pub async fn archive_reason(handle: &Handle, at: At) -> Result<()> {
    let company = reason_company(handle, &at.id).await?;
    company::write_company(handle, Some(&company))?;
    handle
        .guarded(
            "LET $put = (UPDATE type::record('crm_reason', $id) SET archived = true,
                 version = version + 1
             WHERE version = $version AND company_ref = type::record('company', $company)
             RETURN VALUE id);
             IF array::len($put) = 0 { THROW '{\"code\":\"crm.stale\",\"field\":\"version\"}' };",
        )
        .bind("company", company)
        .bind("id", &at.id)
        .bind("version", at.version)
        .run()
        .await?;
    Ok(())
}
