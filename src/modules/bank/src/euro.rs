//! Bank's answer to the euro account an invoice asks for (ADR 0050).
//!
//! The one live account of the invoice's company whose currency is euro. Two
//! live euro accounts, or none, is nothing: an invoice does not guess which
//! IBAN to print. Another company's account is never counted, even for a
//! person who reads both (spec 189). An archived account
//! is not live.

use std::future::Future;
use std::pin::Pin;

use serde::Deserialize;
use surrealdb::types::SurrealValue;
use xlarge_platform::company::{self, READ_IN};
use xlarge_platform::db::Handle;
use xlarge_platform::error::{AppError, Result};

/// The one euro account, as the host wires it into invoice's port.
pub struct OneEuro;

/// One process-wide answer. The host passes a reference to invoice's `wire`.
pub static ONE_EURO: OneEuro = OneEuro;

impl xlarge_module_invoice::published::EuroAccount for OneEuro {
    fn euro_iban<'a>(
        &'a self,
        handle: &'a Handle,
        company: &'a str,
    ) -> Pin<Box<dyn Future<Output = Result<Option<String>>> + Send + 'a>> {
        let handle = handle.clone();
        Box::pin(async move { one_euro_iban(&handle, company).await })
    }
}

#[derive(Debug, Deserialize, SurrealValue)]
struct Held {
    iban: String,
}

/// The IBAN of the one live euro account of `company`, or nothing when that
/// company has not exactly one. A row from before the field is `company:the`.
pub async fn one_euro_iban(handle: &Handle, company: &str) -> Result<Option<String>> {
    let (open, companies) = company::bound(handle);
    let mut response = handle
        .company_read()
        .conn()
        .query(format!(
            "SELECT iban FROM bank_account
             WHERE currency = 'EUR' AND archived = false
               AND record::id(company ?? type::record('company', 'the')) = $company
               AND {READ_IN}
             LIMIT 2"
        ))
        .bind(("company", company.trim().to_string()))
        .bind(("xl_open", open))
        .bind(("xl_companies", companies))
        .await
        .map_err(AppError::from)?;
    let rows: Vec<Held> = response.take(0).map_err(AppError::from)?;
    Ok(match rows.as_slice() {
        [one] => Some(one.iban.clone()),
        _ => None,
    })
}
