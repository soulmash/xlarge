//! The public reseller list (spec 179). A listed, active dealer, by the
//! partner's name and city. No map, no price, no credit and no address.

use xlarge_platform::db::Handle;
use xlarge_platform::error::{AppError, Result};

use crate::model::Reseller;

const RESELLER_FIELDS: &str =
    "record::id(id) AS id, partner.name AS name, partner.city AS city, tier";

/// Listed resellers, optionally one city. The city is matched the way a
/// person types it. An empty city is the whole list.
pub async fn list(handle: &Handle, city: &str) -> Result<Vec<Reseller>> {
    let city = city.trim().to_string();
    let mut response = handle
        .conn()
        .query(format!(
            "SELECT {RESELLER_FIELDS} FROM dealer
             WHERE active = true AND listed = true
               AND ($city = '' OR fn::fold_key(partner.city ?? '') = fn::fold_key($city))
             ORDER BY partner.name, id
             LIMIT 500"
        ))
        .bind(("city", city))
        .await
        .map_err(AppError::from)?;
    let rows: Vec<Reseller> = response.take(0).map_err(AppError::from)?;
    // Archived is the partner's own fact. The published door says whether
    // the partner is still in use, so this module does not read that column.
    let mut open = Vec::new();
    for row in rows {
        if xlarge_module_partners::published::in_use(handle, &row.id).await? {
            open.push(row);
        }
    }
    Ok(open)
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
