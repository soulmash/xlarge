//! A job posting (spec 179, gap B28). The page shows a position and a
//! description. A visitor applies on the site, which writes the applicant in
//! recruitment. This module stores that opening's id as text and does not
//! call recruitment. A draft is not on the page. No file is asked.

use xlarge_platform::db::Handle;
use xlarge_platform::error::{AppError, Result};
use xlarge_platform::ids;

use crate::model::{NewPosting, Posting, PostingChange};

const MOST_POSITION: usize = 200;
const MOST_DESCRIPTION: usize = 4_000;
const MOST_OPENING: usize = 40;

const FIELDS: &str = "record::id(id) AS id, position, slug, description, opening, published, \
     archived, version";

/// Add a posting. It stays unpublished until somebody publishes it.
pub async fn create_posting(handle: &Handle, input: NewPosting) -> Result<Posting> {
    let position = limited(&input.position, "position", MOST_POSITION)?;
    let slug = address(&input.slug)?;
    let description = described(input.description)?;
    let opening = opening_id(&input.opening)?;
    let id = ids::new_id();
    handle
        .conn()
        .query(
            "CREATE type::record('job_posting', $id) SET
                 position = $position, slug = $slug, description = $description,
                 opening = $opening",
        )
        .bind(("id", id.clone()))
        .bind(("position", position))
        .bind(("slug", slug))
        .bind(("description", description))
        .bind(("opening", opening))
        .await
        .map_err(translate)?
        .check()
        .map_err(translate)?;
    posting(handle, &id).await
}

pub async fn posting(handle: &Handle, id: &str) -> Result<Posting> {
    let mut response = handle
        .conn()
        .query(format!(
            "SELECT {FIELDS} FROM type::record('job_posting', $id)"
        ))
        .bind(("id", id.to_string()))
        .await
        .map_err(AppError::from)?;
    let row: Option<Posting> = response.take(0).map_err(AppError::from)?;
    row.ok_or_else(|| AppError::not_found("website.not_found"))
}

pub async fn update_posting(handle: &Handle, id: &str, change: PostingChange) -> Result<Posting> {
    // Putting a posting on the public site leaves the workspace.
    if change.published == Some(true) {
        xlarge_platform::gate::reached(xlarge_platform::gate::Gate::Outgoing)?;
    }
    let position = change
        .position
        .as_deref()
        .map(|position| limited(position, "position", MOST_POSITION))
        .transpose()?;
    let set_description = change.description.is_some();
    let description = change.description.map(described).transpose()?.flatten();
    let opening = change.opening.as_deref().map(opening_id).transpose()?;
    let mut response = handle
        .conn()
        .query(format!(
            "UPDATE type::record('job_posting', $id)
             SET position = IF $set_position THEN $position ELSE position END,
                 description = IF $set_description THEN $description ELSE description END,
                 opening = IF $set_opening THEN $opening ELSE opening END,
                 published = IF $set_published THEN $published ELSE published END,
                 archived = IF $set_archived THEN $archived ELSE archived END,
                 version = version + 1
             WHERE version = $version
             RETURN {FIELDS}"
        ))
        .bind(("id", id.to_string()))
        .bind(("version", change.version))
        .bind(("set_position", position.is_some()))
        .bind(("position", position.unwrap_or_default()))
        .bind(("set_description", set_description))
        .bind(("description", description.clone()))
        .bind(("set_opening", opening.is_some()))
        .bind(("opening", opening.unwrap_or_default()))
        .bind(("set_published", change.published.is_some()))
        .bind(("published", change.published.unwrap_or(false)))
        .bind(("set_archived", change.archived.is_some()))
        .bind(("archived", change.archived.unwrap_or(false)))
        .await
        .map_err(translate)?;
    let rows: Vec<Posting> = response.take(0).map_err(translate)?;
    rows.into_iter().next().ok_or_else(|| stale(id))
}

/// Postings a visitor may open, in address order.
pub async fn postings(handle: &Handle) -> Result<Vec<Posting>> {
    let mut response = handle
        .conn()
        .query(format!(
            "SELECT {FIELDS} FROM job_posting
             WHERE published = true AND archived = false
             ORDER BY slug
             LIMIT 200"
        ))
        .await
        .map_err(AppError::from)?;
    response.take(0).map_err(AppError::from)
}

/// One published posting. A draft is absent.
pub async fn one(handle: &Handle, slug: &str) -> Result<Option<Posting>> {
    let mut response = handle
        .conn()
        .query(format!(
            "SELECT {FIELDS} FROM job_posting
             WHERE slug_key = fn::fold_key($slug)
               AND published = true AND archived = false
             LIMIT 1"
        ))
        .bind(("slug", slug.to_string()))
        .await
        .map_err(AppError::from)?;
    let rows: Vec<Posting> = response.take(0).map_err(AppError::from)?;
    Ok(rows.into_iter().next())
}

/// `/jobs` and each published posting.
pub async fn public_paths(handle: &Handle) -> Result<Vec<String>> {
    let mut paths = vec!["/jobs".to_string()];
    for row in postings(handle).await? {
        paths.push(format!("/jobs/{}", row.slug));
    }
    Ok(paths)
}

fn opening_id(raw: &str) -> Result<String> {
    let text = raw.trim().to_string();
    if text.is_empty() {
        return Err(AppError::new("website.blank").on_field("opening"));
    }
    if text.chars().count() > MOST_OPENING || text.len() > MOST_OPENING {
        return Err(AppError::new("website.too_long").on_field("opening"));
    }
    if !text
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
    {
        return Err(AppError::new("website.blank").on_field("opening"));
    }
    Ok(text)
}

fn limited(raw: &str, field: &str, max: usize) -> Result<String> {
    let text = raw.trim().to_string();
    if text.is_empty() {
        return Err(AppError::new("website.blank").on_field(field));
    }
    if text.chars().count() > max || text.len() > max {
        return Err(AppError::new("website.too_long").on_field(field));
    }
    Ok(text)
}

fn described(value: Option<String>) -> Result<Option<String>> {
    let Some(text) = value else {
        return Ok(None);
    };
    let text = text.trim().to_string();
    if text.is_empty() {
        return Ok(None);
    }
    if text.chars().count() > MOST_DESCRIPTION || text.len() > MOST_DESCRIPTION {
        return Err(AppError::new("website.too_long").on_field("description"));
    }
    Ok(Some(text))
}

fn address(raw: &str) -> Result<String> {
    let slug = raw.trim().to_ascii_lowercase();
    let ok = !slug.is_empty()
        && slug.len() <= 80
        && !slug.starts_with('-')
        && !slug.ends_with('-')
        && !slug.contains("--")
        && slug
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-');
    if ok {
        Ok(slug)
    } else {
        Err(AppError::new("website.bad_slug").on_field("slug"))
    }
}

fn stale(id: &str) -> AppError {
    AppError::new("website.stale")
        .with("id", id)
        .on_field("version")
}

fn translate(err: surrealdb::Error) -> AppError {
    let mapped = AppError::from(err);
    if mapped.code == "db.duplicate"
        && mapped.params.get("index").map(String::as_str) == Some("job_posting_slug")
    {
        return AppError::conflict("website.address_taken").on_field("slug");
    }
    mapped
}
