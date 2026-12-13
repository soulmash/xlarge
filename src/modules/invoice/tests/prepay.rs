//! A down-payment invoice keeps the paid gross exact, and the final invoice
//! deducts it once (spec 191).

use rust_decimal::Decimal;
use xlarge_module_invoice::down;
use xlarge_module_invoice::invoices;
use xlarge_module_sales::model::{At, NewLine};
use xlarge_module_sales::orders::{self, NewOrder};
use xlarge_platform::error::Result;

use super::rules;

fn d(text: &str) -> Decimal {
    Decimal::from_str_exact(text).expect("a number")
}

#[tokio::test]
async fn a_down_payment_splits_an_uneven_gross_and_is_deducted_once() -> Result<()> {
    let world = rules::ready().await?;
    let order = orders::create(
        &world.ctx,
        NewOrder {
            partner: world.customer.clone(),
            currency: None,
            note: None,
        },
    )
    .await?;
    orders::add_line(
        &world.ctx,
        NewLine {
            id: order.row.id.clone(),
            version: None,
            panel: None,
            product: Some("VISIT".into()),
            variant: None,
            description: None,
            qty: d("1"),
            unit: None,
            unit_price: None,
            discount: None,
            vat_code: None,
        },
    )
    .await?;
    let found = orders::get(&world.handle, &order.row.id).await?;
    orders::confirm(
        &world.ctx,
        At {
            id: found.row.id.clone(),
            version: found.row.version,
        },
    )
    .await?;

    // 11.97 at 20% has no exact net: 9.98 + 1.99, and the gross stays 11.97.
    let down_id = down::issue_down_payment(&world.ctx, &order.row.id, "dp1197", 1197).await?;
    let down_invoice = invoices::get(&world.handle, &down_id).await?;
    assert_eq!(down_invoice.lines.len(), 1);
    assert_eq!(down_invoice.lines[0].row.line_kind, "down_payment");
    assert_eq!(down_invoice.net, d("9.98"));
    assert_eq!(down_invoice.vat, d("1.99"));
    assert_eq!(down_invoice.gross, d("11.97"));
    assert_eq!(stored_total(&world.handle, &down_id).await?, d("11.97"));

    let final_invoice = invoices::from_order(&world.ctx, &order.row.id).await?;
    assert_eq!(final_invoice.lines.len(), 2);
    assert_eq!(final_invoice.lines[0].row.unit_price, d("800"));
    assert_eq!(final_invoice.lines[1].row.line_kind, "down_payment");
    assert_eq!(final_invoice.lines[1].net, d("-9.98"));
    assert_eq!(final_invoice.lines[1].vat, d("-1.99"));
    assert_eq!(final_invoice.lines[1].gross, d("-11.97"));
    // The visit is 960. The final total is that minus the prepaid 11.97.
    assert_eq!(final_invoice.gross, d("948.03"));
    assert_eq!(
        stored_total(&world.handle, &final_invoice.row.id).await?,
        d("948.03")
    );

    let again = down::deduct_down_payments(&world.ctx, &final_invoice.row.id, &order.row.id).await;
    assert_eq!(
        again.expect_err("deducted once").code,
        "invoice.down_payment_deducted"
    );
    Ok(())
}

/// Loyalty reduces both the order and its down payment. The final invoice
/// allocates that discount and deducts the reduced payment once (spec 200).
#[tokio::test]
async fn a_loyalty_discount_and_reduced_down_payment_are_not_double_counted() -> Result<()> {
    let world = rules::ready().await?;
    let order = orders::create(
        &world.ctx,
        NewOrder {
            partner: world.customer.clone(),
            currency: None,
            note: None,
        },
    )
    .await?;
    orders::add_line(
        &world.ctx,
        NewLine {
            id: order.row.id.clone(),
            version: None,
            panel: None,
            product: None,
            variant: None,
            description: Some("A visit".into()),
            qty: d("1"),
            unit: None,
            unit_price: Some(d("100")),
            discount: None,
            vat_code: Some("KDV20".into()),
        },
    )
    .await?;
    let statement =
        xlarge_module_sales::published::loyalty_discount_statement("order").expect("an order");
    world
        .handle
        .conn()
        .query(statement)
        .bind(("document", order.row.id.clone()))
        .bind(("amount", 1200))
        .await?
        .check()?;
    let discounted = orders::get(&world.handle, &order.row.id).await?;
    assert_eq!(discounted.gross, d("108.00"));
    orders::confirm(
        &world.ctx,
        At {
            id: discounted.row.id.clone(),
            version: discounted.row.version,
        },
    )
    .await?;

    let down_id = down::issue_down_payment(&world.ctx, &order.row.id, "dp1080", 1080).await?;
    let down_invoice = invoices::get(&world.handle, &down_id).await?;
    assert_eq!(down_invoice.gross, d("10.80"));

    let final_invoice = invoices::from_order(&world.ctx, &order.row.id).await?;
    assert_eq!(final_invoice.lines[0].row.loyalty_discount, 1200);
    assert_eq!(final_invoice.lines[0].gross, d("108.00"));
    assert_eq!(final_invoice.lines[1].gross, d("-10.80"));
    assert_eq!(final_invoice.gross, d("97.20"));
    assert_eq!(
        stored_total(&world.handle, &final_invoice.row.id).await?,
        d("97.20")
    );
    let again = down::deduct_down_payments(&world.ctx, &final_invoice.row.id, &order.row.id).await;
    assert_eq!(
        again.expect_err("deducted once").code,
        "invoice.down_payment_deducted"
    );
    Ok(())
}

async fn stored_total(handle: &xlarge_platform::db::Handle, id: &str) -> Result<Decimal> {
    let mut response = handle
        .conn()
        .query("SELECT VALUE total FROM ONLY type::record('invoice', $id)")
        .bind(("id", id.to_string()))
        .await?;
    let total: Option<Decimal> = response.take(0)?;
    Ok(total.unwrap_or(Decimal::ZERO))
}
