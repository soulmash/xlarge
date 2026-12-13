//! Product categories (spec 178).
//!
//! A category carries a default income account, a default expense account and a
//! default tax. A product stores its own only where it differs, and a read
//! takes the product's own value, otherwise the category's. Each of the three
//! is decided on its own: a product with its own tax and no accounts takes the
//! category's accounts and keeps its tax.
//!
//! The accounts are codes in the chart's shape (`600`, `600.01`) and the tax is
//! a code (`KDV20`). Neither is looked up. This module does not depend on
//! accounting or on tax, and posting a sale does not read them: an invoice
//! still posts to the sale profile's revenue account. What is here is the
//! answer `published::accounts_of` gives.

use rust_decimal::Decimal;
use xlarge_platform::db::Handle;
use xlarge_platform::error::{AppError, Result};
use xlarge_platform::ids;
use xlarge_platform::wire::tidy;

use crate::model::{Category, CategoryChange, NewCategory};

const FIELDS: &str = "record::id(id) AS id, name, income_account, expense_account, tax, \
                      type::decimal(formula_code ?? 0) AS formula_code, version";

/// A value a caller did or did not mention (contract rule 17).
pub(crate) struct Mentioned {
    pub set: bool,
    pub value: Option<String>,
}

/// A database refusal in this module's words, on the field it concerns.
pub(crate) fn translate(err: surrealdb::Error) -> AppError {
    translated(AppError::from(err))
}

/// The same, for a refusal the platform has already read into its code.
pub(crate) fn translated(mapped: AppError) -> AppError {
    if mapped.code != "db.duplicate" {
        return mapped;
    }
    match mapped.params.get("index").map(String::as_str) {
        Some("product_sku") => AppError::conflict("products.sku_taken").on_field("sku"),
        Some("product_barcode") => AppError::conflict("products.barcode_taken").on_field("barcode"),
        Some("product_category_name") => {
            AppError::conflict("products.category_taken").on_field("name")
        }
        Some("product_tag_name") => AppError::conflict("products.tag_taken").on_field("name"),
        Some("product_attribute_name") => {
            AppError::conflict("products.attribute_taken").on_field("name")
        }
        Some("product_attribute_value_once") => {
            AppError::conflict("products.attribute_value_taken").on_field("value")
        }
        Some("product_variant_code") => {
            AppError::conflict("products.variant_code_taken").on_field("code")
        }
        Some("product_variant_barcode") => {
            AppError::conflict("products.variant_barcode_taken").on_field("barcode")
        }
        Some("product_variant_combination") => {
            AppError::conflict("products.variant_exists").on_field("values")
        }
        _ => mapped,
    }
}

/// An account of the chart's shape: `600`, `621.01`. Not a lookup.
pub(crate) fn an_account(code: &str, field: &str) -> Result<String> {
    let code = code.trim().to_ascii_uppercase();
    let mut parts = code.split('.');
    let head = parts.next().unwrap_or("");
    let fine = head.len() == 3
        && head.chars().all(|c| c.is_ascii_digit())
        && parts.all(|part| {
            (1..=6).contains(&part.len())
                && part
                    .chars()
                    .all(|c| c.is_ascii_digit() || c.is_ascii_uppercase())
        });
    if fine {
        Ok(code)
    } else {
        Err(AppError::new("products.bad_account")
            .with("code", code)
            .on_field(field))
    }
}

/// A tax code: one to sixteen letters or digits, kept in capitals. Not a row
/// of the tax table.
pub(crate) fn a_tax(code: &str, field: &str) -> Result<String> {
    let code = code.trim().to_ascii_uppercase();
    let fine = (1..=16).contains(&code.len()) && code.chars().all(|c| c.is_ascii_alphanumeric());
    if fine {
        Ok(code)
    } else {
        Err(AppError::new("products.bad_tax")
            .with("code", code)
            .on_field(field))
    }
}

fn category_name(name: &str) -> Result<String> {
    let name = name.trim();
    if name.is_empty() || name.chars().count() > 80 {
        Err(AppError::new("products.category_name").on_field("name"))
    } else {
        Ok(name.to_string())
    }
}

/// Absent leaves the stored account, null or a blank clears it, a code replaces it.
pub(crate) fn mentioned_account(value: Option<Option<String>>, field: &str) -> Result<Mentioned> {
    mentioned_code(value, |code| an_account(code, field))
}

pub(crate) fn mentioned_tax(value: Option<Option<String>>) -> Result<Mentioned> {
    mentioned_code(value, |code| a_tax(code, "tax"))
}

fn mentioned_code(
    value: Option<Option<String>>,
    check: impl FnOnce(&str) -> Result<String>,
) -> Result<Mentioned> {
    match value {
        None => Ok(Mentioned {
            set: false,
            value: None,
        }),
        Some(inner) => Ok(Mentioned {
            set: true,
            value: tidy(inner).map(|code| check(&code)).transpose()?,
        }),
    }
}

pub(crate) async fn mentioned_category(
    handle: &Handle,
    value: Option<Option<String>>,
) -> Result<Mentioned> {
    let Some(inner) = value else {
        return Ok(Mentioned {
            set: false,
            value: None,
        });
    };
    let Some(id) = tidy(inner) else {
        return Ok(Mentioned {
            set: true,
            value: None,
        });
    };
    let id = id
        .trim_start_matches("product_category:")
        .trim()
        .to_string();
    if !present(handle, &id).await? {
        return Err(AppError::new("products.no_such_category")
            .with("category", &id)
            .on_field("category"));
    }
    Ok(Mentioned {
        set: true,
        value: Some(id),
    })
}

async fn present(handle: &Handle, id: &str) -> Result<bool> {
    let mut response = handle
        .conn()
        .query("SELECT VALUE record::id(id) FROM type::record('product_category', $id)")
        .bind(("id", id.to_string()))
        .await
        .map_err(AppError::from)?;
    let found: Vec<String> = response.take(0).map_err(AppError::from)?;
    Ok(!found.is_empty())
}

/// A measure a caller did or did not mention. Absent stays. Empty stores zero.
/// Below zero is refused before the schema sees it.
pub(crate) fn measure(
    named: Option<Option<Decimal>>,
    field: &'static str,
) -> Result<Option<Decimal>> {
    match named {
        None => Ok(None),
        Some(value) => {
            let amount = value.unwrap_or(Decimal::ZERO);
            if amount.is_sign_negative() {
                return Err(AppError::new("products.measure_negative").on_field(field));
            }
            Ok(Some(amount))
        }
    }
}

fn optional_code(
    code: Option<String>,
    check: impl FnOnce(&str) -> Result<String>,
) -> Result<Option<String>> {
    match tidy(code) {
        None => Ok(None),
        Some(code) => Ok(Some(check(&code)?)),
    }
}

pub async fn add(handle: &Handle, input: NewCategory) -> Result<Category> {
    let name = category_name(&input.name)?;
    let income = optional_code(input.income_account, |code| {
        an_account(code, "incomeAccount")
    })?;
    let expense = optional_code(input.expense_account, |code| {
        an_account(code, "expenseAccount")
    })?;
    let tax = optional_code(input.tax, |code| a_tax(code, "tax"))?;
    let id = ids::new_id();
    let mut response = handle
        .conn()
        .query(format!(
            "CREATE type::record('product_category', $id) SET
                 name = $name, income_account = $income, expense_account = $expense, tax = $tax
             RETURN {FIELDS}"
        ))
        .bind(("id", id))
        .bind(("name", name))
        .bind(("income", income))
        .bind(("expense", expense))
        .bind(("tax", tax))
        .await
        .map_err(translate)?;
    let row: Option<Category> = response.take(0).map_err(translate)?;
    row.ok_or_else(|| AppError::internal("products.category_not_created"))
}

pub async fn get(handle: &Handle, id: &str) -> Result<Category> {
    let id = id.trim().trim_start_matches("product_category:");
    let mut response = handle
        .conn()
        .query(format!(
            "SELECT {FIELDS} FROM type::record('product_category', $id)"
        ))
        .bind(("id", id.to_string()))
        .await
        .map_err(AppError::from)?;
    let row: Option<Category> = response.take(0).map_err(AppError::from)?;
    row.ok_or_else(|| {
        AppError::not_found("products.no_such_category")
            .with("category", id)
            .on_field("id")
    })
}

pub async fn all(handle: &Handle) -> Result<Vec<Category>> {
    let mut response = handle
        .conn()
        .query(format!(
            "SELECT {FIELDS} FROM product_category ORDER BY name"
        ))
        .await
        .map_err(AppError::from)?;
    response.take(0).map_err(AppError::from)
}

pub async fn update(handle: &Handle, change: CategoryChange) -> Result<Category> {
    let was = get(handle, &change.id).await?;
    let name = match change.name {
        Some(name) => Some(category_name(&name)?),
        None => None,
    };
    let income = mentioned_account(change.income_account, "incomeAccount")?;
    let expense = mentioned_account(change.expense_account, "expenseAccount")?;
    let tax = mentioned_tax(change.tax)?;
    let code = measure(change.formula_code, "formulaCode")?;
    let mut response = handle
        .conn()
        .query(format!(
            "UPDATE type::record('product_category', $id) SET
                 name = IF $set_name THEN $name ELSE name END,
                 income_account = IF $set_income THEN $income ELSE income_account END,
                 expense_account = IF $set_expense THEN $expense ELSE expense_account END,
                 tax = IF $set_tax THEN $tax ELSE tax END,
                 formula_code = IF $set_code THEN <decimal> $code ELSE formula_code END,
                 version = version + 1
             WHERE version = $version
             RETURN {FIELDS}"
        ))
        .bind(("id", was.id.clone()))
        .bind(("version", change.version))
        .bind(("set_name", name.is_some()))
        .bind(("name", name.unwrap_or_default()))
        .bind(("set_income", income.set))
        .bind(("income", income.value))
        .bind(("set_expense", expense.set))
        .bind(("expense", expense.value))
        .bind(("set_tax", tax.set))
        .bind(("tax", tax.value))
        .bind(("set_code", code.is_some()))
        .bind(("code", code.unwrap_or(Decimal::ZERO).to_string()))
        .await
        .map_err(translate)?;
    let rows: Vec<Category> = response.take(0).map_err(translate)?;
    rows.into_iter().next().ok_or_else(|| {
        AppError::new("products.stale")
            .with("id", was.id)
            .on_field("version")
    })
}
