//! Partner levels and the price list each one brings (spec 191, round 3).
//!
//! A customer carries at most one level. The level names a price list, and
//! that list replaces the default list for that customer. Which rule wins is
//! decided in `prices`: a rule for this customer, then the level's list, then
//! the default list, then the product's list price. A dealer tier is not read
//! here.
//!
//! The public page lists only customers the workspace marked public, grouped
//! by level.

use serde::{Deserialize, Serialize};
use surrealdb::types::SurrealValue;
use xlarge_platform::context::Ctx;
use xlarge_platform::db::Handle;
use xlarge_platform::error::{AppError, Result};
use xlarge_platform::registry::{ActionDef, ActionKind};
use xlarge_platform::{ids, wire};

use crate::actions;

const LIST_FIELDS: &str = "record::id(id) AS id, name, version";
const LEVEL_FIELDS: &str = "record::id(id) AS id, name, \
     record::id(price_list) AS price_list, sequence, version";
const CUSTOMER_FIELDS: &str = "record::id(partner) AS partner, \
     record::id(level) AS level, public, version";

/// A named price list. Rules with no list stay on the default list.
#[derive(Debug, Clone, Serialize, Deserialize, SurrealValue)]
#[serde(rename_all = "camelCase")]
pub struct PriceList {
    pub id: String,
    pub name: String,
    pub version: i64,
}

/// A level any customer may carry, and the price list it brings.
#[derive(Debug, Clone, Serialize, Deserialize, SurrealValue)]
#[serde(rename_all = "camelCase")]
pub struct PartnerLevel {
    pub id: String,
    pub name: String,
    pub price_list: String,
    pub sequence: i64,
    pub version: i64,
}

/// The one level a customer carries, and whether the public page shows them.
#[derive(Debug, Clone, Serialize, Deserialize, SurrealValue)]
#[serde(rename_all = "camelCase")]
pub struct CustomerLevel {
    pub partner: String,
    pub level: String,
    pub public: bool,
    pub version: i64,
}

/// A price list saved whole: create when `id` is empty, otherwise replace it.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PriceListChange {
    #[serde(default)]
    pub id: Option<String>,
    #[serde(default)]
    pub version: Option<i64>,
    pub name: String,
}

/// A partner level saved whole.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PartnerLevelChange {
    #[serde(default)]
    pub id: Option<String>,
    #[serde(default)]
    pub version: Option<i64>,
    pub name: String,
    pub price_list: String,
    #[serde(default)]
    pub sequence: i64,
}

/// Put this customer on a level. One row per customer; the id is the partner.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CustomerLevelChange {
    pub partner: String,
    pub level: String,
    #[serde(default)]
    pub public: bool,
    #[serde(default)]
    pub version: Option<i64>,
}

/// One level on the public page, and the customers shown under it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LevelGroup {
    pub id: String,
    pub name: String,
    pub partners: Vec<NamedPartner>,
}

/// A customer the public page may name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NamedPartner {
    pub id: String,
    pub name: String,
}

#[derive(Debug, Clone, Deserialize, SurrealValue)]
struct PublicRow {
    partner: String,
    name: String,
    level: String,
    level_name: String,
    sequence: i64,
}

fn bare(value: &str, prefix: &str) -> String {
    value.trim().trim_start_matches(prefix).to_string()
}

fn a_name(value: &str, code: &str) -> Result<String> {
    let name = value.trim();
    if name.is_empty() || name.chars().count() > 80 {
        return Err(AppError::new(code).on_field("name"));
    }
    Ok(name.to_string())
}

async fn one_list(handle: &Handle, id: &str) -> Result<Option<PriceList>> {
    let mut response = handle
        .conn()
        .query(format!(
            "SELECT {LIST_FIELDS} FROM type::record('sale_price_list', $id)"
        ))
        .bind(("id", id.to_string()))
        .await
        .map_err(AppError::from)?;
    let found: Vec<PriceList> = response.take(0).map_err(AppError::from)?;
    Ok(found.into_iter().next())
}

async fn one_level(handle: &Handle, id: &str) -> Result<Option<PartnerLevel>> {
    let mut response = handle
        .conn()
        .query(format!(
            "SELECT {LEVEL_FIELDS} FROM type::record('sale_partner_level', $id)"
        ))
        .bind(("id", id.to_string()))
        .await
        .map_err(AppError::from)?;
    let found: Vec<PartnerLevel> = response.take(0).map_err(AppError::from)?;
    Ok(found.into_iter().next())
}

async fn one_customer(handle: &Handle, partner: &str) -> Result<Option<CustomerLevel>> {
    let mut response = handle
        .conn()
        .query(format!(
            "SELECT {CUSTOMER_FIELDS} FROM type::record('sale_customer_level', $id)"
        ))
        .bind(("id", partner.to_string()))
        .await
        .map_err(AppError::from)?;
    let found: Vec<CustomerLevel> = response.take(0).map_err(AppError::from)?;
    Ok(found.into_iter().next())
}

/// The price list id, or `sales.no_such_price_list` when it is not there.
pub(crate) async fn require_list(handle: &Handle, id: &str) -> Result<String> {
    one_list(handle, id)
        .await?
        .map(|row| row.id)
        .ok_or_else(|| AppError::not_found("sales.no_such_price_list").on_field("price_list"))
}

async fn require_level(handle: &Handle, id: &str) -> Result<String> {
    one_level(handle, id)
        .await?
        .map(|row| row.id)
        .ok_or_else(|| AppError::not_found("sales.no_such_partner_level").on_field("level"))
}

/// The price list this customer's partner level brings, if they have one.
pub(crate) async fn list_of(handle: &Handle, partner: &str) -> Result<Option<String>> {
    let mut response = handle
        .conn()
        .query(
            "SELECT VALUE record::id(level.price_list) FROM sale_customer_level
             WHERE partner = type::record('partner', $partner)",
        )
        .bind(("partner", partner.to_string()))
        .await
        .map_err(AppError::from)?;
    let found: Vec<Option<String>> = response.take(0).map_err(AppError::from)?;
    Ok(found.into_iter().flatten().next())
}

pub async fn save_price_list(ctx: &Ctx, input: PriceListChange) -> Result<PriceList> {
    let handle = ctx.handle();
    let name = a_name(&input.name, "sales.price_list_name")?;
    let id = match wire::tidy(input.id.clone()) {
        None => {
            let id = ids::new_id();
            handle
                .conn()
                .query("CREATE type::record('sale_price_list', $id) SET name = $name, version = 1")
                .bind(("id", id.clone()))
                .bind(("name", name))
                .await
                .map_err(AppError::from)?
                .check()
                .map_err(AppError::from)?;
            id
        }
        Some(id) => {
            let id = bare(&id, "sale_price_list:");
            let version = input
                .version
                .ok_or_else(|| AppError::new("field.required").on_field("version"))?;
            if one_list(handle, &id).await?.is_none() {
                return Err(AppError::not_found("sales.no_such_price_list").on_field("id"));
            }
            let mut response = handle
                .conn()
                .query(
                    "UPDATE type::record('sale_price_list', $id) SET name = $name,
                         version = version + 1
                     WHERE version = $version
                     RETURN VALUE record::id(id)",
                )
                .bind(("id", id.clone()))
                .bind(("name", name))
                .bind(("version", version))
                .await
                .map_err(AppError::from)?;
            let changed: Vec<String> = response.take(0).map_err(AppError::from)?;
            actions::moved(&changed)?;
            id
        }
    };
    one_list(handle, &id)
        .await?
        .ok_or_else(|| AppError::not_found("sales.no_such_price_list"))
}

pub async fn save_partner_level(ctx: &Ctx, input: PartnerLevelChange) -> Result<PartnerLevel> {
    let handle = ctx.handle();
    let name = a_name(&input.name, "sales.partner_level_name")?;
    if input.sequence < 0 {
        return Err(AppError::new("sales.partner_level_sequence").on_field("sequence"));
    }
    let price_list = require_list(handle, &bare(&input.price_list, "sale_price_list:")).await?;
    let id = match wire::tidy(input.id.clone()) {
        None => {
            let id = ids::new_id();
            handle
                .conn()
                .query(
                    "CREATE type::record('sale_partner_level', $id) SET
                         name = $name,
                         price_list = type::record('sale_price_list', $price_list),
                         sequence = $sequence,
                         version = 1",
                )
                .bind(("id", id.clone()))
                .bind(("name", name))
                .bind(("price_list", price_list))
                .bind(("sequence", input.sequence))
                .await
                .map_err(AppError::from)?
                .check()
                .map_err(AppError::from)?;
            id
        }
        Some(id) => {
            let id = bare(&id, "sale_partner_level:");
            let version = input
                .version
                .ok_or_else(|| AppError::new("field.required").on_field("version"))?;
            if one_level(handle, &id).await?.is_none() {
                return Err(AppError::not_found("sales.no_such_partner_level").on_field("id"));
            }
            let mut response = handle
                .conn()
                .query(
                    "UPDATE type::record('sale_partner_level', $id) SET
                         name = $name,
                         price_list = type::record('sale_price_list', $price_list),
                         sequence = $sequence,
                         version = version + 1
                     WHERE version = $version
                     RETURN VALUE record::id(id)",
                )
                .bind(("id", id.clone()))
                .bind(("name", name))
                .bind(("price_list", price_list))
                .bind(("sequence", input.sequence))
                .bind(("version", version))
                .await
                .map_err(AppError::from)?;
            let changed: Vec<String> = response.take(0).map_err(AppError::from)?;
            actions::moved(&changed)?;
            id
        }
    };
    one_level(handle, &id)
        .await?
        .ok_or_else(|| AppError::not_found("sales.no_such_partner_level"))
}

pub async fn set_customer_level(ctx: &Ctx, input: CustomerLevelChange) -> Result<CustomerLevel> {
    let handle = ctx.handle();
    let partner = actions::customer_named(handle, &bare(&input.partner, "partner:")).await?;
    let level = require_level(handle, &bare(&input.level, "sale_partner_level:")).await?;
    match one_customer(handle, &partner).await? {
        None => {
            handle
                .conn()
                .query(
                    "CREATE type::record('sale_customer_level', $partner) SET
                         partner = type::record('partner', $partner),
                         level = type::record('sale_partner_level', $level),
                         public = $public,
                         version = 1",
                )
                .bind(("partner", partner.clone()))
                .bind(("level", level))
                .bind(("public", input.public))
                .await
                .map_err(AppError::from)?
                .check()
                .map_err(AppError::from)?;
        }
        Some(_) => {
            let version = input
                .version
                .ok_or_else(|| AppError::new("field.required").on_field("version"))?;
            let mut response = handle
                .conn()
                .query(
                    "UPDATE type::record('sale_customer_level', $partner) SET
                         level = type::record('sale_partner_level', $level),
                         public = $public,
                         version = version + 1
                     WHERE version = $version
                     RETURN VALUE record::id(id)",
                )
                .bind(("partner", partner.clone()))
                .bind(("level", level))
                .bind(("public", input.public))
                .bind(("version", version))
                .await
                .map_err(AppError::from)?;
            let changed: Vec<String> = response.take(0).map_err(AppError::from)?;
            actions::moved(&changed)?;
        }
    }
    one_customer(handle, &partner)
        .await?
        .ok_or_else(|| AppError::not_found("sales.no_such_customer_level"))
}

/// Customers marked public, grouped by level, earliest level first.
pub async fn partner_groups(handle: &Handle) -> Result<Vec<LevelGroup>> {
    let mut response = handle
        .conn()
        .query(
            "SELECT record::id(partner) AS partner, partner.name AS name,
                    record::id(level) AS level, level.name AS level_name,
                    level.sequence AS sequence
             FROM sale_customer_level
             WHERE public = true
             ORDER BY sequence, level_name, name",
        )
        .await
        .map_err(AppError::from)?;
    let rows: Vec<PublicRow> = response.take(0).map_err(AppError::from)?;
    let mut groups: Vec<LevelGroup> = Vec::new();
    for row in rows {
        if groups.last().is_none_or(|group| group.id != row.level) {
            groups.push(LevelGroup {
                id: row.level,
                name: row.level_name,
                partners: Vec::new(),
            });
        }
        groups
            .last_mut()
            .expect("a group was just pushed")
            .partners
            .push(NamedPartner {
                id: row.partner,
                name: row.name,
            });
    }
    Ok(groups)
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// The public "our partners" section, grouped by level. An empty list is no
/// section, so a page with only the showcase list stays as it was.
pub fn groups_html(title: &str, groups: &[LevelGroup]) -> String {
    if groups.is_empty() {
        return String::new();
    }
    let mut body = format!("<section><h2>{}</h2>", escape(title));
    for group in groups {
        body.push_str(&format!("<h3>{}</h3><ul>", escape(&group.name)));
        for partner in &group.partners {
            body.push_str(&format!("<li>{}</li>", escape(&partner.name)));
        }
        body.push_str("</ul>");
    }
    body.push_str("</section>");
    body
}

pub fn definitions() -> Vec<ActionDef> {
    vec![
        ActionDef {
            name: "sales.save_price_list",
            permission: "sales.write",
            kind: ActionKind::Write,
            confirm: false,
            script_safe: false,
            summary: "Save a price list a partner level can bring",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let input: PriceListChange = wire::read(input)?;
                    actions::out(save_price_list(&ctx, input).await?)
                })
            },
        },
        ActionDef {
            name: "sales.save_partner_level",
            permission: "sales.write",
            kind: ActionKind::Write,
            confirm: false,
            script_safe: false,
            summary: "Save a partner level and the price list it brings",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let input: PartnerLevelChange = wire::read(input)?;
                    actions::out(save_partner_level(&ctx, input).await?)
                })
            },
        },
        ActionDef {
            name: "sales.set_customer_level",
            permission: "sales.write",
            kind: ActionKind::Write,
            confirm: false,
            script_safe: false,
            summary: "Put a customer on one partner level, and say if the public page shows them",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let input: CustomerLevelChange = wire::read(input)?;
                    actions::out(set_customer_level(&ctx, input).await?)
                })
            },
        },
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_public_page_groups_partners_by_level_and_escapes_the_name() {
        let html = groups_html(
            "Partners by level",
            &[LevelGroup {
                id: "gold".into(),
                name: "Gold".into(),
                partners: vec![NamedPartner {
                    id: "deniz".into(),
                    name: "Deniz & Co <lab>".into(),
                }],
            }],
        );
        assert!(html.contains("<h2>Partners by level</h2>"));
        assert!(html.contains("<h3>Gold</h3>"));
        assert!(html.contains("<li>Deniz &amp; Co &lt;lab&gt;</li>"));
        assert_eq!(groups_html("Partners by level", &[]), "");
    }
}
