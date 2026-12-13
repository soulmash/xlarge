//! Bank's answer to the seller account an invoice is issued with (ADR
//! 0050).
//!
//! The one live account of the invoice's company in the invoice's currency.
//! Two such accounts, or none, is nothing: an e-invoice does not guess which
//! IBAN to name. An archived account is not live. Only `bank.admin` adds an
//! account, behind the money gate, and its IBAN never changes.

use std::future::Future;
use std::pin::Pin;

use serde::Deserialize;
use surrealdb::types::SurrealValue;
use xlarge_platform::company::{self, READ_IN};
use xlarge_platform::db::Handle;
use xlarge_platform::error::{AppError, Result};

/// The company's account, as the host wires it into invoice's port.
pub struct CompanyAccount;

/// One process-wide answer. The host passes a reference to invoice's `wire`.
pub static COMPANY_ACCOUNT: CompanyAccount = CompanyAccount;

impl xlarge_module_invoice::published::SellerAccount for CompanyAccount {
    fn module(&self) -> &'static str {
        "bank"
    }

    fn seller_iban<'a>(
        &'a self,
        handle: &'a Handle,
        company: &'a str,
        currency: &'a str,
    ) -> Pin<Box<dyn Future<Output = Result<Option<String>>> + Send + 'a>> {
        let handle = handle.clone();
        let company = company.to_string();
        let currency = currency.to_string();
        Box::pin(async move { company_iban(&handle, &company, &currency).await })
    }
}

#[derive(Debug, Deserialize, SurrealValue)]
struct Held {
    iban: String,
}

/// The IBAN of the one live account of `company` in `currency`, or nothing
/// when there is not exactly one. A row written before accounts had a company
/// is the first company's.
pub async fn company_iban(
    handle: &Handle,
    company: &str,
    currency: &str,
) -> Result<Option<String>> {
    let (open, companies) = company::bound(handle);
    let mut response = handle
        .company_read()
        .conn()
        .query(format!(
            "SELECT iban FROM bank_account
             WHERE (company ?? type::record('company', 'the')) = type::record('company', $company)
               AND currency = $currency AND archived = false AND {READ_IN}
             LIMIT 2"
        ))
        .bind(("company", company.trim().to_string()))
        .bind(("currency", currency.trim().to_string()))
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
