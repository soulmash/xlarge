//! The public reseller list (spec 179). A listed, active dealer, by the
//! partner's name and city. No map, no price, no credit and no address.

use xlarge_platform::db::Handle;
use xlarge_platform::error::{AppError, Result};
use xlarge_platform::page::{Cursor, Listing, Page};

use crate::model::Reseller;

const RESELLER_FIELDS: &str =
    "record::id(id) AS id, partner.name AS name, partner.city AS city, tier";

/// Listed resellers by name, a page at a time, optionally one city. The city
/// is matched the way a person types it. An empty city is the whole list.
///
/// Archived is the partner's own fact. The published door says whether the
/// partner is still in use, so this module does not read that column, and
/// reads on past the archived ones until the page is full.
pub async fn list(handle: &Handle, city: &str, page: &Page) -> Result<Listing<Reseller>> {
    let city = city.trim().to_string();
    let (mut after, mut after_id) = match page.cursor.as_deref().map(Cursor::decode).transpose()? {
        None => (String::new(), String::new()),
        Some(Cursor {
            sort: Some(name),
            id,
        }) if !id.is_empty() => (name, id),
        Some(_) => return Err(AppError::new("page.bad_cursor").on_field("cursor")),
    };
    let mut open: Vec<Reseller> = Vec::new();
    loop {
        // By hand, not through `page::read`: the name is the partner's, read
        // through the link. The id is the tiebreak between equal names.
        let mut response = handle
            .conn()
            .query(format!(
                "SELECT {RESELLER_FIELDS} FROM dealer
                 WHERE active = true AND listed = true
                   AND ($city = '' OR fn::fold_key(partner.city ?? '') = fn::fold_key($city))
                   AND ($after_id = '' OR partner.name > $after
                        OR (partner.name = $after AND id > type::record('dealer', $after_id)))
                 ORDER BY partner.name, id
                 LIMIT $limit"
            ))
            .bind(("city", city.clone()))
            .bind(("after", after.clone()))
            .bind(("after_id", after_id.clone()))
            .bind(("limit", page.probe()))
            .await
            .map_err(AppError::from)?;
        let rows: Vec<Reseller> = response.take(0).map_err(AppError::from)?;
        let last = rows.len() < page.probe() as usize;
        for row in rows {
            (after, after_id) = (row.name.clone(), row.id.clone());
            if xlarge_module_partners::published::in_use(handle, &row.id).await? {
                open.push(row);
            }
        }
        if last || open.len() >= page.probe() as usize {
            return Ok(Listing::from_probe(open, page, |row| {
                Cursor::at(row.name.clone(), row.id.clone())
            }));
        }
    }
}

/// One listed reseller, or `dealers.not_found` when the card is missing,
/// archived, or not on the list.
pub async fn one(handle: &Handle, id: &str) -> Result<Reseller> {
    let id = id.trim();
    if id.is_empty() {
        return Err(AppError::not_found("dealers.not_found"));
    }
    let mut response = handle
        .conn()
        .query(format!(
            "SELECT {RESELLER_FIELDS} FROM type::record('dealer', $id)
             WHERE active = true AND listed = true"
        ))
        .bind(("id", id.to_string()))
        .await
        .map_err(AppError::from)?;
    let row: Option<Reseller> = response.take(0).map_err(AppError::from)?;
    let Some(row) = row else {
        return Err(AppError::not_found("dealers.not_found"));
    };
    if xlarge_module_partners::published::in_use(handle, &row.id).await? {
        Ok(row)
    } else {
        Err(AppError::not_found("dealers.not_found"))
    }
}
