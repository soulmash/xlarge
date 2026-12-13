//! The partner that is a company (spec 189, ADR 0050).
//!
//! Invoice asks the partners door to write it, because a partner is that
//! module's table. The company record is the platform's: this module asks
//! the platform which companies have no partner, and asks it to store the
//! one it made. The host wires [`MAKER`] into the platform's slot, so a
//! company added through the door gets its partner at once. [`ensure_all`]
//! runs from this module's migration whether or not that slot is wired.

use std::future::Future;
use std::pin::Pin;

use xlarge_module_partners::published::{self, Brought};
use xlarge_platform::company_partner::Maker;
use xlarge_platform::db::Handle;
use xlarge_platform::error::Result;
use xlarge_platform::identity;

/// The writer the host wires. One process-wide value.
pub struct CompanyPartners;

/// One process-wide writer. The host holds it for the life of the process.
pub static MAKER: CompanyPartners = CompanyPartners;

impl Maker for CompanyPartners {
    fn fill<'a>(
        &'a self,
        handle: &'a Handle,
        company: &'a str,
    ) -> Pin<Box<dyn Future<Output = Result<()>> + Send + 'a>> {
        let handle = handle.clone();
        let company = company.to_string();
        Box::pin(async move { fill_one(&handle, &company).await })
    }
}

/// Give every company that has none the partner that is that company.
///
/// Idempotent: a company that already names a partner is left alone, and a
/// second run keeps the same partner. A database with no company table yet
/// is left alone, so a mounted set can bring invoice up before the platform's
/// companies exist.
pub async fn ensure_all(handle: &Handle) -> Result<()> {
    // A carried invoice is migrated before partners. Nothing is written
    // until that schema is ready; the extend pass asks again.
    if !published::tables_ready(handle).await? {
        return Ok(());
    }
    ensure_all_after_schemas(handle).await
}

/// The extend pass runs after every module's schema, even when an index build
/// means the partners version row is not written yet.
pub(crate) async fn ensure_all_after_schemas(handle: &Handle) -> Result<()> {
    for (id, name) in identity::companies_without_partner(handle).await? {
        link(handle, &id, &name).await?;
    }
    Ok(())
}

/// The partner id stored on this company, when it has one.
pub(crate) async fn partner_id(handle: &Handle, company: &str) -> Result<Option<String>> {
    match identity::company_of(handle, company).await {
        Ok(found) => Ok(found.partner),
        Err(err) if err.code == "identity.no_such_company" => Ok(None),
        Err(err) => Err(err),
    }
}

async fn fill_one(handle: &Handle, company: &str) -> Result<()> {
    let found = match identity::company_of(handle, company).await {
        Ok(found) => found,
        Err(err) if err.code == "identity.no_such_company" => return Ok(()),
        Err(err) => return Err(err),
    };
    if found.partner.is_some() {
        return Ok(());
    }
    link(handle, company, &found.name).await
}

/// `co-` plus the company id, when that fits a partner code (spec 189).
/// A longer id takes the next customer number, so the code stays unique.
fn partner_code(company: &str) -> Option<String> {
    let code = format!("co-{company}");
    (code.len() <= 24).then_some(code)
}

async fn link(handle: &Handle, company: &str, name: &str) -> Result<()> {
    if partner_id(handle, company).await?.is_some() {
        return Ok(());
    }
    let made = match partner_code(company) {
        Some(code) => match published::for_company(handle, name, &code).await {
            Ok(id) => id,
            Err(err) if err.code == "partners.code_taken" => next_partner(handle, name).await?,
            Err(err) => return Err(err),
        },
        None => next_partner(handle, name).await?,
    };
    identity::set_company_partner(handle, company, &made).await
}

async fn next_partner(handle: &Handle, name: &str) -> Result<String> {
    published::bring(
        handle,
        Brought {
            name: name.to_string(),
            kind: "both".to_string(),
            tax_number: None,
            email: None,
            phone: None,
            address: None,
            city: None,
        },
    )
    .await
}
