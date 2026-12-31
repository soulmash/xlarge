//! A customer's issued invoices in the portal, beside their quotes (spec 020).
//!
//! Only the invoices issued to the partner the session's link was issued for:
//! never a draft, a cancelled one or another customer's. Read through invoice's
//! door (contract rule 10).

use rust_decimal::Decimal;
use serde::Serialize;
use xlarge_platform::context::Ctx;
use xlarge_platform::error::{AppError, Result};
use xlarge_platform::page::{Listing, Page};
use xlarge_platform::registry::{ActionDef, ActionKind};
use xlarge_platform::wire::read;

/// One invoice as the portal lists it.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PortalInvoice {
    pub id: String,
    pub number: Option<String>,
    pub issued_on: Option<String>,
    pub due_on: String,
    pub currency: String,
    pub net: Decimal,
    pub vat: Decimal,
    pub gross: Decimal,
    /// What is still open on it, never below nought, and whether it is open,
    /// partly paid or paid (spec 026).
    pub open: Decimal,
    pub payment_state: String,
}

fn customer(ctx: &Ctx) -> Result<String> {
    ctx.principal()
        .portal
        .clone()
        .ok_or_else(|| AppError::forbidden("portal.only_for_a_customer"))
}

/// The customer's issued invoices, newest first.
pub async fn invoices(ctx: &Ctx, page: Page) -> Result<Listing<PortalInvoice>> {
    let partner = customer(ctx)?;
    let found =
        xlarge_module_invoice::published::issued_for_customer(ctx.handle(), &partner, &page)
            .await?;
    Ok(Listing {
        rows: found
            .rows
            .into_iter()
            .map(|invoice| PortalInvoice {
                id: invoice.row.id,
                number: invoice.row.number,
                issued_on: invoice.row.issued_on,
                due_on: invoice.row.due_on,
                currency: invoice.row.currency,
                net: invoice.net,
                vat: invoice.vat,
                gross: invoice.gross,
                open: invoice.open,
                payment_state: invoice.payment_state,
            })
            .collect(),
        next_cursor: found.next_cursor,
    })
}

pub fn definitions() -> Vec<ActionDef> {
    vec![ActionDef {
        name: "customer_portal.invoices",
        permission: "customer_portal.portal",
        kind: ActionKind::Read,
        confirm: false,
        script_safe: true,
        summary: "A customer's own issued invoices, newest first",
        personal: &[],
        handler: |ctx, input| {
            Box::pin(async move {
                let page: Page = read(input)?;
                serde_json::to_value(invoices(&ctx, page).await?)
                    .map_err(|_| AppError::internal("action.bad_output"))
            })
        },
    }]
}
