//! Kit components (gap list C, task 21).
//!
//! A phantom bill is not stock's. Manufacturing writes the components here,
//! one row per component of the product. Reading them flattens a kit of kits.
//! How many kits a quantity of one component covers is a pure division.

use std::collections::HashSet;
use std::future::Future;
use std::pin::Pin;

use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use surrealdb::types::SurrealValue;
use xlarge_platform::db::Handle;
use xlarge_platform::error::{AppError, Result};

/// One component of one kit, and how many of it one kit uses.
#[derive(Debug, Clone, Serialize, Deserialize, SurrealValue)]
#[serde(rename_all = "camelCase")]
pub struct KitPart {
    pub component: String,
    pub sku: String,
    pub name: String,
    pub qty: Decimal,
}

/// How many whole kits `have` covers when each kit uses `each`.
/// A fraction of a kit is not a kit: the division is cut toward zero.
pub fn kits_from(have: Decimal, each: Decimal) -> Decimal {
    if each <= Decimal::ZERO {
        return Decimal::ZERO;
    }
    xlarge_platform::money::Rounding::Down.apply(have / each, 0)
}

/// Replace the components of a product's kit. An empty list clears it.
/// Two lines of the same component become one row, their quantities added.
pub async fn set_kit(handle: &Handle, product: &str, parts: &[KitPart]) -> Result<()> {
    let mut merged: Vec<KitPart> = Vec::new();
    for part in parts {
        if let Some(found) = merged
            .iter_mut()
            .find(|one| one.component == part.component)
        {
            found.qty += part.qty;
        } else {
            merged.push(part.clone());
        }
    }
    let stored: Vec<serde_json::Value> = merged
        .iter()
        .map(|part| {
            serde_json::json!({
                "component": part.component,
                "sku": part.sku,
                "name": part.name,
                "qty": part.qty.to_string(),
            })
        })
        .collect();
    handle
        .guarded(
            "DELETE stock_kit WHERE product = type::record('product', $product);
             FOR $part IN $parts {
                 CREATE stock_kit SET
                     product = type::record('product', $product),
                     component = type::record('product', $part.component),
                     sku = $part.sku, name = $part.name, qty = <decimal>$part.qty;
             };",
        )
        .bind("product", product.to_string())
        .bind("parts", stored)
        .run()
        .await?;
    Ok(())
}

async fn direct(handle: &Handle, product: &str) -> Result<Vec<KitPart>> {
    let mut response = handle
        .conn()
        .query(
            "SELECT record::id(component) AS component, sku, name, qty FROM stock_kit
             WHERE product = type::record('product', $product) ORDER BY sku",
        )
        .bind(("product", product.to_string()))
        .await
        .map_err(AppError::from)?;
    response.take(0).map_err(AppError::from)
}

/// The components a kit ships, kits of kits already multiplied in.
pub async fn components(handle: &Handle, product: &str) -> Result<Vec<KitPart>> {
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    flatten(handle, product, Decimal::ONE, &mut seen, &mut out).await?;
    Ok(out)
}

fn flatten<'a>(
    handle: &'a Handle,
    product: &str,
    scale: Decimal,
    seen: &'a mut HashSet<String>,
    out: &'a mut Vec<KitPart>,
) -> Pin<Box<dyn Future<Output = Result<()>> + Send + 'a>> {
    let product = product.to_string();
    Box::pin(async move {
        if !seen.insert(product.clone()) {
            return Err(AppError::new("stock.kit_cycle").on_field("product"));
        }
        let parts = direct(handle, &product).await?;
        if parts.is_empty() {
            seen.remove(&product);
            return Ok(());
        }
        for part in parts {
            let qty = part.qty * scale;
            let nested = direct(handle, &part.component).await?;
            if nested.is_empty() {
                if let Some(found) = out.iter_mut().find(|one| one.component == part.component) {
                    found.qty += qty;
                } else {
                    out.push(KitPart { qty, ..part });
                }
            } else {
                flatten(handle, &part.component, qty, seen, out).await?;
            }
        }
        seen.remove(&product);
        Ok(())
    })
}

#[cfg(test)]
mod tests {
    use rust_decimal::Decimal;

    use super::kits_from;

    fn d(text: &str) -> Decimal {
        Decimal::from_str_exact(text).expect("a number")
    }

    #[test]
    fn whole_kits_only() {
        assert_eq!(kits_from(d("5"), d("2")), d("2"));
        assert_eq!(kits_from(d("1"), d("2")), Decimal::ZERO);
        assert_eq!(kits_from(d("4"), Decimal::ZERO), Decimal::ZERO);
    }
}
