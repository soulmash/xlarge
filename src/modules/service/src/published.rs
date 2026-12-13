//! What another module may ask of a job, without reading its table.
//!
//! The question is whether an account is the technician on a job that is
//! not cancelled, for the same item. The item is the job's own words, or
//! the name or code of a line it used. Absent is `false`: the caller
//! decides what a match means.

use serde::Deserialize;
use surrealdb::types::SurrealValue;
use xlarge_platform::company;
use xlarge_platform::db::Handle;
use xlarge_platform::error::{AppError, Result};

use crate::model::Used;

#[derive(Debug, Deserialize, SurrealValue)]
struct Named {
    description: String,
    used: Vec<Used>,
}

/// Whether `user` is the technician on a job that is not cancelled and that
/// names `item`. An empty item matches nothing. A bad account id is an error.
pub async fn named_on_item(handle: &Handle, user: &str, item: &str) -> Result<bool> {
    let wanted = fold(item);
    if wanted.is_empty() {
        return Ok(false);
    }
    let (open, companies) = company::bound(handle);
    let mut response = handle
        .company_read()
        .conn()
        .query(format!(
            "SELECT description, used FROM service_job
             WHERE technician = type::record('app_user', $user)
               AND state != 'cancelled' {}",
            company::READ_AND
        ))
        .bind(("user", user.to_string()))
        .bind(("xl_open", open))
        .bind(("xl_companies", companies))
        .await
        .map_err(AppError::from)?;
    let rows: Vec<Named> = response.take(0).map_err(AppError::from)?;
    Ok(rows.iter().any(|row| names(row, &wanted)))
}

fn names(row: &Named, wanted: &str) -> bool {
    if fold(&row.description) == wanted {
        return true;
    }
    row.used.iter().any(|line| {
        fold(&line.name) == wanted || line.sku.as_deref().is_some_and(|sku| fold(sku) == wanted)
    })
}

/// The product's fold: Turkish dotted and dotless I mapped the way
/// `fn::fold_key` maps them, then Unicode lowercase, with spaces collapsed.
fn fold(text: &str) -> String {
    // turkish-on-purpose: Turkish case folding maps these letters to ASCII i.
    let mapped = text.trim().replace('İ', "I").replace('ı', "i");
    let mut out = String::new();
    let mut gap = false;
    for ch in mapped.chars() {
        if ch.is_whitespace() {
            if !out.is_empty() {
                gap = true;
            }
            continue;
        }
        if gap {
            out.push(' ');
            gap = false;
        }
        out.extend(ch.to_lowercase());
    }
    out
}
