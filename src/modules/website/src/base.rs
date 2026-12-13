//! A base-unit price (spec 191). EU and Turkish consumer rules ask for the
//! price per kilogram, per litre or per piece, taken from the product's unit
//! and how much of that unit one shop unit holds. Money stays whole kuruş.
//! A missing quantity, or a unit that is not mass, volume or a count, draws
//! nothing. This module stores no price of its own invention.

use rust_decimal::Decimal;
use rust_decimal::prelude::ToPrimitive;
use xlarge_platform::db::Handle;
use xlarge_platform::error::{AppError, Result};
use xlarge_platform::formula;
use xlarge_platform::money::Rounding;

use crate::model::BaseUnit;

/// `kg`, `l` or `piece` for a unit category, or none for any other kind.
pub fn per_of(category: &str) -> Option<&'static str> {
    match category {
        "mass" => Some("kg"),
        "volume" => Some("l"),
        "count" => Some("piece"),
        _ => None,
    }
}

/// Whole kuruş for one reference unit: price ÷ (content × factor), half up.
///
/// A non-positive price or content, a zero factor, or a quotient the decimal
/// can only hold as zero, is none. Overflow is the formula's own error.
pub fn kurus_per(price: i64, content_qty: i64, factor: Decimal) -> Result<Option<i64>> {
    if price <= 0 || content_qty <= 0 || factor <= Decimal::ZERO {
        return Ok(None);
    }
    let content = match formula::multiply(Decimal::from(content_qty), factor) {
        Ok(value) if value > Decimal::ZERO => value,
        Ok(_) => return Ok(None),
        Err(err) if err.code == "formula.too_small" => return Ok(None),
        Err(err) => return Err(err),
    };
    let raw = match formula::divide(Decimal::from(price), content) {
        Ok(value) => value,
        Err(err) if err.code == "formula.too_small" => return Ok(None),
        Err(err) => return Err(err),
    };
    Ok(Rounding::HalfUp.apply(raw, 0).to_i64())
}

/// The content quantity a caller may store. None clears it. Zero and a
/// fraction are refused: a fraction is a smaller unit.
pub fn content_qty(raw: Option<i64>) -> Result<Option<i64>> {
    match raw {
        None => Ok(None),
        Some(qty) if (1..=1_000_000_000).contains(&qty) => Ok(Some(qty)),
        Some(_) => Err(AppError::new("website.bad_content").on_field("contentQty")),
    }
}

/// The base-unit price of one product at `price_kurus`, or none.
pub async fn of_product(
    handle: &Handle,
    product: &str,
    price_kurus: i64,
    content: Option<i64>,
) -> Result<Option<BaseUnit>> {
    let Some(content) = content.filter(|qty| *qty > 0) else {
        return Ok(None);
    };
    let Some(code) = xlarge_module_products::published::unit_code(handle, product).await? else {
        return Ok(None);
    };
    let Some(unit) = xlarge_module_uom::published::unit_ref(handle, &code).await? else {
        return Ok(None);
    };
    let Some(per) = per_of(&unit.category) else {
        return Ok(None);
    };
    let Some(kurus) = kurus_per(price_kurus, content, unit.factor)? else {
        return Ok(None);
    };
    Ok(Some(BaseUnit {
        kurus,
        per: per.to_string(),
    }))
}
