use std::collections::HashMap;

use rust_decimal::Decimal;
use xlarge_platform::company::{self, READ_AND, READ_IN};
use xlarge_platform::db::Handle;
use xlarge_platform::error::{AppError, Result};
use xlarge_platform::ids;
use xlarge_platform::page::{Cursor, Listing, Page};
use xlarge_platform::wire::tidy;

use crate::model::{
    Bill, BillChange, BillRow, Centre, LineGone, NewBill, NewByproduct, NewPart, NewStep, Numbered,
    OfProduct,
};

use super::confirming::remember_kit;
use super::work_centres::centre_by_code;
use super::{
    BILL_FIELDS, CENTRE_FIELDS, instruction_file, percent_ok, product_by_sku, share_ok, stale,
};

// ─────────────────────────────── bills ───────────────────────────────

/// Every work centre by id: what a bill's steps name.
pub(super) async fn all_centres(handle: &Handle) -> Result<HashMap<String, Centre>> {
    let (open, companies) = company::bound(handle);
    let mut response = handle
        .company_read()
        .conn()
        .query(format!(
            "SELECT {CENTRE_FIELDS} FROM mfg_centre WHERE {READ_IN}"
        ))
        .bind(("xl_open", open))
        .bind(("xl_companies", companies))
        .await
        .map_err(AppError::from)?;
    let rows: Vec<Centre> = response.take(0).map_err(AppError::from)?;
    Ok(rows
        .into_iter()
        .map(|centre| (centre.id.clone(), centre))
        .collect())
}

/// A bill's steps with their centres' codes and names, as they are now.
async fn named(handle: &Handle, mut rows: Vec<BillRow>) -> Result<Vec<BillRow>> {
    let centres = all_centres(handle).await?;
    for row in &mut rows {
        for step in &mut row.steps {
            if let Some(centre) = centres.get(&step.centre) {
                step.centre_name = centre.name.clone();
                step.centre = centre.code.clone();
            }
            if let Some(alternative) = step.alternative.clone()
                && let Some(centre) = centres.get(&alternative)
            {
                step.alternative = Some(centre.code.clone());
            }
        }
    }
    Ok(rows)
}

pub async fn bill_row(handle: &Handle, id: &str) -> Result<BillRow> {
    let (open, companies) = company::bound(handle);
    let mut response = handle
        .conn()
        .query(format!(
            "SELECT {BILL_FIELDS} FROM type::record('mfg_bill', $id) WHERE {READ_IN}"
        ))
        .bind(("id", id.to_string()))
        .bind(("xl_open", open))
        .bind(("xl_companies", companies))
        .await
        .map_err(AppError::from)?;
    let row: Option<BillRow> = response.take(0).map_err(AppError::from)?;
    let row = row.ok_or_else(|| AppError::not_found("manufacturing.no_such_bill"))?;
    Ok(named(handle, vec![row]).await?.remove(0))
}

pub async fn bill(handle: &Handle, id: &str) -> Result<Bill> {
    let row = bill_row(handle, id).await?;
    Ok(Bill {
        numbered_parts: row
            .parts
            .iter()
            .enumerate()
            .map(|(at, part)| Numbered {
                position: at + 1,
                line: part.clone(),
            })
            .collect(),
        numbered_byproducts: row
            .byproducts
            .iter()
            .enumerate()
            .map(|(at, line)| Numbered {
                position: at + 1,
                line: line.clone(),
            })
            .collect(),
        numbered_steps: row
            .steps
            .iter()
            .enumerate()
            .map(|(at, step)| Numbered {
                position: at + 1,
                line: step.clone(),
            })
            .collect(),
        row,
    })
}

pub async fn bills(handle: &Handle, page: Page) -> Result<Listing<BillRow>> {
    let mut filter: Vec<&'static str> = vec![READ_IN];
    if page.searched().is_some() {
        filter.push("(fn::fold_key(name) CONTAINS fn::fold_key($query) OR fn::fold_key(product.sku) CONTAINS fn::fold_key($query))");
    }
    let listing = xlarge_platform::page::read_editor(
        handle,
        xlarge_platform::page::Source {
            table: "mfg_bill",
            fields: BILL_FIELDS,
            order_by: "name",
            sort_key: xlarge_platform::page::SortKey::Text,
            newest_first: false,
            filter: &filter,
        },
        &page,
        {
            let mut binds = page.query_binds();
            company::extend_binds(handle, &mut binds);
            binds
        },
        |row: &BillRow| Cursor::at(row.name.clone(), row.id.clone()),
    )
    .await?;
    Ok(Listing {
        rows: named(handle, listing.rows).await?,
        next_cursor: listing.next_cursor,
    })
}

/// A bill for a product, active, yielding one a run unless another is said.
pub async fn add_bill(handle: &Handle, input: NewBill) -> Result<BillRow> {
    let company_id = company::write_company(handle, None)?;
    let product = product_by_sku(handle, &input.product, "product").await?;
    if input.yields.is_some_and(|yields| yields <= Decimal::ZERO) {
        return Err(AppError::new("manufacturing.bad_yield").on_field("yields"));
    }
    let kind = bill_kind(input.kind.as_deref())?;
    let id = ids::new_id();
    handle
        .guarded(
            "CREATE type::record('mfg_bill', $id) SET company = type::record('company', $company),
                 product = type::record('product', $product),
                 name = $name, kind = $kind, yields = IF $yields THEN <decimal>$yields ELSE 1dec END;",
        )
        .bind("id", &id)
        .bind("company", &company_id)
        .bind("product", product.id.clone())
        .bind("name", input.name.trim())
        .bind("kind", kind)
        .bind("yields", input.yields.map(|yields| yields.to_string()))
        .run()
        .await?;
    remember_kit(handle, &product.id).await?;
    bill_row(handle, &id).await
}

fn bill_kind(kind: Option<&str>) -> Result<&'static str> {
    match kind.map(str::trim) {
        None | Some("") | Some("normal") => Ok("normal"),
        Some("phantom") => Ok("phantom"),
        Some(_) => Err(AppError::new("manufacturing.bill_kind").on_field("kind")),
    }
}

pub async fn update_bill(handle: &Handle, change: BillChange) -> Result<BillRow> {
    let before = bill_row(handle, &change.id).await?;
    company::write_company(handle, Some(&before.company))?;
    if change.yields.is_some_and(|yields| yields <= Decimal::ZERO) {
        return Err(AppError::new("manufacturing.bad_yield").on_field("yields"));
    }
    let kind = change
        .kind
        .as_deref()
        .map(|word| bill_kind(Some(word)))
        .transpose()?;
    handle
        .guarded(
            "LET $changed = (UPDATE type::record('mfg_bill', $id) SET
                 name = $name ?? name,
                 yields = IF $yields THEN <decimal>$yields ELSE yields END,
                 active = $active ?? active,
                 kind = $kind ?? kind,
                 version = version + 1
             WHERE version = $version RETURN VALUE id);
             IF array::len($changed) = 0 { THROW '{\"code\":\"manufacturing.stale\",\"field\":\"version\"}' };",
        )
        .bind("id", &change.id)
        .bind("version", change.version)
        .bind("name", tidy(change.name))
        .bind("yields", change.yields.map(|yields| yields.to_string()))
        .bind("active", change.active)
        .bind("kind", kind)
        .run()
        .await?;
    let row = bill_row(handle, &change.id).await?;
    remember_kit(handle, &row.product).await?;
    Ok(row)
}

/// A component on a bill: a product of this workspace's other than the one
/// it makes (300).
pub async fn add_part(handle: &Handle, input: NewPart) -> Result<Bill> {
    let before = bill_row(handle, &input.id).await?;
    company::write_company(handle, Some(&before.company))?;
    if input.qty <= Decimal::ZERO {
        return Err(AppError::new("manufacturing.bad_qty").on_field("qty"));
    }
    let scrap_pct = percent_ok(input.scrap_pct, "scrapPct", "manufacturing.bad_scrap_pct")?;
    let product = product_by_sku(handle, &input.product, "product").await?;
    handle
        .guarded(
            "LET $added = (UPDATE type::record('mfg_bill', $id) SET
                 parts += { product: type::record('product', $product), sku: $sku, name: $name,
                            qty: <decimal>$qty, scrap_pct: <decimal>$scrap },
                 version = version + 1
             WHERE version = $version RETURN VALUE id);
             IF array::len($added) = 0 { THROW '{\"code\":\"manufacturing.stale\",\"field\":\"version\"}' };",
        )
        .bind("id", &input.id)
        .bind("version", input.version)
        .bind("product", product.id)
        .bind("sku", product.sku)
        .bind("name", product.name)
        .bind("qty", input.qty.to_string())
        .bind("scrap", scrap_pct.to_string())
        .run()
        .await?;
    let shown = bill(handle, &input.id).await?;
    remember_kit(handle, &shown.row.product).await?;
    Ok(shown)
}

/// A by-product on a bill: a product of this workspace's other than the one
/// the bill makes, so many a run, taking a percentage of the order's cost.
pub async fn add_byproduct(handle: &Handle, input: NewByproduct) -> Result<Bill> {
    if input.qty <= Decimal::ZERO {
        return Err(AppError::new("manufacturing.bad_qty").on_field("qty"));
    }
    let share = share_ok(input.share)?;
    let row = bill_row(handle, &input.id).await?;
    company::write_company(handle, Some(&row.company))?;
    if row.version != input.version {
        return Err(stale(&input.id));
    }
    let sum: Decimal = row.byproducts.iter().map(|line| line.share).sum();
    if sum + share > Decimal::from(100) {
        return Err(AppError::new("manufacturing.shares_over").on_field("share"));
    }
    let product = product_by_sku(handle, &input.product, "product").await?;
    handle
        .guarded(
            "LET $added = (UPDATE type::record('mfg_bill', $id) SET
                 byproducts += { product: type::record('product', $product), sku: $sku, name: $name,
                                 qty: <decimal>$qty, share: <decimal>$share },
                 version = version + 1
             WHERE version = $version RETURN VALUE id);
             IF array::len($added) = 0 { THROW '{\"code\":\"manufacturing.stale\",\"field\":\"version\"}' };",
        )
        .bind("id", &input.id)
        .bind("version", input.version)
        .bind("product", product.id)
        .bind("sku", product.sku)
        .bind("name", product.name)
        .bind("qty", input.qty.to_string())
        .bind("share", share.to_string())
        .run()
        .await?;
    bill(handle, &input.id).await
}

/// An operation on a bill, at a work centre of this workspace's (299).
pub async fn add_step(handle: &Handle, input: NewStep) -> Result<Bill> {
    let before = bill_row(handle, &input.id).await?;
    company::write_company(handle, Some(&before.company))?;
    if input.minutes < Decimal::ZERO {
        return Err(AppError::new("manufacturing.bad_minutes").on_field("minutes"));
    }
    let instruction = instruction_file(handle, input.instruction).await?;
    let centre = centre_by_code(handle, &input.centre).await?;
    let depends_on = tidy(input.depends_on);
    let alternative = match tidy(input.alternative) {
        Some(code) => Some(centre_by_code(handle, &code).await?),
        None => None,
    };
    handle
        .guarded(
            "LET $added = (UPDATE type::record('mfg_bill', $id) SET
                 steps += { name: $name, centre: type::record('mfg_centre', $centre),
                            minutes: <decimal>$minutes, instruction: $instruction ?? NONE,
                            depends_on: $depends ?? NONE,
                            alternative: $alternative ?? NONE },
                 version = version + 1
             WHERE version = $version RETURN VALUE id);
             IF array::len($added) = 0 { THROW '{\"code\":\"manufacturing.stale\",\"field\":\"version\"}' };",
        )
        .bind("id", &input.id)
        .bind("version", input.version)
        .bind("name", input.name.trim())
        .bind("centre", centre)
        .bind("minutes", input.minutes.to_string())
        .bind("instruction", instruction)
        .bind("depends", depends_on)
        .bind("alternative", alternative)
        .run()
        .await?;
    bill(handle, &input.id).await
}

/// A component or an operation taken off a bill.
pub async fn remove_line(handle: &Handle, input: LineGone, field: &'static str) -> Result<Bill> {
    let row = bill_row(handle, &input.id).await?;
    company::write_company(handle, Some(&row.company))?;
    let count = match field {
        "parts" => row.parts.len(),
        "byproducts" => row.byproducts.len(),
        _ => row.steps.len(),
    };
    let at = usize::try_from(input.position).unwrap_or(0);
    if at == 0 || at > count {
        return Err(AppError::not_found("manufacturing.no_such_line").on_field("position"));
    }
    handle
        .guarded(
            "LET $gone = (UPDATE type::record('mfg_bill', $id) SET
                 parts = IF $field = 'parts' THEN array::remove(parts, $at) ELSE parts END,
                 byproducts = IF $field = 'byproducts' THEN array::remove(byproducts, $at) ELSE byproducts END,
                 steps = IF $field = 'steps' THEN array::remove(steps, $at) ELSE steps END,
                 version = version + 1
             WHERE version = $version RETURN VALUE id);
             IF array::len($gone) = 0 { THROW '{\"code\":\"manufacturing.stale\",\"field\":\"version\"}' };",
        )
        .bind("id", &input.id)
        .bind("version", input.version)
        .bind("at", at - 1)
        .bind("field", field)
        .run()
        .await?;
    let shown = bill(handle, &input.id).await?;
    if field == "parts" {
        remember_kit(handle, &shown.row.product).await?;
    }
    Ok(shown)
}

/// The bills that make a product and the ones that use it, by its id.
pub async fn of_product(handle: &Handle, product: &str) -> Result<OfProduct> {
    let (open, companies) = company::bound(handle);
    let mut response = handle
        .conn()
        .query(format!(
            "SELECT {BILL_FIELDS} FROM mfg_bill WHERE product = type::record('product', $id) {READ_AND};
             SELECT {BILL_FIELDS} FROM mfg_bill WHERE type::record('product', $id) IN parts.*.product {READ_AND};"
        ))
        .bind(("id", product.to_string()))
        .bind(("xl_open", open))
        .bind(("xl_companies", companies))
        .await
        .map_err(AppError::from)?;
    let makes: Vec<BillRow> = named(handle, response.take(0).map_err(AppError::from)?).await?;
    let uses: Vec<BillRow> = named(handle, response.take(1).map_err(AppError::from)?).await?;
    Ok(OfProduct {
        any: !makes.is_empty() || !uses.is_empty(),
        makes,
        uses,
    })
}
