//! A portal customer's wishlist (spec 179, gap B19).
//!
//! The subject is the portal session's customer. A wish points at a published
//! listing. A stranger and a staff session have no list here. A customer may
//! ask to be told when the product is back in stock (gap B19); `stock_notice`
//! sends that one mail from the hourly job.

use surrealdb::types::SurrealValue;
use xlarge_platform::db::Handle;
use xlarge_platform::error::{AppError, Result};
use xlarge_platform::ids;

use crate::model::{SavedWish, ShopListing};
use crate::shop;

const MOST: usize = 100;
const MOST_TEXT: usize = 200;

#[derive(Debug, serde::Deserialize, SurrealValue)]
struct WishRow {
    id: String,
    listing: String,
    notify: bool,
}

/// The portal session's customer. Anyone else is refused.
pub fn portal_customer(principal: &xlarge_platform::identity::Principal) -> Result<String> {
    let Some(subject) = principal.portal.as_deref() else {
        return Err(AppError::forbidden("portal.only_for_a_customer"));
    };
    person(subject)
}

/// Keep a published listing. Keeping it again is the same row.
pub async fn add(handle: &Handle, subject: &str, listing_id: &str) -> Result<SavedWish> {
    let subject = person(subject)?;
    let listing_id = listing_of(listing_id)?;
    let item = published(handle, &listing_id).await?;
    if let Some(row) = find(handle, &subject, &listing_id).await? {
        return Ok(saved(row, &item));
    }
    let held = rows_of(handle, &subject).await?;
    if held.len() >= MOST {
        return Err(AppError::new("website.too_long").on_field("listing"));
    }
    let id = ids::new_id();
    let written = handle
        .conn()
        .query(
            "CREATE type::record('wish', $id) SET
                 subject = $subject,
                 listing = type::record('shop_listing', $listing),
                 notify = false",
        )
        .bind(("id", id))
        .bind(("subject", subject.clone()))
        .bind(("listing", listing_id.clone()))
        .await
        .map_err(AppError::from)?
        .check();
    if let Err(err) = written {
        let mapped = AppError::from(err);
        if mapped.code != "db.duplicate" {
            return Err(mapped);
        }
    }
    let row = find(handle, &subject, &listing_id)
        .await?
        .ok_or_else(|| AppError::not_found("website.not_found"))?;
    Ok(saved(row, &item))
}

/// Leave a listing. A listing this customer did not keep is absent.
pub async fn drop_one(handle: &Handle, subject: &str, listing_id: &str) -> Result<SavedWish> {
    let subject = person(subject)?;
    let listing_id = listing_of(listing_id)?;
    let Some(row) = find(handle, &subject, &listing_id).await? else {
        return Err(AppError::not_found("website.not_found"));
    };
    let item = shop::listing(handle, &listing_id).await?;
    handle
        .conn()
        .query(
            "DELETE wish WHERE subject = $subject
                 AND listing = type::record('shop_listing', $listing)",
        )
        .bind(("subject", subject))
        .bind(("listing", listing_id))
        .await
        .map_err(AppError::from)?
        .check()
        .map_err(AppError::from)?;
    Ok(saved(row, &item))
}

/// This customer's published wishes, oldest first. A draft stays off the list.
pub async fn list(handle: &Handle, subject: &str) -> Result<Vec<SavedWish>> {
    let subject = person(subject)?;
    let rows = rows_of(handle, &subject).await?;
    let mut wishes = Vec::with_capacity(rows.len());
    for row in rows {
        let Ok(item) = shop::listing(handle, &row.listing).await else {
            continue;
        };
        if item.published && !item.archived {
            wishes.push(saved(row, &item));
        }
    }
    Ok(wishes)
}

/// Whether this customer already keeps that listing.
pub async fn holds(handle: &Handle, subject: &str, listing_id: &str) -> Result<bool> {
    let subject = person(subject)?;
    let listing_id = listing_of(listing_id)?;
    Ok(find(handle, &subject, &listing_id).await?.is_some())
}

/// Ask to be told when this kept listing's product is back in stock (gap
/// B19). A listing this customer does not keep is absent. Asking again leaves
/// one row and one answer; a wish already told stays told.
pub async fn ask_to_be_told(handle: &Handle, subject: &str, listing_id: &str) -> Result<SavedWish> {
    let subject = person(subject)?;
    let listing_id = listing_of(listing_id)?;
    if find(handle, &subject, &listing_id).await?.is_none() {
        return Err(AppError::not_found("website.not_found"));
    }
    let item = published(handle, &listing_id).await?;
    handle
        .conn()
        .query(
            "UPDATE wish SET notify = true
             WHERE subject = $subject AND listing = type::record('shop_listing', $listing)",
        )
        .bind(("subject", subject.clone()))
        .bind(("listing", listing_id.clone()))
        .await
        .map_err(AppError::from)?
        .check()
        .map_err(AppError::from)?;
    let row = find(handle, &subject, &listing_id)
        .await?
        .ok_or_else(|| AppError::not_found("website.not_found"))?;
    Ok(saved(row, &item))
}

fn saved(row: WishRow, item: &ShopListing) -> SavedWish {
    SavedWish {
        id: row.id,
        listing: item.id.clone(),
        slug: item.slug.clone(),
        name: item.name.clone(),
        notify: row.notify,
    }
}

async fn published(handle: &Handle, listing_id: &str) -> Result<ShopListing> {
    let item = shop::listing(handle, listing_id).await?;
    if !item.published || item.archived {
        return Err(AppError::not_found("website.not_found"));
    }
    Ok(item)
}

async fn find(handle: &Handle, subject: &str, listing_id: &str) -> Result<Option<WishRow>> {
    let mut response = handle
        .conn()
        .query(
            "SELECT record::id(id) AS id, record::id(listing) AS listing, notify FROM wish
             WHERE subject = $subject AND listing = type::record('shop_listing', $listing)
             LIMIT 1",
        )
        .bind(("subject", subject.to_string()))
        .bind(("listing", listing_id.to_string()))
        .await
        .map_err(AppError::from)?;
    let rows: Vec<WishRow> = response.take(0).map_err(AppError::from)?;
    Ok(rows.into_iter().next())
}

async fn rows_of(handle: &Handle, subject: &str) -> Result<Vec<WishRow>> {
    let mut response = handle
        .conn()
        .query(
            "SELECT record::id(id) AS id, record::id(listing) AS listing, notify FROM wish
             WHERE subject = $subject
             ORDER BY created_at
             LIMIT 100",
        )
        .bind(("subject", subject.to_string()))
        .await
        .map_err(AppError::from)?;
    response.take(0).map_err(AppError::from)
}

fn person(raw: &str) -> Result<String> {
    let text = raw.trim().to_string();
    if text.is_empty() {
        return Err(AppError::new("website.blank").on_field("subject"));
    }
    if text.chars().count() > MOST_TEXT {
        return Err(AppError::new("website.too_long").on_field("subject"));
    }
    Ok(text)
}

fn listing_of(raw: &str) -> Result<String> {
    let text = raw.trim().to_string();
    if text.is_empty() {
        return Err(AppError::new("website.blank").on_field("listing"));
    }
    if text.chars().count() > MOST_TEXT {
        return Err(AppError::new("website.too_long").on_field("listing"));
    }
    Ok(text)
}
