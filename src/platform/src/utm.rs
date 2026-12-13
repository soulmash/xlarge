//! Where a lead, a quote or an order came from (spec 178).
//!
//! Source, medium and campaign, one row per record. A later record can take
//! the earlier one's. Nothing of who arrived is stored.

use serde::{Deserialize, Serialize};
use surrealdb::types::SurrealValue;

use crate::db::Handle;
use crate::error::{AppError, Result};

/// The three a campaign names. An empty one is not stored.
#[derive(Debug, Clone, Default, Serialize, Deserialize, SurrealValue)]
pub struct Capture {
    pub source: Option<String>,
    pub medium: Option<String>,
    pub campaign: Option<String>,
}

impl Capture {
    pub fn is_empty(&self) -> bool {
        self.source.is_none() && self.medium.is_none() && self.campaign.is_none()
    }
}

fn kind_of(kind: &str) -> Result<()> {
    if matches!(kind, "lead" | "quote" | "order") {
        Ok(())
    } else {
        Err(AppError::new("utm.unknown_kind").on_field("kind"))
    }
}

fn label(raw: Option<String>, field: &str) -> Result<Option<String>> {
    let Some(text) = crate::wire::tidy(raw) else {
        return Ok(None);
    };
    if text.chars().count() > 80 || text.chars().any(char::is_control) {
        return Err(AppError::new("utm.not_a_label").on_field(field));
    }
    Ok(Some(text))
}

/// Trim the three. An empty string is nothing. Too long, or a line break, is refused.
pub fn capture(
    source: Option<String>,
    medium: Option<String>,
    campaign: Option<String>,
) -> Result<Capture> {
    Ok(Capture {
        source: label(source, "source")?,
        medium: label(medium, "medium")?,
        campaign: label(campaign, "campaign")?,
    })
}

/// The write, for a caller that commits it beside its own records. The caller
/// binds `row`, `kind`, `ref`, `source`, `medium` and `campaign`.
pub fn remember_statement() -> &'static str {
    "UPSERT type::record('record_utm', $row) SET
         kind = $kind, ref = $ref,
         source = $source, medium = $medium, campaign = $campaign"
}

/// Keep the three on this record. All three empty writes nothing.
pub async fn remember(handle: &Handle, kind: &str, id: &str, parts: Capture) -> Result<()> {
    let parts = capture(parts.source, parts.medium, parts.campaign)?;
    if parts.is_empty() {
        return Ok(());
    }
    kind_of(kind)?;
    if id.is_empty() || id.chars().count() > 80 {
        return Err(AppError::new("utm.not_a_label").on_field("ref"));
    }
    handle
        .conn()
        .query(
            "UPSERT type::record('record_utm', $row) SET
                 kind = $kind, ref = $ref,
                 source = $source, medium = $medium, campaign = $campaign",
        )
        .bind(("row", format!("{kind}_{id}")))
        .bind(("kind", kind.to_string()))
        .bind(("ref", id.to_string()))
        .bind(("source", parts.source))
        .bind(("medium", parts.medium))
        .bind(("campaign", parts.campaign))
        .await
        .map_err(AppError::from)?
        .check()
        .map_err(AppError::from)?;
    Ok(())
}

/// What was kept for this record, if anything.
pub async fn of(handle: &Handle, kind: &str, id: &str) -> Result<Option<Capture>> {
    kind_of(kind)?;
    let mut response = handle
        .conn()
        .query(
            "SELECT source, medium, campaign FROM record_utm
             WHERE kind = $kind AND ref = $ref LIMIT 1",
        )
        .bind(("kind", kind.to_string()))
        .bind(("ref", id.to_string()))
        .await
        .map_err(AppError::from)?;
    let rows: Vec<Capture> = response.take(0).map_err(AppError::from)?;
    Ok(rows.into_iter().next())
}

/// Give the next record the earlier one's campaign. Nothing there is nothing to copy.
pub async fn copy(
    handle: &Handle,
    from_kind: &str,
    from_id: &str,
    to_kind: &str,
    to_id: &str,
) -> Result<()> {
    let Some(found) = of(handle, from_kind, from_id).await? else {
        return Ok(());
    };
    remember(handle, to_kind, to_id, found).await
}
