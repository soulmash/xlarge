//! Click and collect (spec 179, gap B21).
//!
//! A pickup point hangs off a delivery method. The product page offers a
//! published point of a published method. Choosing one names the order it is
//! shown on. Nothing here takes a payment or adds a fee.

use surrealdb::types::SurrealValue;
use xlarge_platform::db::Handle;
use xlarge_platform::error::{AppError, Result};
use xlarge_platform::ids;

use crate::delivery;
use crate::model::{CollectChoice, NewPickup, OfOrder, OrderCollect, PickupChange, PickupPoint};
use crate::shop;

const MOST_NAME: usize = 200;
const MOST_ADDRESS: usize = 400;
const MOST_ORDER: usize = 80;

const POINT_FIELDS: &str = "record::id(id) AS id, record::id(method) AS method, name, city, \
     address, published, archived, version";

#[derive(Debug, serde::Deserialize, SurrealValue)]
struct PointRow {
    id: String,
    method: String,
    name: String,
    city: String,
    address: String,
    published: bool,
    archived: bool,
    version: i64,
}

#[derive(Debug, serde::Deserialize, SurrealValue)]
struct ChoiceRow {
    id: String,
    listing: String,
    point: String,
    order_id: String,
}

/// Add a pickup point on a delivery method. It stays unpublished.
pub async fn create(handle: &Handle, input: NewPickup) -> Result<PickupPoint> {
    let method = delivery::get(handle, &input.method).await?;
    if method.archived {
        return Err(AppError::new("website.collect.no_point").on_field("method"));
    }
    let name = named(&input.name, "name", MOST_NAME)?;
    let city = named(&input.city, "city", MOST_NAME)?;
    let address = named(&input.address, "address", MOST_ADDRESS)?;
    let id = ids::new_id();
    handle
        .conn()
        .query(
            "CREATE type::record('pickup_point', $id) SET
                 method = type::record('delivery_method', $method),
                 name = $name,
                 city = $city,
                 address = $address",
        )
        .bind(("id", id.clone()))
        .bind(("method", method.id))
        .bind(("name", name))
        .bind(("city", city))
        .bind(("address", address))
        .await
        .map_err(AppError::from)?
        .check()
        .map_err(AppError::from)?;
    get(handle, &id).await
}

/// One point, with the method's name.
pub async fn get(handle: &Handle, id: &str) -> Result<PickupPoint> {
    let mut response = handle
        .conn()
        .query(format!(
            "SELECT {POINT_FIELDS} FROM type::record('pickup_point', $id)"
        ))
        .bind(("id", id.to_string()))
        .await
        .map_err(AppError::from)?;
    let row: Option<PointRow> = response.take(0).map_err(AppError::from)?;
    let Some(row) = row else {
        return Err(AppError::not_found("website.not_found"));
    };
    let method_name = delivery::get(handle, &row.method).await?.name;
    Ok(point_of(row, method_name))
}

/// Change a point at the version the caller read.
pub async fn update(handle: &Handle, id: &str, change: PickupChange) -> Result<PickupPoint> {
    let name = change
        .name
        .as_deref()
        .map(|value| named(value, "name", MOST_NAME))
        .transpose()?;
    let city = change
        .city
        .as_deref()
        .map(|value| named(value, "city", MOST_NAME))
        .transpose()?;
    let address = change
        .address
        .as_deref()
        .map(|value| named(value, "address", MOST_ADDRESS))
        .transpose()?;
    let mut response = handle
        .conn()
        .query(format!(
            "UPDATE type::record('pickup_point', $id)
             SET name = IF $set_name THEN $name ELSE name END,
                 city = IF $set_city THEN $city ELSE city END,
                 address = IF $set_address THEN $address ELSE address END,
                 published = IF $set_published THEN $published ELSE published END,
                 archived = IF $set_archived THEN $archived ELSE archived END,
                 version = version + 1
             WHERE version = $version
             RETURN {POINT_FIELDS}"
        ))
        .bind(("id", id.to_string()))
        .bind(("version", change.version))
        .bind(("set_name", name.is_some()))
        .bind(("name", name.unwrap_or_default()))
        .bind(("set_city", city.is_some()))
        .bind(("city", city.unwrap_or_default()))
        .bind(("set_address", address.is_some()))
        .bind(("address", address.unwrap_or_default()))
        .bind(("set_published", change.published.is_some()))
        .bind(("published", change.published.unwrap_or(false)))
        .bind(("set_archived", change.archived.is_some()))
        .bind(("archived", change.archived.unwrap_or(false)))
        .await
        .map_err(AppError::from)?;
    let rows: Vec<PointRow> = response.take(0).map_err(AppError::from)?;
    if rows.is_empty() {
        return Err(AppError::new("website.stale")
            .with("id", id)
            .on_field("version"));
    }
    get(handle, id).await
}

/// Published points of published methods, for the product page.
pub async fn public_points(handle: &Handle) -> Result<Vec<PickupPoint>> {
    let mut response = handle
        .conn()
        .query(
            "SELECT VALUE record::id(id) FROM pickup_point
             WHERE published = true AND archived = false",
        )
        .await
        .map_err(AppError::from)?;
    let ids: Vec<String> = response.take(0).map_err(AppError::from)?;
    let mut points = Vec::new();
    for id in ids {
        let point = get(handle, &id).await?;
        let method = delivery::get(handle, &point.method).await?;
        if method.published && !method.archived {
            points.push(point);
        }
    }
    points.sort_by(|left, right| {
        (&left.method_name, &left.city, &left.name).cmp(&(
            &right.method_name,
            &right.city,
            &right.name,
        ))
    });
    Ok(points)
}

/// Record the place a product page chose for an order. A second choice for
/// the same order replaces the first. A draft point or a draft product is
/// refused. No fee is written.
pub async fn choose(
    handle: &Handle,
    listing_id: &str,
    point_id: &str,
    order_id: &str,
) -> Result<CollectChoice> {
    let order_id = order_of(order_id)?;
    let listing = shop::listing(handle, listing_id).await?;
    if !listing.published || listing.archived {
        return Err(AppError::new("website.collect.no_listing").on_field("listing"));
    }
    let live = public_points(handle).await?;
    let Some(point) = live.into_iter().find(|point| point.id == point_id) else {
        return Err(AppError::new("website.collect.no_point").on_field("point"));
    };
    handle
        .conn()
        .query("DELETE collect_choice WHERE order_id = $order")
        .bind(("order", order_id.clone()))
        .await
        .map_err(AppError::from)?
        .check()
        .map_err(AppError::from)?;
    let id = ids::new_id();
    handle
        .conn()
        .query(
            "CREATE type::record('collect_choice', $id) SET
                 listing = type::record('shop_listing', $listing),
                 point = type::record('pickup_point', $point),
                 order_id = $order",
        )
        .bind(("id", id.clone()))
        .bind(("listing", listing.id))
        .bind(("point", point.id.clone()))
        .bind(("order", order_id.clone()))
        .await
        .map_err(AppError::from)?
        .check()
        .map_err(AppError::from)?;
    Ok(CollectChoice {
        id,
        listing: listing_id.to_string(),
        point: point.id,
        order: order_id,
        name: point.name,
        city: point.city,
        address: point.address,
    })
}

/// What an order shows. No row is an order with nothing chosen.
pub async fn for_order(handle: &Handle, order_id: &str) -> Result<OrderCollect> {
    let order_id = order_id.trim();
    if order_id.is_empty() {
        return Ok(OrderCollect {
            chosen: false,
            point: None,
        });
    }
    let mut response = handle
        .conn()
        .query(
            "SELECT record::id(id) AS id, record::id(listing) AS listing, \
                    record::id(point) AS point, order_id \
             FROM collect_choice WHERE order_id = $order LIMIT 1",
        )
        .bind(("order", order_id.to_string()))
        .await
        .map_err(AppError::from)?;
    let rows: Vec<ChoiceRow> = response.take(0).map_err(AppError::from)?;
    let Some(row) = rows.into_iter().next() else {
        return Ok(OrderCollect {
            chosen: false,
            point: None,
        });
    };
    let point = match get(handle, &row.point).await {
        Ok(point) => point,
        Err(_) => {
            return Ok(OrderCollect {
                chosen: false,
                point: None,
            });
        }
    };
    Ok(OrderCollect {
        chosen: true,
        point: Some(point),
    })
}

/// The order screen's read. The screen names the order `order`.
pub async fn on_order(handle: &Handle, of: OfOrder) -> Result<OrderCollect> {
    for_order(handle, &of.order).await
}

fn point_of(row: PointRow, method_name: String) -> PickupPoint {
    PickupPoint {
        id: row.id,
        method: row.method,
        method_name,
        name: row.name,
        city: row.city,
        address: row.address,
        published: row.published,
        archived: row.archived,
        version: row.version,
    }
}

fn named(raw: &str, field: &'static str, most: usize) -> Result<String> {
    let text = raw.trim().to_string();
    if text.is_empty() {
        return Err(AppError::new("website.blank").on_field(field));
    }
    if text.chars().count() > most {
        return Err(AppError::new("website.too_long").on_field(field));
    }
    Ok(text)
}

fn order_of(raw: &str) -> Result<String> {
    let text = raw.trim().to_string();
    if text.is_empty() {
        return Err(AppError::new("website.collect.no_order").on_field("order"));
    }
    if text.chars().count() > MOST_ORDER {
        return Err(AppError::new("website.too_long").on_field("order"));
    }
    Ok(text)
}
