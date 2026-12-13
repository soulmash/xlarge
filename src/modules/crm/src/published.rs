//! What another module may ask of this one, without reading its tables
//! (contract rule 10): what a lead is worth (spec 123: a campaign's return).

use rust_decimal::Decimal;
use xlarge_platform::company::{self, READ_IN_REF};
use xlarge_platform::db::Handle;
use xlarge_platform::error::{AppError, Result};

/// The meetings port CRM declares (spec 196, ADR 0050): what the meetings
/// module implements when it is mounted, and nothing else of CRM.
pub use crate::meetings::{DealMeeting, DealMeetings, NewDealMeeting, next_of, reference};

/// What a lead is expected to be worth (zero where nobody wrote it), or
/// nothing where there is no such lead.
pub async fn lead_worth(handle: &Handle, id: &str) -> Result<Option<Decimal>> {
    let (open, companies) = company::bound(handle);
    let mut response = handle
        .company_read()
        .conn()
        .query(format!(
            "SELECT VALUE worth ?? 0dec FROM type::record('crm_lead', $id)
             WHERE {READ_IN_REF}"
        ))
        .bind(("id", id.trim().to_string()))
        .bind(("xl_open", open))
        .bind(("xl_companies", companies))
        .await
        .map_err(AppError::from)?;
    let found: Option<Decimal> = response.take(0).map_err(AppError::from)?;
    Ok(found)
}
