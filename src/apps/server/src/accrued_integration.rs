//! Real-schema integration of the accrued-order preview (spec 203, round 1).

use xlarge_platform::context::Ctx;
use xlarge_platform::error::Result;

async fn context() -> Ctx {
    let fixture = crate::walk_helpers::ready().await;
    let token = fixture.owner().await;
    Ctx::open(&fixture.db, &fixture.files, "acme", &token)
        .await
        .expect("owner context")
}

#[tokio::test]
async fn sales_preview_uses_only_cutoff_facts_and_groups_whole_kurus_lines() -> Result<()> {
    let ctx = context().await;
    crate::accrued_port::wire();
    let handle = ctx.handle();
    handle
        .conn()
        .query(
            "CREATE type::record('partner', 'customer') SET code = 'CUS', name = 'Customer', kind = 'customer';
             CREATE type::record('stock_location', 'shelf') SET code = 'SHELF', name = 'Shelf', kind = 'internal';
             CREATE type::record('product', 'analysis') SET sku = 'ANALYSIS', name = 'Analysis',
                 unit = (SELECT VALUE id FROM uom WHERE code = 'PCS' LIMIT 1)[0];
             CREATE type::record('sales_order', 'so1') SET company = type::record('company', 'the'),
                 code = 'SIP-2026-0001', partner = type::record('partner', 'customer'), currency = 'TRY',
                 state = 'confirmed', confirmed_on = '2026-01-10', created_by = type::record('app_user', $by);
             CREATE type::record('sales_order_line', 'sol1') SET sales_order = type::record('sales_order', 'so1'),
                 position = 1, product = type::record('product', 'analysis'), description = 'Analysis',
                 qty = 10dec, unit = 'PCS', unit_price = 100dec, discount = 10dec,
                 vat_code = 'KDV20', vat_rate = 20dec;
             CREATE type::record('sales_order', 'so2') SET company = type::record('company', 'the'),
                 code = 'SIP-2026-0002', partner = type::record('partner', 'customer'), currency = 'TRY',
                 state = 'confirmed', confirmed_on = '2026-01-10', created_by = type::record('app_user', $by);
             CREATE type::record('sales_order_line', 'sol2') SET sales_order = type::record('sales_order', 'so2'),
                 position = 1, product = type::record('product', 'analysis'), description = 'Half A',
                 qty = 1dec, unit = 'PCS', unit_price = 0.005dec, discount = 0dec,
                 vat_code = 'KDV20', vat_rate = 20dec;
             CREATE type::record('sales_order_line', 'sol3') SET sales_order = type::record('sales_order', 'so2'),
                 position = 2, product = type::record('product', 'analysis'), description = 'Half B',
                 qty = 1dec, unit = 'PCS', unit_price = 0.005dec, discount = 0dec,
                 vat_code = 'KDV20', vat_rate = 20dec;
             CREATE type::record('sales_order', 'cancelled') SET company = type::record('company', 'the'),
                 code = 'SIP-2026-0003', partner = type::record('partner', 'customer'), currency = 'TRY',
                 state = 'draft', created_by = type::record('app_user', $by);
             CREATE type::record('sales_order_line', 'cancelled_line') SET
                 sales_order = type::record('sales_order', 'cancelled'), position = 1,
                 product = type::record('product', 'analysis'), description = 'Cancelled', qty = 2dec,
                 unit_price = 10dec, discount = 0dec, vat_code = 'KDV20', vat_rate = 20dec;
             UPDATE type::record('sales_order', 'cancelled') SET state = 'cancelled',
                 cancelled_on = '2026-01-15', version = version + 1;

             CREATE type::record('stock_delivery', 'delivery_before') SET code = 'IRS-2026-0001',
                 sales_order = type::record('sales_order', 'so1'), partner_name = 'Customer',
                 shipped_on = '2026-01-20', by = type::record('app_user', $by);
             CREATE type::record('stock_delivery_line', 'sdl1') SET
                 delivery = type::record('stock_delivery', 'delivery_before'), order_line = 'sol1',
                 position = 1, product = type::record('product', 'analysis'),
                 location = type::record('stock_location', 'shelf'), qty = 6dec, description = 'Analysis';
             CREATE type::record('stock_delivery', 'delivery_later') SET code = 'IRS-2026-0002',
                 sales_order = type::record('sales_order', 'so1'), partner_name = 'Customer',
                 shipped_on = '2026-02-01', by = type::record('app_user', $by);
             CREATE type::record('stock_delivery_line', 'sdl_later') SET
                 delivery = type::record('stock_delivery', 'delivery_later'), order_line = 'sol1',
                 position = 1, product = type::record('product', 'analysis'),
                 location = type::record('stock_location', 'shelf'), qty = 2dec, description = 'Analysis';
             CREATE type::record('stock_delivery', 'delivery_halves') SET code = 'IRS-2026-0003',
                 sales_order = type::record('sales_order', 'so2'), partner_name = 'Customer',
                 shipped_on = '2026-01-21', by = type::record('app_user', $by);
             CREATE type::record('stock_delivery_line', 'sdl2') SET
                 delivery = type::record('stock_delivery', 'delivery_halves'), order_line = 'sol2',
                 position = 1, product = type::record('product', 'analysis'),
                 location = type::record('stock_location', 'shelf'), qty = 1dec, description = 'Half A';
             CREATE type::record('stock_delivery_line', 'sdl3') SET
                 delivery = type::record('stock_delivery', 'delivery_halves'), order_line = 'sol3',
                 position = 2, product = type::record('product', 'analysis'),
                 location = type::record('stock_location', 'shelf'), qty = 1dec, description = 'Half B';

             CREATE type::record('invoice', 'inv_before') SET company = type::record('company', 'the'),
                 state = 'draft', number = 'EAR2026000000001', profile = 'earsiv',
                 partner = type::record('partner', 'customer'), sales_order = type::record('sales_order', 'so1'),
                 currency = 'TRY', base_currency = 'TRY', places = 2, written_on = '2026-01-25',
                 due_on = '2026-01-25', customer_name = 'Customer', created_by = type::record('app_user', $by);
             CREATE type::record('invoice_line', 'il_before') SET invoice = type::record('invoice', 'inv_before'),
                 position = 1, order_line = type::record('sales_order_line', 'sol1'),
                 product = type::record('product', 'analysis'), description = 'Analysis', qty = 2dec,
                 unit = 'PCS', unit_price = 100dec, discount = 10dec, vat_code = 'KDV20', vat_rate = 20dec;
             CREATE type::record('invoice', 'inv_legacy') SET company = type::record('company', 'the'),
                 state = 'draft', number = 'EAR2026000000002', profile = 'earsiv',
                 partner = type::record('partner', 'customer'), sales_order = type::record('sales_order', 'so1'),
                 currency = 'TRY', base_currency = 'TRY', places = 2, written_on = '2026-01-25',
                 due_on = '2026-01-25', customer_name = 'Customer', created_by = type::record('app_user', $by);
             CREATE type::record('invoice_line', 'il_legacy') SET invoice = type::record('invoice', 'inv_legacy'),
                 position = 1, product = type::record('product', 'analysis'), description = 'Analysis', qty = 1dec,
                 unit = 'PCS', unit_price = 100dec, discount = 10dec, vat_code = 'KDV20', vat_rate = 20dec;
             CREATE type::record('invoice', 'inv_later') SET company = type::record('company', 'the'),
                 state = 'draft', number = 'EAR2026000000003', profile = 'earsiv',
                 partner = type::record('partner', 'customer'), sales_order = type::record('sales_order', 'so1'),
                 currency = 'TRY', base_currency = 'TRY', places = 2, written_on = '2026-02-01',
                 due_on = '2026-02-01', customer_name = 'Customer', created_by = type::record('app_user', $by);
             CREATE type::record('invoice_line', 'il_later') SET invoice = type::record('invoice', 'inv_later'),
                 position = 1, order_line = type::record('sales_order_line', 'sol1'),
                 product = type::record('product', 'analysis'), description = 'Analysis', qty = 1dec,
                 unit = 'PCS', unit_price = 100dec, discount = 10dec, vat_code = 'KDV20', vat_rate = 20dec;
             UPDATE type::record('invoice', 'inv_before') SET state = 'issued', issued_on = '2026-01-25', version = version + 1;
             UPDATE type::record('invoice', 'inv_legacy') SET state = 'issued', issued_on = '2026-01-25', version = version + 1;
             UPDATE type::record('invoice', 'inv_later') SET state = 'issued', issued_on = '2026-02-01', version = version + 1;

             CREATE type::record('invoice_return', 'return_before') SET invoice = type::record('invoice', 'inv_before'),
                 partner = type::record('partner', 'customer'), kind = 'return_form', number = 'RET-1',
                 document_on = '2026-01-26', created_by = type::record('app_user', $by);
             CREATE type::record('invoice_return_line', 'return_line_before') SET
                 document = type::record('invoice_return', 'return_before'), invoice = type::record('invoice', 'inv_before'),
                 line = type::record('invoice_line', 'il_before'), qty = 1dec;
             CREATE type::record('invoice_note', 'credit_before') SET invoice = type::record('invoice', 'inv_before'),
                 partner = type::record('partner', 'customer'), direction = 'credit', number = 'EAR2026000000010',
                 company = type::record('company', 'the'), profile = 'earsiv', issued_on = '2026-01-27',
                 created_by = type::record('app_user', $by);
             CREATE type::record('invoice_note_line', 'credit_line_before') SET
                 document = type::record('invoice_note', 'credit_before'), invoice = type::record('invoice', 'inv_before'),
                 line = type::record('invoice_line', 'il_before'), net = 5dec;
             CREATE type::record('invoice_note', 'credit_later') SET invoice = type::record('invoice', 'inv_before'),
                 partner = type::record('partner', 'customer'), direction = 'credit', number = 'EAR2026000000011',
                 company = type::record('company', 'the'), profile = 'earsiv', issued_on = '2026-02-01',
                 created_by = type::record('app_user', $by);
             CREATE type::record('invoice_note_line', 'credit_line_later') SET
                 document = type::record('invoice_note', 'credit_later'), invoice = type::record('invoice', 'inv_before'),
                 line = type::record('invoice_line', 'il_before'), net = 50dec;",
        )
        .bind(("by", ctx.actor().to_string()))
        .await?
        .check()?;

    let sources = xlarge_module_sales::accrued::orders(
        &ctx,
        &["so1".into(), "so2".into(), "cancelled".into()],
        "2026-01-31",
    )
    .await?;
    assert_eq!(sources.len(), 3);
    assert_eq!(
        sources[0].lines[0].fulfilled,
        rust_decimal::Decimal::from(6)
    );
    assert_eq!(sources[0].lines[0].invoiced, rust_decimal::Decimal::from(3));
    assert_eq!(sources[0].lines[0].returned, rust_decimal::Decimal::ONE);
    assert_eq!(sources[0].lines[0].credited, rust_decimal::Decimal::from(5));

    let preview = crate::accrued::sales(
        &ctx,
        &["so1".into(), "so2".into(), "cancelled".into()],
        "2026-01-31",
    )
    .await?;
    assert_eq!(preview.orders.len(), 2);
    assert_eq!(preview.orders[0].code, "SIP-2026-0001");
    assert_eq!(preview.orders[0].lines.len(), 1);
    let line = &preview.orders[0].lines[0];
    assert_eq!(line.quantity, rust_decimal::Decimal::from(2));
    assert_eq!(line.unit_price_minor, 9000);
    // 6 delivered - 3 invoiced - 1 returned = 2; 2 * 90 TL - 5 TL credit.
    assert_eq!(line.amount_minor, 17500);
    assert_eq!(preview.orders[0].total_minor, 17500);
    assert_eq!(preview.orders[1].code, "SIP-2026-0002");
    let halves: Vec<i64> = preview.orders[1]
        .lines
        .iter()
        .map(|line| line.amount_minor)
        .collect();
    assert_eq!(halves, vec![1, 1]);
    assert_eq!(preview.orders[1].total_minor, 2);
    assert_eq!(preview.total_minor, 17502);

    handle
        .conn()
        .query(
            "CREATE type::record('invoice', 'inv_after_preview') SET company = type::record('company', 'the'),
                 state = 'draft', number = 'EAR2026000000005', profile = 'earsiv',
                 partner = type::record('partner', 'customer'), sales_order = type::record('sales_order', 'so1'),
                 currency = 'TRY', base_currency = 'TRY', places = 2, written_on = '2026-01-30',
                 due_on = '2026-01-30', customer_name = 'Customer', created_by = type::record('app_user', $by);
             CREATE type::record('invoice_line', 'il_after_preview') SET
                 invoice = type::record('invoice', 'inv_after_preview'), position = 1,
                 order_line = type::record('sales_order_line', 'sol1'),
                 product = type::record('product', 'analysis'), description = 'Analysis', qty = 1dec,
                 unit = 'PCS', unit_price = 100dec, discount = 10dec, vat_code = 'KDV20', vat_rate = 20dec;
             UPDATE type::record('invoice', 'inv_after_preview') SET state = 'issued',
                 issued_on = '2026-01-30', version = version + 1;",
        )
        .bind(("by", ctx.actor().to_string()))
        .await?
        .check()?;
    let selected = ["so1".into(), "so2".into(), "cancelled".into()];
    let error =
        crate::accrued::post_sales(&ctx, &selected, "2026-01-31", preview.clone(), "general")
            .await
            .expect_err("the invoice after preview makes it stale");
    assert_eq!(error.code, "accounting.accrual_preview_stale");
    let refreshed = crate::accrued::sales(&ctx, &selected, "2026-01-31").await?;
    assert_eq!(refreshed.orders[0].lines[0].amount_minor, 8500);
    assert_eq!(refreshed.total_minor, 8502);
    let posted =
        crate::accrued::post_sales(&ctx, &selected, "2026-01-31", refreshed.clone(), "general")
            .await?;
    let retry =
        crate::accrued::post_sales(&ctx, &selected, "2026-01-31", refreshed, "general").await?;
    assert_eq!(retry, posted);
    let mut response = handle
        .conn()
        .query(
            "SELECT VALUE amount_minor FROM accrual_line WHERE line = 'sol1';
             SELECT count() AS n FROM journal_entry WHERE document = $document GROUP ALL;",
        )
        .bind(("document", format!("accrual:{}", posted.id)))
        .await?;
    let amount: Option<i64> = response.take(0)?;
    assert_eq!(amount, Some(8500));
    let counted: Option<serde_json::Value> = response.take(1)?;
    assert_eq!(counted.and_then(|row| row["n"].as_u64()), Some(4));

    handle
        .conn()
        .query(
            "CREATE type::record('sales_order', 'ambiguous') SET company = type::record('company', 'the'),
                 code = 'SIP-2026-0004', partner = type::record('partner', 'customer'), currency = 'TRY',
                 state = 'confirmed', confirmed_on = '2026-01-10', created_by = type::record('app_user', $by);
             CREATE type::record('sales_order_line', 'ambiguous1') SET
                 sales_order = type::record('sales_order', 'ambiguous'), position = 1,
                 product = type::record('product', 'analysis'), description = 'Same', qty = 2dec,
                 unit_price = 10dec, discount = 0dec, vat_code = 'KDV20', vat_rate = 20dec;
             CREATE type::record('sales_order_line', 'ambiguous2') SET
                 sales_order = type::record('sales_order', 'ambiguous'), position = 2,
                 product = type::record('product', 'analysis'), description = 'Same', qty = 2dec,
                 unit_price = 10dec, discount = 0dec, vat_code = 'KDV20', vat_rate = 20dec;
             CREATE type::record('invoice', 'inv_ambiguous') SET company = type::record('company', 'the'),
                 state = 'draft', number = 'EAR2026000000004', profile = 'earsiv',
                 partner = type::record('partner', 'customer'), sales_order = type::record('sales_order', 'ambiguous'),
                 currency = 'TRY', base_currency = 'TRY', places = 2, written_on = '2026-01-25',
                 due_on = '2026-01-25', customer_name = 'Customer', created_by = type::record('app_user', $by);
             CREATE type::record('invoice_line', 'il_ambiguous') SET
                 invoice = type::record('invoice', 'inv_ambiguous'), position = 1,
                 product = type::record('product', 'analysis'), description = 'Same', qty = 1dec,
                 unit_price = 10dec, discount = 0dec, vat_code = 'KDV20', vat_rate = 20dec;
             UPDATE type::record('invoice', 'inv_ambiguous') SET state = 'issued',
                 issued_on = '2026-01-25', version = version + 1;",
        )
        .bind(("by", ctx.actor().to_string()))
        .await?
        .check()?;
    let error = crate::accrued::sales(&ctx, &["ambiguous".into()], "2026-01-31")
        .await
        .expect_err("an ambiguous legacy line is refused");
    assert_eq!(error.code, "sales.accrual_legacy_line_ambiguous");
    Ok(())
}

#[tokio::test]
async fn purchase_preview_uses_receipts_bills_and_returns_at_the_cutoff() -> Result<()> {
    let ctx = context().await;
    let handle = ctx.handle();
    handle
        .conn()
        .query(
            "CREATE type::record('partner', 'supplier') SET code = 'SUP', name = 'Supplier', kind = 'supplier';
             CREATE type::record('product', 'material') SET sku = 'MATERIAL', name = 'Material',
                 unit = (SELECT VALUE id FROM uom WHERE code = 'PCS' LIMIT 1)[0];
             CREATE type::record('purchase_order', 'po1') SET company = type::record('company', 'the'),
                 code = 'SAS-2026-0001', partner = type::record('partner', 'supplier'), currency = 'TRY',
                 state = 'approved', created_by = type::record('app_user', $by);
             CREATE type::record('purchase_order_line', 'pol1') SET
                 purchase_order = type::record('purchase_order', 'po1'), position = 1,
                 product = type::record('product', 'material'), description = 'Material', qty = 10dec,
                 unit = 'PCS', unit_price = 50dec, discount = 20dec, vat_code = 'KDV20', vat_rate = 20dec;
             CREATE type::record('purchase_receipt', 'receipt1') SET
                 order_line = type::record('purchase_order_line', 'pol1'), qty = 2dec, place = 'SHELF',
                 received_on = '2026-01-15', value = 80dec, by = type::record('app_user', $by);
             CREATE type::record('purchase_receipt', 'receipt2') SET
                 order_line = type::record('purchase_order_line', 'pol1'), qty = 3dec, place = 'SHELF',
                 received_on = '2026-01-20', value = 120dec, by = type::record('app_user', $by);
             CREATE type::record('purchase_receipt', 'receipt3') SET
                 order_line = type::record('purchase_order_line', 'pol1'), qty = 2dec, place = 'SHELF',
                 received_on = '2026-02-01', value = 80dec, by = type::record('app_user', $by);
             CREATE type::record('purchase_invoice', 'bill_before') SET
                 company = type::record('company', 'the'), purchase_order = type::record('purchase_order', 'po1'),
                 partner = type::record('partner', 'supplier'), number = 'BILL-1', day = '2026-01-25',
                 currency = 'TRY', net = 80dec, vat = 16dec, net_base = 80dec, vat_base = 16dec,
                 received = 80dec, by = type::record('app_user', $by);
             CREATE purchase_invoice_receipt SET invoice = type::record('purchase_invoice', 'bill_before'),
                 receipt = type::record('purchase_receipt', 'receipt1');
             CREATE type::record('purchase_invoice', 'bill_later') SET
                 company = type::record('company', 'the'), purchase_order = type::record('purchase_order', 'po1'),
                 partner = type::record('partner', 'supplier'), number = 'BILL-2', day = '2026-02-01',
                 currency = 'TRY', net = 120dec, vat = 24dec, net_base = 120dec, vat_base = 24dec,
                 received = 120dec, by = type::record('app_user', $by);
             CREATE purchase_invoice_receipt SET invoice = type::record('purchase_invoice', 'bill_later'),
                 receipt = type::record('purchase_receipt', 'receipt2');
             CREATE type::record('purchase_return', 'return1') SET code = 'TIA-2026-0001',
                 receipt = type::record('purchase_receipt', 'receipt2'), qty = 1dec, reason = 'Damaged',
                 supplier_invoice_number = 'BILL-2', supplier_invoice_date = '2026-01-20', value = 40dec,
                 returned_on = '2026-01-28', by = type::record('app_user', $by);

             CREATE type::record('purchase_order', 'po2') SET company = type::record('company', 'the'),
                 code = 'SAS-2026-0002', partner = type::record('partner', 'supplier'), currency = 'TRY',
                 state = 'approved', created_by = type::record('app_user', $by);
             CREATE type::record('purchase_order_line', 'pol2') SET
                 purchase_order = type::record('purchase_order', 'po2'), position = 1,
                 product = type::record('product', 'material'), description = 'Fully billed', qty = 1dec,
                 unit = 'PCS', unit_price = 10dec, discount = 0dec, vat_code = 'KDV20', vat_rate = 20dec;
             CREATE type::record('purchase_receipt', 'receipt_full') SET
                 order_line = type::record('purchase_order_line', 'pol2'), qty = 1dec, place = 'SHELF',
                 received_on = '2026-01-15', value = 10dec, by = type::record('app_user', $by);
             CREATE type::record('purchase_invoice', 'bill_full') SET
                 company = type::record('company', 'the'), purchase_order = type::record('purchase_order', 'po2'),
                 partner = type::record('partner', 'supplier'), number = 'BILL-3', day = '2026-01-25',
                 currency = 'TRY', net = 10dec, vat = 2dec, net_base = 10dec, vat_base = 2dec,
                 received = 10dec, by = type::record('app_user', $by);
             CREATE purchase_invoice_receipt SET invoice = type::record('purchase_invoice', 'bill_full'),
                 receipt = type::record('purchase_receipt', 'receipt_full');
             CREATE type::record('purchase_order', 'po3') SET company = type::record('company', 'the'),
                 code = 'SAS-2026-0003', partner = type::record('partner', 'supplier'), currency = 'TRY',
                 state = 'approved', created_by = type::record('app_user', $by);
             CREATE type::record('purchase_order_line', 'pol3') SET
                 purchase_order = type::record('purchase_order', 'po3'), position = 1,
                 product = type::record('product', 'material'), description = 'Unreceived', qty = 1dec,
                 unit = 'PCS', unit_price = 10dec, discount = 0dec, vat_code = 'KDV20', vat_rate = 20dec;",
        )
        .bind(("by", ctx.actor().to_string()))
        .await?
        .check()?;

    let selected = ["po1".into(), "po2".into(), "po3".into()];
    let sources = xlarge_module_purchase::accrued::orders(&ctx, &selected, "2026-01-31").await?;
    assert_eq!(sources.len(), 3);
    assert_eq!(
        sources[0].lines[0].fulfilled,
        rust_decimal::Decimal::from(5)
    );
    assert_eq!(sources[0].lines[0].invoiced, rust_decimal::Decimal::from(2));
    assert_eq!(sources[0].lines[0].returned, rust_decimal::Decimal::ONE);

    let preview = crate::accrued::purchases(&ctx, &selected, "2026-01-31").await?;
    assert_eq!(preview.orders.len(), 1);
    assert_eq!(preview.orders[0].code, "SAS-2026-0001");
    assert_eq!(preview.orders[0].lines.len(), 1);
    let line = &preview.orders[0].lines[0];
    assert_eq!(line.quantity, rust_decimal::Decimal::from(2));
    assert_eq!(line.unit_price_minor, 4000);
    // 5 received - 2 billed - 1 returned = 2; 2 * 40 TL = 80 TL.
    assert_eq!(line.amount_minor, 8000);
    assert_eq!(preview.total_minor, 8000);

    let later = crate::accrued::purchases(&ctx, &selected, "2026-02-01").await?;
    // The later receipt and bill now both count: 7 - 5 - 1 = 1 at 40 TL.
    assert_eq!(later.total_minor, 4000);

    let posted =
        crate::accrued::post_purchases(&ctx, &selected, "2026-01-31", preview, "purchase").await?;
    let mut response = handle
        .conn()
        .query(
            "SELECT count() AS n FROM journal_entry WHERE document = $document GROUP ALL;
             SELECT VALUE amount_minor FROM accrual_line WHERE line = 'pol1';",
        )
        .bind(("document", format!("accrual:{}", posted.id)))
        .await?;
    let counted: Option<serde_json::Value> = response.take(0)?;
    assert_eq!(counted.and_then(|row| row["n"].as_u64()), Some(4));
    let amount: Option<i64> = response.take(1)?;
    assert_eq!(amount, Some(8000));
    Ok(())
}

/// Stock counts a delivery in the product's unit, and an order is invoiced and
/// accrued in the unit its line was sold in.
#[tokio::test]
async fn a_delivery_counts_in_the_unit_the_line_was_sold_in() -> Result<()> {
    let ctx = context().await;
    crate::accrued_port::wire();
    crate::delivered_port::wire();
    ctx.handle()
        .conn()
        .query(
            "CREATE type::record('partner', 'customer') SET code = 'CUS', name = 'Customer', kind = 'customer';
             CREATE type::record('stock_location', 'shelf') SET code = 'SHELF', name = 'Shelf', kind = 'internal';
             CREATE type::record('product', 'salt') SET sku = 'SALT', name = 'Salt',
                 unit = (SELECT VALUE id FROM uom WHERE code = 'KG' LIMIT 1)[0];
             CREATE type::record('sales_order', 'so1') SET company = type::record('company', 'the'),
                 code = 'SIP-2026-0001', partner = type::record('partner', 'customer'), currency = 'TRY',
                 state = 'confirmed', confirmed_on = '2026-01-10', created_by = type::record('app_user', $by);
             CREATE type::record('sales_order_line', 'sol1') SET sales_order = type::record('sales_order', 'so1'),
                 position = 1, product = type::record('product', 'salt'), description = 'Salt',
                 qty = 2dec, unit = 'TON', unit_price = 1000dec, discount = 0dec,
                 vat_code = 'KDV20', vat_rate = 20dec;
             CREATE type::record('stock_delivery', 'delivery') SET code = 'IRS-2026-0001',
                 sales_order = type::record('sales_order', 'so1'), partner_name = 'Customer',
                 shipped_on = '2026-01-20', by = type::record('app_user', $by);
             CREATE type::record('stock_delivery_line', 'sdl1') SET
                 delivery = type::record('stock_delivery', 'delivery'), order_line = 'sol1',
                 position = 1, product = type::record('product', 'salt'),
                 location = type::record('stock_location', 'shelf'), qty = 500dec, description = 'Salt';",
        )
        .bind(("by", ctx.actor().to_string()))
        .await?
        .check()?;
    let half = rust_decimal::Decimal::new(5, 1);
    let sources = xlarge_module_sales::accrued::orders(&ctx, &["so1".into()], "2026-01-31").await?;
    assert_eq!(sources[0].lines[0].fulfilled, half, "500 KG of 2 TON");
    assert_eq!(xlarge_module_sales::billing::ask(&ctx, "sol1").await?, half);
    Ok(())
}
