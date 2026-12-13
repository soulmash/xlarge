//! The seller's bank account an e-invoice names for payment.
//!
//! Peppol, XRechnung, CII and Factur-X tell the customer which IBAN to pay.
//! That IBAN is the company's own bank account: the one live account of the
//! invoice's company in the invoice's currency. Bank keeps those accounts, and
//! only `bank.admin` adds one, behind the money gate. Invoice owns the
//! question (ADR 0050); the crate that keeps the accounts answers. Two live
//! accounts in that currency, or none, is no answer: the file does not guess.
//!
//! The answer is copied onto the invoice when it is issued
//! (`invoice.seller_account`), and the database keeps it from moving after
//! that. A file written later prints the copy, so an issued invoice names the
//! account it was issued with. An account typed on a partner is never the
//! seller's.

use std::future::Future;
use std::pin::Pin;
use std::sync::OnceLock;

use serde::Deserialize;
use surrealdb::types::SurrealValue;
use xlarge_platform::context::Ctx;
use xlarge_platform::db::Handle;
use xlarge_platform::error::{AppError, Result};

/// The one implementation the host wired. Empty until `wire`, and a second
/// `wire` is ignored: the host sets it, nobody else appends.
static PORT: OnceLock<&'static dyn SellerAccount> = OnceLock::new();

/// What the host supplies: the IBAN of the one live account of `company`
/// (a company id, `the` for the first) in `currency`, or nothing when there
/// is not exactly one.
pub trait SellerAccount: Send + Sync {
    /// The module that keeps the accounts. A workspace without it has no
    /// account to name, and is not asked.
    fn module(&self) -> &'static str;

    fn seller_iban<'a>(
        &'a self,
        handle: &'a Handle,
        company: &'a str,
        currency: &'a str,
    ) -> Pin<Box<dyn Future<Output = Result<Option<String>>> + Send + 'a>>;
}

/// The host calls this once, from the place it builds the registry.
pub fn wire(port: &'static dyn SellerAccount) {
    let _ = PORT.set(port);
}

/// Whether the host has wired an answer. A product that mounts invoice
/// without the accounts has not, and no file names an account.
pub fn is_wired() -> bool {
    PORT.get().is_some()
}

/// The account an invoice of `company` in `currency` is issued with, or
/// nothing when the host wired none, the workspace does not have the module
/// that keeps the accounts, or there is not exactly one.
pub async fn ask(ctx: &Ctx, company: &str, currency: &str) -> Result<Option<String>> {
    match PORT.get().copied() {
        Some(port) if ctx.workspace_has(port.module()) => {
            port.seller_iban(ctx.handle(), company, currency).await
        }
        _ => Ok(None),
    }
}

#[derive(Debug, Deserialize, SurrealValue)]
struct BackfillMark {
    done: bool,
}

/// Once per workspace: an invoice issued before the copy keeps the account
/// its files printed then, the first live account of the partner carrying
/// the seller's tax number. That copy is written once and never moves, so a
/// partner account typed after the upgrade changes no issued file. A
/// workspace that already ran this keeps the marker and skips. Returns how
/// many invoices took a copy.
pub async fn backfill(handle: &Handle) -> Result<u32> {
    let mut response = handle
        .conn()
        .query("SELECT done FROM type::record('invoice_payee_backfill', 'once')")
        .await
        .map_err(AppError::from)?;
    let marked: Option<BackfillMark> = response.take(0).map_err(AppError::from)?;
    if marked.is_some_and(|row| row.done) {
        return Ok(0);
    }
    let tax = crate::identity::get(handle).await?.tax_number;
    let printed = match tax.as_deref().map(str::trim).filter(|tax| !tax.is_empty()) {
        Some(tax) => xlarge_module_partners::published::payee_for_tax(handle, tax).await?,
        None => None,
    };
    let mut response = handle
        .conn()
        .query(
            "SELECT VALUE record::id(id) FROM invoice
             WHERE state != 'draft' AND seller_account = NONE",
        )
        .await
        .map_err(AppError::from)?;
    let waiting: Vec<String> = response.take(0).map_err(AppError::from)?;
    let iban = printed.as_ref().map(|account| account.iban.clone());
    let bic = printed.and_then(|account| account.bic);
    let mut filled = 0u32;
    for id in waiting {
        handle
            .guarded(
                "UPDATE type::record('invoice', $id) SET
                     seller_account = { iban: $iban ?? NONE, bic: $bic ?? NONE },
                     version = version + 1
                 WHERE seller_account = NONE;",
            )
            .bind("id", id)
            .bind("iban", iban.clone())
            .bind("bic", bic.clone())
            .run()
            .await?;
        filled += 1;
    }
    handle
        .guarded("UPSERT type::record('invoice_payee_backfill', 'once') SET done = true;")
        .run()
        .await?;
    Ok(filled)
}
