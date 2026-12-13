//! What another module may ask of this one (contract rule 10): the IBAN a
//! payment shows, checked the same way an account is typed (spec 185).

use serde::Deserialize;
use surrealdb::types::SurrealValue;
use xlarge_platform::company::{self, READ_IN};
use xlarge_platform::db::Handle;
use xlarge_platform::error::{AppError, Result};

/// An IBAN without its spaces, in capitals, or `bank.bad_iban`.
pub fn iban_of(typed: &str) -> Result<String> {
    crate::banking::iban_of(typed)
}

/// A live account's own IBAN, the currency that account keeps, and the
/// company it belongs to (a row from before the field is `the`).
#[derive(Debug, Clone, Deserialize, SurrealValue)]
pub struct AccountIban {
    pub iban: String,
    pub currency: String,
    pub company: String,
}

/// The live account `typed` names, or none when no account has that IBAN.
/// A shape that is not an IBAN is `bank.bad_iban`.
pub async fn account_iban(handle: &Handle, typed: &str) -> Result<Option<AccountIban>> {
    let iban = iban_of(typed)?;
    let (open, companies) = company::bound(handle);
    let mut response = handle
        .company_read()
        .conn()
        .query(format!(
            "SELECT iban, currency,
                    record::id(company ?? type::record('company', 'the')) AS company
             FROM bank_account
             WHERE iban = $iban AND archived = false AND {READ_IN} LIMIT 1"
        ))
        .bind(("iban", iban))
        .bind(("xl_open", open))
        .bind(("xl_companies", companies))
        .await
        .map_err(AppError::from)?;
    let found: Vec<AccountIban> = response.take(0).map_err(AppError::from)?;
    Ok(found.into_iter().next())
}
