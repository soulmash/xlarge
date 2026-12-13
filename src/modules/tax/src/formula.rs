//! A tax whose amount is a formula (spec 178, `account_tax_python`).
//!
//! The text is the platform formula engine (ADR 0020). The grammar is that
//! engine's and is not extended here. A formula may name `base`, `quantity`,
//! `unit_price`, `rate`, `weight`, `volume` and `category`: the line's net,
//! its quantity, its unit price, this rate's per cent, and the product's
//! weight, volume and category code. Anything else is refused when the rate
//! is saved.
//! A formula with no line names is also worked out then, so a text that fails
//! on its own (`1 / 0`) is refused with the engine's reason before a document
//! can use it.

use std::collections::BTreeMap;

use rust_decimal::Decimal;
use xlarge_platform::error::{AppError, Result};
use xlarge_platform::formula::Expression;

/// The names a tax formula may use, in the order a refusal lists them.
pub const NAMES: [&str; 7] = [
    "base",
    "quantity",
    "unit_price",
    "rate",
    "weight",
    "volume",
    "category",
];

/// Names that need a product line. A formula that uses one is not worked out
/// when the rate is saved: weight zero would refuse `1 / weight` before any
/// product exists (spec 196).
const LINE_NAMES: [&str; 6] = [
    "base",
    "quantity",
    "unit_price",
    "weight",
    "volume",
    "category",
];

/// The formula to keep, or nothing when the box was left empty.
///
/// A name outside [`NAMES`] is `tax.formula_name`. A text the engine cannot
/// read, and a formula that fails without a line, come back as that engine's
/// own reason.
pub fn accept(text: Option<String>, rate: Decimal) -> Result<Option<String>> {
    let Some(text) = text else {
        return Ok(None);
    };
    let text = text.trim();
    if text.is_empty() {
        return Ok(None);
    }
    let expression = Expression::parse(text).map_err(|err| err.on_field("formula"))?;
    for name in expression.variables() {
        if !NAMES.contains(&name.as_str()) {
            return Err(AppError::new("tax.formula_name")
                .with("name", name)
                .on_field("formula"));
        }
    }
    let needs_a_line = expression
        .variables()
        .iter()
        .any(|name| LINE_NAMES.contains(&name.as_str()));
    if !needs_a_line {
        let mut values = BTreeMap::new();
        values.insert("rate".to_string(), rate);
        expression
            .evaluate(&values)
            .map_err(|err| err.on_field("formula"))?;
    }
    Ok(Some(text.to_string()))
}

/// Weight, volume and the category's numeric code, as a formula reads them.
///
/// A line that names no product uses [`ProductFacts::zero`]. `category` is
/// `formula_code`, a number, because this engine takes decimals.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProductFacts {
    pub weight: Decimal,
    pub volume: Decimal,
    pub category: Decimal,
}

impl ProductFacts {
    /// No product, or a product whose measures were never set.
    pub fn zero() -> Self {
        Self {
            weight: Decimal::ZERO,
            volume: Decimal::ZERO,
            category: Decimal::ZERO,
        }
    }
}

/// The tax amount, before the money rule rounds it.
///
/// `base` is the line's net, or the earlier taxes when this charge is on
/// them. `rate` is the per cent stored on the rate (20 is twenty per cent).
pub fn amount(
    text: &str,
    base: Decimal,
    quantity: Decimal,
    unit_price: Decimal,
    rate: Decimal,
) -> Result<Decimal> {
    amount_of(text, base, quantity, unit_price, rate, ProductFacts::zero())
}

/// [`amount`], with the product's weight, volume and category code.
pub fn amount_of(
    text: &str,
    base: Decimal,
    quantity: Decimal,
    unit_price: Decimal,
    rate: Decimal,
    product: ProductFacts,
) -> Result<Decimal> {
    let expression = Expression::parse(text)?;
    let mut values = BTreeMap::new();
    values.insert("base".to_string(), base);
    values.insert("quantity".to_string(), quantity);
    values.insert("unit_price".to_string(), unit_price);
    values.insert("rate".to_string(), rate);
    values.insert("weight".to_string(), product.weight);
    values.insert("volume".to_string(), product.volume);
    values.insert("category".to_string(), product.category);
    expression.evaluate(&values)
}
