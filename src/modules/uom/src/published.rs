//! What another module may ask of this one, without reading its table.
//!
//! Contract rule 10: a module reaches another module's tables only through what
//! that module publishes. This is the Rust half of it — read-only lookups that
//! turn what a person types into the id another module stores — and the other
//! half is `[publishes] fields` in `module.toml`, the columns another module
//! may read through a link.
//!
//! A lookup runs **before** the caller's write, and that is enough: whatever
//! must still be true at write time is checked in the write, by the schema. A
//! product's unit is a `record<uom>` with `ASSERT record::exists($value)`, so a
//! unit that vanished between the lookup and the write is refused there.
//!
//! Absent is `None`, never a refusal. The caller knows which of its own fields
//! the code came from, and names its own refusal.
//!
//! One function here is not a lookup: `convert`, arithmetic over two units the
//! caller already holds. Its refusals are the arithmetic's own — two kinds
//! never convert, temperature and acidity never convert at all, and a result
//! too large or too small to hold is named rather than a panic — so the rule
//! for what a conversion is stays in this module
//! while another module asks it.

use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use surrealdb::types::SurrealValue;
use xlarge_platform::db::Handle;
use xlarge_platform::error::{AppError, Result};
use xlarge_platform::formula;

/// A unit as a conversion needs it: which it is, what kind of thing it
/// measures, and how many of that kind's base unit one of it is.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, SurrealValue)]
pub struct UnitRef {
    pub id: String,
    pub code: String,
    pub category: String,
    pub factor: Decimal,
}

/// The unit a code names, with what a conversion needs of it.
pub async fn unit_ref(handle: &Handle, code: &str) -> Result<Option<UnitRef>> {
    let mut response = handle
        .conn()
        .query(
            "SELECT record::id(id) AS id, code, category, factor FROM uom
             WHERE code = $code LIMIT 1",
        )
        .bind(("code", code.trim().to_uppercase()))
        .await
        .map_err(AppError::from)?;
    let found: Vec<UnitRef> = response.take(0).map_err(AppError::from)?;
    Ok(found.into_iter().next())
}

/// `amount` of `from`, in `to`: through the kind's base unit, which is the
/// whole of a conversion — 2 TON is 2 × 1000 base units, and that is
/// 2000 ÷ 1 KG. With the formula engine's checked arithmetic, so an amount too
/// large to hold is `formula.overflow` and not a panic that drops the
/// connection with no answer (ADR 0020).
pub fn convert(amount: Decimal, from: &UnitRef, to: &UnitRef) -> Result<Decimal> {
    if from.category != to.category {
        return Err(AppError::new("uom.category_mismatch")
            .with("from", format!("{} ({})", from.code, from.category))
            .with("to", format!("{} ({})", to.code, to.category)));
    }
    if matches!(from.category.as_str(), "temperature" | "acidity") {
        return Err(AppError::new("uom.not_convertible")
            .on_field("category")
            .with("from", from.code.clone())
            .with("to", to.code.clone()));
    }
    formula::divide(formula::multiply(amount, from.factor)?, to.factor)
}

/// The unit a code names, as the id another module links to.
///
/// Folded the way this module stores a code — trimmed and upper-cased — so a
/// caller asks the question the way this module answers it, and the rule for
/// what "the same code" means stays here.
pub async fn unit_by_code(handle: &Handle, code: &str) -> Result<Option<String>> {
    let mut response = handle
        .conn()
        .query("SELECT VALUE record::id(id) FROM uom WHERE code = $code LIMIT 1")
        .bind(("code", code.trim().to_uppercase()))
        .await
        .map_err(AppError::from)?;
    let found: Vec<String> = response.take(0).map_err(AppError::from)?;
    Ok(found.into_iter().next())
}
