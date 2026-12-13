//! How this workspace's printed pages look.
//!
//! One thing so far, and it is the one a customer notices first: the
//! workspace's own logo, at the top of every page this product prints. A
//! laboratory sending a report on a page with somebody else's name on it is
//! not sending its own report.
//!
//! One row at a fixed id, so that "the workspace's logo" is a lookup rather
//! than a search that can come back with two answers. The picture itself is an
//! attachment like any other, in this workspace's own file store, so a takeout
//! carries it and a restore puts it back without anything special being
//! written for it.

use serde::{Deserialize, Serialize};
use surrealdb::types::SurrealValue;

use crate::context::Ctx;
use crate::db::Handle;
use crate::error::{AppError, Result};
use crate::files::Store;

/// The one row, by name. A record id and not a query.
const ROW: &str = "branding:workspace";

#[derive(Debug, Clone, Default, Serialize, Deserialize, SurrealValue)]
#[serde(rename_all = "camelCase")]
pub struct Branding {
    /// The attachment that holds the picture, or nothing at all.
    pub logo: Option<String>,
    pub logo_name: Option<String>,
}

/// What this workspace has set. A workspace that has set nothing answers with
/// nothing rather than with a refusal: having no logo is an ordinary state.
pub async fn get(handle: &Handle) -> Result<Branding> {
    let mut response = handle
        .conn()
        .query(
            "SELECT IF logo = NONE THEN NONE ELSE record::id(logo) END AS logo,
                    IF logo = NONE THEN NONE ELSE logo.name END AS logo_name
             FROM branding:workspace",
        )
        .await
        .map_err(AppError::from)?;
    let found: Option<Branding> = response.take(0).map_err(AppError::from)?;
    Ok(found.unwrap_or_default())
}

/// Put a picture at the top of this workspace's pages.
///
/// The attachment has already been uploaded by the time this runs — a `file`
/// box sends the id, not the bytes — so what this does is point at it.
pub async fn set_logo(ctx: &Ctx, attachment: &str) -> Result<Branding> {
    // Read it first, so that an id nobody has is refused by name rather than
    // by a record link failing somewhere underneath.
    let found = crate::files::get(ctx.handle(), attachment).await?;
    if !found.content_type.starts_with("image/") {
        return Err(AppError::new("branding.not_a_picture")
            .with("type", &found.content_type)
            .on_field("logo"));
    }
    // The answer is read, not thrown away: a statement whose result nobody
    // looks at is a statement that can fail quietly, and this one is the
    // difference between a workspace's own paper and somebody else's.
    let mut response = ctx
        .handle()
        .conn()
        .query(
            "UPSERT branding:workspace SET
                 logo = type::record('attachment', $logo),
                 updated_at = time::now(), updated_by = $by",
        )
        .bind(("logo", attachment.to_string()))
        .bind(("by", ctx.principal().user.clone()))
        .await
        .map_err(AppError::from)?;
    let written: Vec<serde_json::Value> = response.take(0).map_err(AppError::from)?;
    if written.is_empty() {
        return Err(AppError::internal("branding.not_saved"));
    }
    get(ctx.handle()).await
}

/// The picture itself, for whatever is about to print a page.
///
/// `None` rather than an error at every step: a workspace with no logo, a row
/// pointing at an attachment somebody has since removed, and a file store that
/// cannot find the bytes all mean the same thing to a page being printed —
/// print it without one. A report that refuses to print because of its
/// letterhead is worse than a report with no letterhead.
pub async fn logo_bytes(handle: &Handle, store: &Store) -> Option<Vec<u8>> {
    let id = get(handle).await.ok()?.logo?;
    // The workspace's logo, whichever company uploaded it.
    match crate::files::read_linked(handle, store, &id).await {
        Ok((_, bytes)) => Some(bytes),
        Err(err) => {
            tracing::warn!(error = ?err, "the workspace's logo could not be read; printing without it");
            None
        }
    }
}

/// The fixed row, named once so a reader can find it.
pub fn row() -> &'static str {
    ROW
}
