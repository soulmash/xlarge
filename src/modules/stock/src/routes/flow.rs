//! A warehouse's receipt and delivery steps, and the places those steps need.

use xlarge_platform::company;
use xlarge_platform::db::Handle;
use xlarge_platform::error::{AppError, Result};

use super::rules::rule_rows;
use super::{Rule, delivery_rules, receipt_rules};
use crate::model::NewLocation;
use crate::warehouses::{self, Warehouse};

/// Set how many steps this warehouse's receipt and delivery take, and replace
/// the routes those steps build. The places a step needs are opened here, and
/// only those: a one-step warehouse keeps the places it was sown with.
pub async fn set_flow(
    handle: &Handle,
    code: &str,
    receipt_steps: i64,
    delivery_steps: i64,
    quality_on_receipt: bool,
) -> Result<Warehouse> {
    let code = code.trim();
    if code.is_empty() {
        return Err(AppError::new("field.required").on_field("code"));
    }
    if !matches!(receipt_steps, 1 | 2) {
        return Err(AppError::new("stock.warehouse_steps").on_field("receiptSteps"));
    }
    if !matches!(delivery_steps, 1..=3) {
        return Err(AppError::new("stock.warehouse_steps").on_field("deliverySteps"));
    }
    let warehouse = warehouses::by_code(handle, code)
        .await?
        .ok_or_else(|| AppError::not_found("stock.no_such_warehouse").on_field("code"))?;
    let stock = ensure_place(handle, code, &warehouse.id, "stock").await?;
    let supplier = ensure_place(handle, code, &warehouse.id, "supplier").await?;
    let customer = ensure_place(handle, code, &warehouse.id, "customer").await?;
    let input = if receipt_steps >= 2 {
        ensure_place(handle, code, &warehouse.id, "input").await?
    } else {
        String::new()
    };
    let quality = if receipt_steps >= 2 && quality_on_receipt {
        ensure_place(handle, code, &warehouse.id, "quality").await?
    } else {
        String::new()
    };
    let out = if delivery_steps >= 2 {
        ensure_place(handle, code, &warehouse.id, "out").await?
    } else {
        String::new()
    };
    let pack = if delivery_steps >= 3 {
        ensure_place(handle, code, &warehouse.id, "pack").await?
    } else {
        String::new()
    };
    let delivery = delivery_rules(delivery_steps, &stock, &pack, &out, &customer);
    let receipt = receipt_rules(
        receipt_steps,
        quality_on_receipt,
        &supplier,
        &input,
        &quality,
        &stock,
    );
    install(
        handle,
        &warehouse,
        receipt_steps,
        delivery_steps,
        quality_on_receipt,
        &delivery,
        &receipt,
    )
    .await?;
    warehouses::by_code(handle, code)
        .await?
        .ok_or_else(|| AppError::internal("stock.warehouse_not_created"))
}

fn candidates(warehouse: &str, role: &str) -> Vec<String> {
    match role {
        "stock" if warehouse == "ANA" => vec!["STOCK".to_string(), "ANA-STOCK".to_string()],
        "stock" => vec![format!("{warehouse}-STOCK")],
        "supplier" => vec!["SUPPLIER".to_string(), format!("{warehouse}-SUPPLIER")],
        "customer" => vec!["CUSTOMER".to_string(), format!("{warehouse}-CUSTOMER")],
        "production" => vec!["PRODUCTION".to_string(), format!("{warehouse}-PRODUCTION")],
        "input" => vec![format!("{warehouse}-INPUT")],
        "quality" => vec![format!("{warehouse}-QUALITY")],
        "pack" => vec![format!("{warehouse}-PACK")],
        "out" => vec![format!("{warehouse}-OUT")],
        _ => vec![format!("{warehouse}-{role}")],
    }
}

fn place_kind(role: &str) -> &'static str {
    match role {
        "supplier" => "supplier",
        "customer" => "customer",
        "production" => "production",
        _ => "internal",
    }
}

fn place_name(role: &str) -> &'static str {
    match role {
        "stock" => "Stock",
        "supplier" => "Suppliers",
        "customer" => "Customers",
        "production" => "Production",
        "input" => "Input",
        "quality" => "Quality",
        "pack" => "Packing",
        "out" => "Output",
        _ => "Place",
    }
}

async fn ensure_place(
    handle: &Handle,
    warehouse: &str,
    warehouse_id: &str,
    role: &str,
) -> Result<String> {
    for code in candidates(warehouse, role) {
        if place_exists(handle, &code).await? {
            return Ok(code);
        }
    }
    let code = candidates(warehouse, role)
        .into_iter()
        .next_back()
        .unwrap_or_else(|| format!("{warehouse}-{role}"));
    crate::actions::add_location_in(
        handle,
        NewLocation {
            code: code.clone(),
            name: place_name(role).to_string(),
            kind: place_kind(role).to_string(),
            issues_to_work: false,
            parent: None,
        },
        warehouse_id,
    )
    .await?;
    Ok(code)
}

async fn place_exists(handle: &Handle, code: &str) -> Result<bool> {
    let mut response = handle
        .conn()
        .query("SELECT VALUE code FROM stock_location WHERE code = $code LIMIT 1")
        .bind(("code", code.to_string()))
        .await
        .map_err(AppError::from)?;
    let rows: Vec<String> = response.take(0).map_err(AppError::from)?;
    Ok(!rows.is_empty())
}

async fn install(
    handle: &Handle,
    warehouse: &Warehouse,
    receipt_steps: i64,
    delivery_steps: i64,
    quality: bool,
    delivery: &[Rule],
    receipt: &[Rule],
) -> Result<()> {
    let _writer = company::write_company(handle, None)?;
    handle
        .guarded(
            "UPDATE stock_warehouse SET
                 receipt_steps = $receipt, delivery_steps = $delivery,
                 quality_on_receipt = $quality
             WHERE id = type::record('stock_warehouse', $wh);
             DELETE stock_rule WHERE route.warehouse = type::record('stock_warehouse', $wh);
             DELETE stock_route WHERE warehouse = type::record('stock_warehouse', $wh);
             CREATE stock_route SET
                 warehouse = type::record('stock_warehouse', $wh),
                 code = 'DELIVERY', name = 'Delivery', sequence = 1;
             CREATE stock_route SET
                 warehouse = type::record('stock_warehouse', $wh),
                 code = 'RECEIPT', name = 'Receipt', sequence = 2;
             LET $delivery_route = (SELECT VALUE id FROM stock_route
                 WHERE warehouse = type::record('stock_warehouse', $wh) AND code = 'DELIVERY'
                 LIMIT 1)[0];
             LET $receipt_route = (SELECT VALUE id FROM stock_route
                 WHERE warehouse = type::record('stock_warehouse', $wh) AND code = 'RECEIPT'
                 LIMIT 1)[0];
             FOR $rule IN $delivery_rules {
                 CREATE stock_rule SET
                     route = $delivery_route,
                     sequence = type::int($rule.sequence),
                     action = $rule.action,
                     procure = $rule.procure,
                     operation = $rule.operation,
                     source = $rule.source,
                     destination = $rule.destination;
             };
             FOR $rule IN $receipt_rules {
                 CREATE stock_rule SET
                     route = $receipt_route,
                     sequence = type::int($rule.sequence),
                     action = $rule.action,
                     procure = $rule.procure,
                     operation = $rule.operation,
                     source = $rule.source,
                     destination = $rule.destination;
             };",
        )
        .bind("wh", warehouse.id.clone())
        .bind("receipt", receipt_steps)
        .bind("delivery", delivery_steps)
        .bind("quality", quality)
        .bind("delivery_rules", rule_rows(delivery))
        .bind("receipt_rules", rule_rows(receipt))
        .run()
        .await?;
    Ok(())
}
