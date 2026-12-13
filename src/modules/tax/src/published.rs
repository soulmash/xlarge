//! What another module may ask of this one, without reading its table.
//!
//! Contract rule 10: a module reaches another module's tables only through what
//! that module publishes. A document line names its rate by code or by id and
//! keeps the per cent it was priced at; this is how it finds them. Absent is
//! `None`, never a refusal: the caller knows which of its own fields the rate
//! came from, and names its own refusal.

use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use surrealdb::types::SurrealValue;
use xlarge_platform::db::Handle;
use xlarge_platform::error::{AppError, Result};

/// A rate, as much of it as a document line needs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, SurrealValue)]
pub struct RateRef {
    pub id: String,
    pub code: String,
    pub name: String,
    /// The per cent: 20 is twenty per cent.
    pub rate: Decimal,
    /// `sale` or `purchase`.
    pub side: String,
    /// Put away: not offered for a new line.
    pub archived: bool,
    /// The declaration line this rate feeds, copied onto a document line.
    #[serde(default)]
    pub declaration_tag: Option<String>,
    /// The tax amount as a formula, copied onto a document line. Absent means
    /// the per cent.
    #[serde(default)]
    pub formula: Option<String>,
}

const REF_FIELDS: &str =
    "record::id(id) AS id, code, name, rate, side, archived, declaration_tag, formula";

/// The rate a code names, whatever case it was asked for in.
pub async fn by_code(handle: &Handle, code: &str) -> Result<Option<RateRef>> {
    let mut response = handle
        .conn()
        .query(format!(
            "SELECT {REF_FIELDS} FROM tax WHERE code = $code LIMIT 1"
        ))
        .bind(("code", code.trim().to_uppercase()))
        .await
        .map_err(AppError::from)?;
    let found: Vec<RateRef> = response.take(0).map_err(AppError::from)?;
    Ok(found.into_iter().next())
}

/// The rate with this id.
pub async fn by_id(handle: &Handle, id: &str) -> Result<Option<RateRef>> {
    let mut response = handle
        .conn()
        .query(format!("SELECT {REF_FIELDS} FROM type::record('tax', $id)"))
        .bind(("id", id.to_string()))
        .await
        .map_err(AppError::from)?;
    let found: Option<RateRef> = response.take(0).map_err(AppError::from)?;
    Ok(found)
}

/// The purchase rate in use at this per cent, the first by code where
/// several are: what a receipt read names for the VAT it found (spec 113).
pub async fn for_purchase_at(handle: &Handle, rate: Decimal) -> Result<Option<RateRef>> {
    rate_at(handle, "purchase", rate).await
}

/// The selling rate in use at this per cent, the first by code where several
/// are. A load from another program names a percent, not a code (spec 164).
pub async fn for_sale_at(handle: &Handle, rate: Decimal) -> Result<Option<RateRef>> {
    rate_at(handle, "sale", rate).await
}

async fn rate_at(handle: &Handle, side: &str, rate: Decimal) -> Result<Option<RateRef>> {
    let mut response = handle
        .conn()
        .query(format!(
            "SELECT {REF_FIELDS} FROM tax
                 WHERE side = $side AND archived = false AND rate = <decimal> $rate
                 ORDER BY code LIMIT 1"
        ))
        .bind(("side", side.to_string()))
        .bind(("rate", rate.normalize().to_string()))
        .await
        .map_err(AppError::from)?;
    let found: Vec<RateRef> = response.take(0).map_err(AppError::from)?;
    Ok(found.into_iter().next())
}

pub use crate::formula::ProductFacts;
/// The tax a formula names, before the caller rounds it to the currency.
///
/// `base` is the line's net, or the earlier taxes when the charge is on
/// them. `rate` is this rate's per cent. A text that does not parse is the
/// formula engine's refusal.
pub use crate::formula::amount as formula_amount;
pub use crate::formula::amount_of as formula_amount_of;

/// The rates a workspace starts with. A code already there is skipped.
/// A country package calls this (spec 186) and does not keep a second list.
pub async fn seed_rates(handle: &Handle) -> Result<usize> {
    crate::actions::seed(handle).await
}
