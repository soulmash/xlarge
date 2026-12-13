//! A product's shop words, pictures, and the products it sits beside (spec 191).
//!
//! A picture is an address, the same kind a shop listing already keeps. The
//! documents module keeps a numbered file; a shop picture is not one of those.
//! An alternative or an accessory is a link this product writes. Reading either
//! product finds it.

use xlarge_platform::db::Handle;
use xlarge_platform::error::{AppError, Result};

const MOST_IMAGES: usize = 40;
const MOST_ADDRESS: usize = 2000;
const MOST_WORDS: usize = 8000;

/// Absent keeps the stored words. Blank or null clears them.
pub fn description(value: Option<Option<String>>) -> Result<Option<Option<String>>> {
    match value {
        None => Ok(None),
        Some(None) => Ok(Some(None)),
        Some(Some(text)) => {
            let text = text.trim();
            if text.is_empty() {
                Ok(Some(None))
            } else if text.chars().count() > MOST_WORDS {
                Err(AppError::new("products.website_description").on_field("websiteDescription"))
            } else {
                Ok(Some(Some(text.to_string())))
            }
        }
    }
}

/// Absent keeps the gallery. A blank address is skipped. Anything else is
/// http, https, or a path on this site, at most forty of them.
pub fn images(value: Option<Vec<String>>) -> Result<Option<Vec<String>>> {
    let Some(raw) = value else {
        return Ok(None);
    };
    let mut images = Vec::new();
    for src in raw {
        let text = src.trim();
        if text.is_empty() {
            continue;
        }
        let address = text.starts_with("https://")
            || text.starts_with("http://")
            || (text.starts_with('/') && !text.starts_with("//"));
        if !address || text.len() > MOST_ADDRESS || images.len() == MOST_IMAGES {
            return Err(AppError::new("products.bad_image").on_field("websiteImages"));
        }
        images.push(text.to_string());
    }
    Ok(Some(images))
}

/// The products `ids` name, each one real and not this product. A repeat is
/// dropped. The order is kept.
pub async fn live(handle: &Handle, product: &str, ids: &[String]) -> Result<Vec<String>> {
    let self_id = product.trim().trim_start_matches("product:");
    let mut out = Vec::new();
    for raw in ids {
        let id = raw.trim().trim_start_matches("product:");
        if id.is_empty() || out.iter().any(|kept: &String| kept == id) {
            continue;
        }
        if id == self_id {
            return Err(AppError::new("products.related_self").on_field("other"));
        }
        let found = crate::published::by_id(handle, id).await?.ok_or_else(|| {
            AppError::not_found("products.not_found")
                .with("id", id)
                .on_field("other")
        })?;
        out.push(found.id);
    }
    Ok(out)
}

/// Replace the links this product writes for one kind. An empty list clears
/// them. A link the other product wrote stays, and both sides still read it.
pub async fn replace(handle: &Handle, product: &str, kind: &str, others: &[String]) -> Result<()> {
    handle
        .guarded(
            "DELETE product_related
             WHERE product = type::record('product', $id) AND kind = $kind;
             FOR $other IN $others {
                 CREATE product_related SET
                     product = type::record('product', $id),
                     other = type::record('product', $other),
                     kind = $kind;
             };",
        )
        .bind(
            "id",
            product.trim().trim_start_matches("product:").to_string(),
        )
        .bind("kind", kind.to_string())
        .bind("others", others.to_vec())
        .run()
        .await?;
    Ok(())
}
