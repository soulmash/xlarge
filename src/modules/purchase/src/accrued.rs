//! Confirmed purchase-order lines for an accrued-order preview (spec 203, round 1).
//!
//! Receipts, supplier-bill links and supplier returns are purchase's own rows.

use rust_decimal::Decimal;
use surrealdb::types::SurrealValue;
use xlarge_platform::company::{self, READ_IN};
use xlarge_platform::context::Ctx;
use xlarge_platform::db::Handle;
use xlarge_platform::error::{AppError, Result};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OrderState {
    Draft,
    Confirmed,
    Cancelled,
}

#[derive(Debug, Clone)]
pub struct AccrualLine {
    pub id: String,
    pub position: i64,
    pub description: String,
    pub fulfilled: Decimal,
    pub invoiced: Decimal,
    pub returned: Decimal,
    pub unit_price: Decimal,
    pub discount: Decimal,
    pub credited: Decimal,
}

#[derive(Debug, Clone)]
pub struct AccrualOrder {
    pub id: String,
    pub code: String,
    pub state: OrderState,
    pub company: String,
    pub version: i64,
    pub currency: String,
    pub places: u32,
    pub rate: Decimal,
    pub lines: Vec<AccrualLine>,
}

#[derive(Debug, serde::Deserialize, SurrealValue)]
struct Head {
    id: String,
    code: String,
    state: String,
    company: String,
    version: i64,
    currency: String,
}

#[derive(Debug, Clone, serde::Deserialize, SurrealValue)]
struct LineRow {
    id: String,
    order: String,
    position: i64,
    description: String,
    unit_price: Decimal,
    discount: Decimal,
}

fn state_of(state: &str) -> OrderState {
    match state {
        "approved" | "partly_received" | "received" => OrderState::Confirmed,
        "cancelled" => OrderState::Cancelled,
        _ => OrderState::Draft,
    }
}

async fn facts(handle: &Handle, line: &str, cutoff: &str) -> Result<(Decimal, Decimal, Decimal)> {
    let mut response = handle
        .conn()
        .query(
            "RETURN <decimal> math::sum(
                 SELECT VALUE qty FROM purchase_receipt
                 WHERE order_line = type::record('purchase_order_line', $line)
                   AND received_on <= $cutoff
             );
             RETURN <decimal> math::sum(
                 SELECT VALUE receipt.qty FROM purchase_invoice_receipt
                 WHERE receipt.order_line = type::record('purchase_order_line', $line)
                   AND invoice.day <= $cutoff
             );
             RETURN <decimal> math::sum(
                 SELECT VALUE qty FROM purchase_return
                 WHERE receipt.order_line = type::record('purchase_order_line', $line)
                   AND returned_on <= $cutoff
             );",
        )
        .bind(("line", line.to_string()))
        .bind(("cutoff", cutoff.to_string()))
        .await
        .map_err(AppError::from)?;
    let received: Option<Decimal> = response.take(0).map_err(AppError::from)?;
    let billed: Option<Decimal> = response.take(1).map_err(AppError::from)?;
    let returned: Option<Decimal> = response.take(2).map_err(AppError::from)?;
    Ok((
        received.unwrap_or(Decimal::ZERO),
        billed.unwrap_or(Decimal::ZERO),
        returned.unwrap_or(Decimal::ZERO),
    ))
}

/// Every confirmed order the current company may read, in code order.
pub async fn confirmed_ids(ctx: &Ctx) -> Result<Vec<String>> {
    let handle = ctx.handle();
    let (open, companies) = company::bound(handle);
    let mut response = handle
        .company_read()
        .conn()
        .query(format!(
            "SELECT VALUE record::id(id) FROM purchase_order
             WHERE state IN ['approved', 'partly_received', 'received'] AND {READ_IN}
             ORDER BY code"
        ))
        .bind(("xl_open", open))
        .bind(("xl_companies", companies))
        .await
        .map_err(AppError::from)?;
    response.take(0).map_err(AppError::from)
}

/// Read the selected orders and their receipt facts at `cutoff`, in code order.
pub async fn orders(ctx: &Ctx, ids: &[String], cutoff: &str) -> Result<Vec<AccrualOrder>> {
    if ids.is_empty() {
        return Ok(Vec::new());
    }
    chrono::NaiveDate::parse_from_str(cutoff, "%Y-%m-%d")
        .map_err(|_| AppError::new("purchase.accrual_bad_cutoff").on_field("cutoff"))?;
    let handle = ctx.handle();
    let (open, companies) = company::bound(handle);
    let mut response = handle
        .company_read()
        .conn()
        .query(format!(
            "SELECT record::id(id) AS id, code, state,
                    record::id(company ?? type::record('company', 'the')) AS company,
                    version, currency
             FROM purchase_order
             WHERE record::id(id) IN $ids AND {READ_IN}
             ORDER BY code;
             SELECT record::id(id) AS id, record::id(purchase_order) AS order, position,
                    description, unit_price, discount
             FROM purchase_order_line
             WHERE record::id(purchase_order) IN $ids
             ORDER BY purchase_order, position"
        ))
        .bind(("ids", ids.to_vec()))
        .bind(("xl_open", open))
        .bind(("xl_companies", companies))
        .await
        .map_err(AppError::from)?;
    let heads: Vec<Head> = response.take(0).map_err(AppError::from)?;
    let rows: Vec<LineRow> = response.take(1).map_err(AppError::from)?;
    let base = crate::orders::base_of(ctx).await?;
    let mut orders = Vec::with_capacity(heads.len());
    for head in heads {
        let state = state_of(&head.state);
        let own: Vec<LineRow> = rows
            .iter()
            .filter(|row| row.order == head.id)
            .cloned()
            .collect();
        if state != OrderState::Confirmed || own.is_empty() {
            orders.push(AccrualOrder {
                id: head.id,
                code: head.code,
                state,
                company: head.company,
                version: head.version,
                currency: head.currency,
                places: 2,
                rate: Decimal::ONE,
                lines: Vec::new(),
            });
            continue;
        }
        let places = crate::orders::places_of(handle, &head.currency).await?;
        let rate = if head.currency == base {
            Decimal::ONE
        } else {
            xlarge_module_currency::published::rate_on(handle, &head.currency, cutoff)
                .await?
                .map(|rate| rate.rate)
                .ok_or_else(|| {
                    AppError::new("purchase.accrual_rate_missing")
                        .with("currency", head.currency.clone())
                        .with("cutoff", cutoff.to_string())
                })?
        };
        let mut lines = Vec::with_capacity(own.len());
        for row in own {
            let (received, billed, returned) = facts(handle, &row.id, cutoff).await?;
            lines.push(AccrualLine {
                id: row.id,
                position: row.position,
                description: row.description,
                fulfilled: received,
                invoiced: billed,
                returned,
                unit_price: row.unit_price,
                discount: row.discount,
                credited: Decimal::ZERO,
            });
        }
        orders.push(AccrualOrder {
            id: head.id,
            code: head.code,
            state,
            company: head.company,
            version: head.version,
            currency: head.currency,
            places,
            rate,
            lines,
        });
    }
    Ok(orders)
}
