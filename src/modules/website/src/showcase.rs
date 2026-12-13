//! Public partner pages and customer references (spec 178, B18/B19), and the
//! words a stranger reads at `/partners` and `/references`.

use xlarge_platform::db::Handle;
use xlarge_platform::error::{AppError, Result};
use xlarge_platform::ids;

use crate::model::{CustomerReference, PartnerSave, PublicPartner, ReferenceSave};

const PARTNER_FIELDS: &str = "record::id(id) AS id, name, slug, partner, description, website, \
     logo, published, version";

const REFERENCE_FIELDS: &str = "record::id(id) AS id, name, slug, partner, quote, logo, \
     position, published, version";

fn slug_of(raw: &str) -> Result<String> {
    let slug = raw.trim().to_lowercase();
    let ok = !slug.is_empty()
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

fn checked(raw: &str, most: usize, field: &str) -> Result<String> {
    let text = raw.trim();
    if text.is_empty() || text.chars().count() > most {
        return Err(AppError::new("website.too_long").on_field(field));
    }
    Ok(text.to_string())
}

fn optional(raw: Option<Option<String>>, most: usize, field: &str) -> Result<Option<String>> {
    match raw {
        Some(Some(text)) => {
            let text = text.trim();
            if text.chars().count() > most {
                return Err(AppError::new("website.too_long").on_field(field));
            }
            Ok((!text.is_empty()).then(|| text.to_string()))
        }
        Some(None) => Ok(None),
        None => Ok(None),
    }
}

pub async fn partners(handle: &Handle) -> Result<Vec<PublicPartner>> {
    let mut found = handle
        .conn()
        .query(format!(
            "SELECT {PARTNER_FIELDS} FROM website_partner ORDER BY name"
        ))
        .await
        .map_err(AppError::from)?;
    found.take(0).map_err(AppError::from)
}

pub async fn save_partner(handle: &Handle, input: PartnerSave) -> Result<PublicPartner> {
    let name = checked(&input.name, 200, "name")?;
    let slug = slug_of(&input.slug)?;
    let description = optional(input.description, 10000, "description")?;
    let website = optional(input.website, 500, "website")?;
    let logo = optional(input.logo, 500, "logo")?;
    let published = input.published.unwrap_or(false);
    // A partner's page on the public site leaves the workspace.
    if published {
        xlarge_platform::gate::reached(xlarge_platform::gate::Gate::Outgoing)?;
    }
    if let Some(id) = &input.id {
        let mut found = handle
            .conn()
            .query(format!(
                "UPDATE type::record('website_partner', $id) SET name = $name, slug = $slug,
                     partner = $partner ?? partner, description = $description,
                     website = $website, logo = $logo, published = $published,
                     version = version + 1
                 WHERE version = $version RETURN {PARTNER_FIELDS}"
            ))
            .bind(("id", id.to_string()))
            .bind(("version", input.version))
            .bind(("name", name))
            .bind(("slug", slug))
            .bind(("partner", input.partner))
            .bind(("description", description))
            .bind(("website", website))
            .bind(("logo", logo))
            .bind(("published", published))
            .await
            .map_err(AppError::from)?;
        let rows: Vec<PublicPartner> = found.take(0).map_err(AppError::from)?;
        return rows
            .into_iter()
            .next()
            .ok_or_else(|| AppError::new("website.stale").on_field("version"));
    }
    let id = ids::new_id();
    let mut found = handle
        .conn()
        .query(format!(
            "CREATE type::record('website_partner', $id) SET name = $name, slug = $slug,
                 partner = $partner ?? NONE, description = $description ?? NONE,
                 website = $website ?? NONE, logo = $logo ?? NONE, published = $published
             RETURN {PARTNER_FIELDS}"
        ))
        .bind(("id", id))
        .bind(("name", name))
        .bind(("slug", slug))
        .bind(("partner", input.partner))
        .bind(("description", description))
        .bind(("website", website))
        .bind(("logo", logo))
        .bind(("published", published))
        .await
        .map_err(AppError::from)?;
    found
        .take::<Option<PublicPartner>>(0)
        .map_err(AppError::from)?
        .ok_or_else(|| AppError::internal("website.not_created"))
}

pub async fn references(handle: &Handle) -> Result<Vec<CustomerReference>> {
    let mut found = handle
        .conn()
        .query(format!(
            "SELECT {REFERENCE_FIELDS} FROM customer_reference ORDER BY position, name"
        ))
        .await
        .map_err(AppError::from)?;
    found.take(0).map_err(AppError::from)
}

pub async fn save_reference(handle: &Handle, input: ReferenceSave) -> Result<CustomerReference> {
    let name = checked(&input.name, 200, "name")?;
    let slug = slug_of(&input.slug)?;
    let quote = checked(&input.quote, 10000, "quote")?;
    let logo = optional(input.logo, 500, "logo")?;
    let position = input.position.unwrap_or(0).max(0);
    let published = input.published.unwrap_or(false);
    // A customer's words on the public site leave the workspace.
    if published {
        xlarge_platform::gate::reached(xlarge_platform::gate::Gate::Outgoing)?;
    }
    if let Some(id) = &input.id {
        let mut found = handle
            .conn()
            .query(format!(
                "UPDATE type::record('customer_reference', $id) SET name = $name, slug = $slug,
                     partner = $partner ?? partner, quote = $quote, logo = $logo,
                     position = $position, published = $published, version = version + 1
                 WHERE version = $version RETURN {REFERENCE_FIELDS}"
            ))
            .bind(("id", id.to_string()))
            .bind(("version", input.version))
            .bind(("name", name))
            .bind(("slug", slug))
            .bind(("partner", input.partner))
            .bind(("quote", quote))
            .bind(("logo", logo))
            .bind(("position", position))
            .bind(("published", published))
            .await
            .map_err(AppError::from)?;
        let rows: Vec<CustomerReference> = found.take(0).map_err(AppError::from)?;
        return rows
            .into_iter()
            .next()
            .ok_or_else(|| AppError::new("website.stale").on_field("version"));
    }
    let id = ids::new_id();
    let mut found = handle
        .conn()
        .query(format!(
            "CREATE type::record('customer_reference', $id) SET name = $name, slug = $slug,
                 partner = $partner ?? NONE, quote = $quote, logo = $logo ?? NONE,
                 position = $position, published = $published
             RETURN {REFERENCE_FIELDS}"
        ))
        .bind(("id", id))
        .bind(("name", name))
        .bind(("slug", slug))
        .bind(("partner", input.partner))
        .bind(("quote", quote))
        .bind(("logo", logo))
        .bind(("position", position))
        .bind(("published", published))
        .await
        .map_err(AppError::from)?;
    found
        .take::<Option<CustomerReference>>(0)
        .map_err(AppError::from)?
        .ok_or_else(|| AppError::internal("website.not_created"))
}

pub async fn public_partners(handle: &Handle) -> Result<Vec<PublicPartner>> {
    let mut found = handle
        .conn()
        .query(format!(
            "SELECT {PARTNER_FIELDS} FROM website_partner WHERE published = true ORDER BY name"
        ))
        .await
        .map_err(AppError::from)?;
    found.take(0).map_err(AppError::from)
}

pub async fn public_partner(handle: &Handle, slug: &str) -> Result<Option<PublicPartner>> {
    let mut found = handle
        .conn()
        .query(format!(
            "SELECT {PARTNER_FIELDS} FROM website_partner
             WHERE slug_key = fn::fold_key($slug) AND published = true LIMIT 1"
        ))
        .bind(("slug", slug.trim().to_lowercase()))
        .await
        .map_err(AppError::from)?;
    found.take(0).map_err(AppError::from)
}

pub async fn public_references(handle: &Handle) -> Result<Vec<CustomerReference>> {
    let mut found = handle
        .conn()
        .query(format!(
            "SELECT {REFERENCE_FIELDS} FROM customer_reference
             WHERE published = true ORDER BY position, name"
        ))
        .await
        .map_err(AppError::from)?;
    found.take(0).map_err(AppError::from)
}

pub async fn public_paths(handle: &Handle) -> Result<Vec<String>> {
    let partners = public_partners(handle).await?;
    let references = public_references(handle).await?;
    let mut paths = Vec::new();
    if !partners.is_empty() {
        paths.push("/partners".to_string());
        paths.extend(partners.iter().map(|one| format!("/partners/{}", one.slug)));
    }
    if !references.is_empty() {
        paths.push("/references".to_string());
    }
    Ok(paths)
}
