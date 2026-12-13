use super::*;

/// A draft from a confirmed sales order, once: its customer, currency, note and
/// lines as they were confirmed (391).
pub async fn from_order(ctx: &Ctx, order: &str) -> Result<Invoice> {
    let handle = ctx.handle();
    let found = xlarge_module_sales::published::order_to_invoice(handle, order)
        .await?
        .ok_or_else(|| AppError::not_found("invoice.no_such_order").on_field("order"))?;
    if found.state != "confirmed" {
        return Err(AppError::new("invoice.order_not_confirmed").on_field("order"));
    }
    let mut existing = handle
        .conn()
        .query("SELECT VALUE id FROM type::record('invoice_of_order', $order)")
        .bind(("order", found.id.clone()))
        .await
        .map_err(AppError::from)?;
    let there: Vec<serde_json::Value> = existing.take(0).map_err(AppError::from)?;
    if !there.is_empty() {
        return Err(AppError::conflict("invoice.order_has_an_invoice").on_field("order"));
    }
    if found.lines.is_empty() {
        return Err(AppError::new("invoice.nothing_due").on_field("order"));
    }
    let customer = customer_named(handle, &found.partner).await?;
    let base = base_of(ctx).await?;
    let id = write(
        ctx,
        &customer,
        &found.currency,
        &base,
        0,
        found.note.clone(),
        Drafted::FromOrder(&found.id, &found.salesperson, &found.company),
    )
    .await?;
    let mut lines = Vec::new();
    for (at, line) in found.lines.iter().enumerate() {
        let (set_tag, tag) = tag_copied(handle, &line.vat_code).await?;
        let (set_formula, formula) = formula_column(
            xlarge_module_tax::published::by_code(handle, &line.vat_code)
                .await?
                .and_then(|rate| rate.formula),
        );
        lines.push(serde_json::json!({
            "position": at + 1, "order_line": line.id,
            "product": line.product, "description": line.description,
            "qty": line.qty.to_string(), "unit": line.unit,
            "unit_price": line.unit_price.to_string(), "discount": line.discount.to_string(),
            "vat_code": line.vat_code, "vat_rate": line.vat_rate.to_string(),
            "loyalty_discount": line.loyalty_discount,
            "set_tag": set_tag, "declaration_tag": tag,
            "set_formula": set_formula, "vat_formula": formula,
        }));
    }
    handle
        .guarded(
            "FOR $line IN $lines {
                 CREATE invoice_line SET invoice = type::record('invoice', $id),
                     position = $line.position,
                     order_line = type::record('sales_order_line', $line.order_line),
                     product = IF ($line.product ?? NONE) = NONE THEN NONE
                               ELSE type::record('product', $line.product) END,
                     description = $line.description, qty = type::decimal($line.qty),
                     unit = $line.unit ?? NONE, unit_price = type::decimal($line.unit_price),
                     discount = type::decimal($line.discount), vat_code = $line.vat_code,
                     vat_rate = type::decimal($line.vat_rate),
                     loyalty_discount = $line.loyalty_discount,
                     withholding_code = NONE, withholding_fraction = NONE,
                     declaration_tag = IF $line.set_tag THEN $line.declaration_tag ELSE NONE END,
                     vat_formula = IF $line.set_formula THEN $line.vat_formula ELSE NONE END;
             };",
        )
        .bind("id", id.clone())
        .bind("lines", lines)
        .run()
        .await?;
    let drafted = get(handle, &id).await?;
    crate::fiscal::apply_draft(handle, &drafted).await?;
    crate::down::deduct_down_payments(ctx, &id, &found.id).await?;
    get(handle, &id).await
}

/// A confirmed order a draft may be written from: its number and customer.
#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OrderToInvoice {
    pub id: String,
    pub label: String,
}

/// The confirmed sales orders without an invoice yet, newest first: what the
/// "invoice a sales order" picker offers.
pub async fn orders_to_invoice(handle: &Handle, page: &Page) -> Result<Listing<OrderToInvoice>> {
    let confirmed = xlarge_module_sales::published::confirmed_orders_named(handle).await?;
    let mut response = handle
        .conn()
        .query("SELECT VALUE record::id(id) FROM invoice_of_order")
        .await
        .map_err(AppError::from)?;
    let invoiced: Vec<String> = response.take(0).map_err(AppError::from)?;
    let wanted = page.searched().map(xlarge_platform::import::fold);
    Ok(Listing {
        rows: confirmed
            .into_iter()
            .filter(|order| !invoiced.contains(&order.id))
            .map(|order| OrderToInvoice {
                label: format!("{} · {}", order.code, order.partner_name),
                id: order.id,
            })
            .filter(|order| {
                wanted.as_deref().is_none_or(|wanted| {
                    xlarge_platform::import::fold(&order.label).contains(wanted)
                })
            })
            .collect(),
        next_cursor: None,
    })
}

pub(super) fn stale(found: &InvoiceRow, version: i64) -> Result<()> {
    if found.version != version {
        return Err(AppError::conflict("invoice.stale").on_field("version"));
    }
    Ok(())
}

/// The supplier a return invoice goes to, taken as they are today.
async fn supplier_named(handle: &Handle, id: &str) -> Result<Customer> {
    match xlarge_module_partners::published::kind_of(handle, id)
        .await?
        .as_deref()
    {
        Some("supplier") | Some("both") => {}
        Some(_) => return Err(AppError::new("invoice.not_a_supplier").on_field("partner")),
        None => return Err(AppError::not_found("invoice.no_such_partner").on_field("partner")),
    }
    let fiscal = xlarge_module_partners::published::fiscal_of(handle, id)
        .await?
        .ok_or_else(|| AppError::not_found("invoice.no_such_partner").on_field("partner"))?;
    let own = crate::identity::partner_fiscal(handle, id).await?;
    Ok(Customer {
        id: fiscal.id,
        name: fiscal.name,
        tax_number: fiscal.tax_number,
        tax_office: own.tax_office,
        address: fiscal.address,
        city: fiscal.city,
        country: own.country,
        e_invoice: own.e_invoice,
    })
}

/// Goods sent back to a supplier, as the invoice their returner issues (spec
/// 025): a draft of type IADE to the supplier, naming the supplier's own
/// invoice, its lines the purchase's — VAT and amounts as bought, prorated by
/// the quantity — written and sealed in one transaction. Issued like any
/// invoice, from its own screen.
pub(crate) async fn write_return(
    ctx: &Ctx,
    input: crate::published::ReturnToSupplier,
) -> Result<String> {
    let handle = ctx.handle();
    let supplier = supplier_named(handle, &input.partner).await?;
    let base = base_of(ctx).await?;
    let currency = currency_named(handle, Some(&input.currency), &base).await?;
    let number = tidy(Some(input.refers_to_number)).ok_or_else(|| {
        AppError::new("invoice.return_names_an_invoice").on_field("refersToNumber")
    })?;
    let day = chrono::NaiveDate::parse_from_str(input.refers_to_date.trim(), "%Y-%m-%d")
        .map_err(|_| AppError::new("invoice.bad_day").on_field("refersToDate"))?
        .to_string();
    if input.lines.is_empty() {
        return Err(AppError::new("invoice.empty").on_field("lines"));
    }
    let mut lines = Vec::new();
    for (at, line) in input.lines.iter().enumerate() {
        if line.qty <= Decimal::ZERO {
            return Err(AppError::new("invoice.quantity_must_be_positive").on_field("qty"));
        }
        let product = xlarge_module_products::published::by_sku(handle, &line.sku)
            .await?
            .ok_or_else(|| AppError::not_found("invoice.no_such_product").on_field("product"))?;
        let (set_tag, tag) = tag_copied(handle, &line.vat_code).await?;
        let (set_formula, formula) = formula_column(
            xlarge_module_tax::published::by_code(handle, &line.vat_code)
                .await?
                .and_then(|rate| rate.formula),
        );
        lines.push(serde_json::json!({
            "position": at + 1,
            "product": product.id,
            "description": line.description,
            "qty": line.qty.to_string(),
            "unit": line.unit,
            "unit_price": line.unit_price.to_string(),
            "vat_code": line.vat_code,
            "vat_rate": line.vat_rate.to_string(),
            "set_tag": set_tag,
            "declaration_tag": tag,
            "set_formula": set_formula,
            "vat_formula": formula,
        }));
    }
    let id = write(
        ctx,
        &supplier,
        &currency,
        &base,
        0,
        tidy(input.note),
        Drafted::Return(&number, &day),
    )
    .await?;
    let (open, companies) = company::bound(handle);
    handle
        .guarded(format!(
            "FOR $line IN $lines {{
                 CREATE invoice_line SET invoice = type::record('invoice', $id),
                     position = $line.position, product = type::record('product', $line.product),
                     description = $line.description, qty = <decimal> $line.qty,
                     unit = $line.unit ?? NONE, unit_price = <decimal> $line.unit_price,
                     vat_code = $line.vat_code, vat_rate = <decimal> $line.vat_rate,
                     withholding_code = NONE, withholding_fraction = NONE,
                     declaration_tag = IF $line.set_tag THEN $line.declaration_tag ELSE NONE END,
                     vat_formula = IF $line.set_formula THEN $line.vat_formula ELSE NONE END;
             }};
             UPDATE type::record('invoice', $id) SET sealed = true, version = version + 1
             WHERE {READ_IN};",
        ))
        .bind("id", id.clone())
        .bind("xl_open", open)
        .bind("xl_companies", companies)
        .bind("lines", lines)
        .run()
        .await?;
    Ok(id)
}

/// A return to a supplier is the purchase's (spec 025): its supplier, its
/// currency and its lines are never typed or changed, and it is not thrown
/// away.
pub(super) fn sale_only(found: &InvoiceRow) -> Result<()> {
    if found.kind == "return" {
        return Err(AppError::new("invoice.return_from_the_purchase").on_field("lines"));
    }
    Ok(())
}
