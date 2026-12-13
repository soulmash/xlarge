//! A short link and how often it was opened (spec 178).
//!
//! The count is one number on the row. Opening it adds one, in one statement,
//! and the opener is not stored: no address, no name, no record of the visit
//! beyond that number.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use surrealdb::types::SurrealValue;

use crate::db::Handle;
use crate::error::{AppError, Result};
use crate::page::{Listing, Page};
use crate::registry::{ActionDef, ActionKind};

const FIELDS: &str =
    "record::id(id) AS id, code, url, title, clicks, source, medium, campaign, created_at";

/// One short link, as the screen shows it.
#[derive(Debug, Clone, Serialize, Deserialize, SurrealValue)]
#[serde(rename_all = "camelCase")]
pub struct ShortLink {
    pub id: String,
    pub code: String,
    pub url: String,
    pub title: Option<String>,
    pub clicks: i64,
    pub source: Option<String>,
    pub medium: Option<String>,
    pub campaign: Option<String>,
    pub created_at: DateTime<Utc>,
}

/// What a person types to make one.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NewLink {
    pub url: String,
    #[serde(default)]
    pub title: Option<String>,
    /// Where a click of this link came from. Added to the page when it opens.
    #[serde(default)]
    pub source: Option<String>,
    #[serde(default)]
    pub medium: Option<String>,
    #[serde(default)]
    pub campaign: Option<String>,
}

/// A web address this will open: `http` or `https`, with a host, and nothing
/// that would carry a name and a secret in front of that host.
fn web_address(raw: &str) -> Result<String> {
    let url = raw.trim();
    let rest = url
        .strip_prefix("https://")
        .or_else(|| url.strip_prefix("http://"));
    let host = rest
        .unwrap_or("")
        .split(['/', '?', '#'])
        .next()
        .unwrap_or("");
    if rest.is_none()
        || url.len() > 2000
        || url.chars().any(char::is_whitespace)
        || host.is_empty()
        || host.contains('@')
        || host.contains('\\')
    {
        return Err(AppError::new("links.not_a_web_address").on_field("url"));
    }
    Ok(url.to_string())
}

fn fresh_code() -> String {
    let id = crate::ids::new_id().to_ascii_lowercase();
    id[id.len() - 8..].to_string()
}

/// A code this will look up: eight letters or digits, as stored.
fn accepted_code(raw: &str) -> Option<String> {
    let code = raw.trim().to_ascii_lowercase();
    (code.len() == 8 && code.chars().all(|ch| ch.is_ascii_alphanumeric())).then_some(code)
}

/// The workspace's short links, newest first, at most five hundred.
pub async fn list(handle: &Handle, page: &Page) -> Result<Listing<ShortLink>> {
    let mut response = handle
        .conn()
        .query(format!(
            "SELECT {FIELDS} FROM short_link ORDER BY created_at DESC, id DESC LIMIT 500"
        ))
        .await
        .map_err(AppError::from)?;
    let rows: Vec<ShortLink> = response.take(0).map_err(AppError::from)?;
    let typed = page.searched().map(crate::i18n::fold_key);
    let rows = rows
        .into_iter()
        .filter(|row| {
            typed.as_ref().is_none_or(|typed| {
                crate::i18n::fold_key(&row.code).contains(typed)
                    || crate::i18n::fold_key(&row.url).contains(typed)
                    || row
                        .title
                        .as_ref()
                        .is_some_and(|title| crate::i18n::fold_key(title).contains(typed))
            })
        })
        .collect();
    Ok(Listing::of_all(rows, page))
}

/// Make one. The code is eight characters of a fresh identifier.
pub async fn create(handle: &Handle, link: NewLink) -> Result<ShortLink> {
    let url = web_address(&link.url)?;
    let title = crate::wire::tidy(link.title);
    if title
        .as_ref()
        .is_some_and(|title| title.chars().count() > 200)
    {
        return Err(AppError::new("links.title_too_long").on_field("title"));
    }
    let marked = crate::utm::capture(link.source, link.medium, link.campaign)?;
    let id = crate::ids::new_id();
    let code = fresh_code();
    let mut response = handle
        .conn()
        .query(format!(
            "CREATE type::record('short_link', $id) SET
                 code = $code, url = $url, title = $title,
                 source = $source, medium = $medium, campaign = $campaign
             RETURN {FIELDS}"
        ))
        .bind(("id", id))
        .bind(("code", code))
        .bind(("url", url))
        .bind(("title", title))
        .bind(("source", marked.source))
        .bind(("medium", marked.medium))
        .bind(("campaign", marked.campaign))
        .await
        .map_err(AppError::from)?;
    response
        .take::<Option<ShortLink>>(0)
        .map_err(AppError::from)?
        .ok_or_else(|| AppError::internal("links.not_made"))
}

/// Open one, and count that open.
///
/// One statement adds one to the count and answers the page. A code this does
/// not know answers nothing, and writes nothing. The caller is not a parameter:
/// nothing of who opened it is read or stored.
#[derive(Debug, Deserialize, SurrealValue)]
struct Opened {
    url: String,
    source: Option<String>,
    medium: Option<String>,
    campaign: Option<String>,
}

/// The page, with this link's source, medium and campaign added when it has them.
fn with_campaign(
    url: &str,
    source: Option<&str>,
    medium: Option<&str>,
    campaign: Option<&str>,
) -> String {
    let (base, hash) = match url.split_once('#') {
        Some((base, hash)) => (base, Some(hash)),
        None => (url, None),
    };
    let existing = base.split_once('?').map(|(_, query)| query).unwrap_or("");
    let has = |key: &str| {
        existing
            .split('&')
            .any(|pair| pair.split('=').next() == Some(key))
    };
    let mut extra = Vec::new();
    for (key, value) in [
        ("utm_source", source),
        ("utm_medium", medium),
        ("utm_campaign", campaign),
    ] {
        let Some(value) = value.filter(|value| !value.is_empty()) else {
            continue;
        };
        if !has(key) {
            extra.push(format!("{key}={}", query_value(value)));
        }
    }
    if extra.is_empty() {
        return url.to_string();
    }
    let joiner = if base.contains('?') { '&' } else { '?' };
    let mut out = format!("{base}{joiner}{}", extra.join("&"));
    if let Some(hash) = hash {
        out.push('#');
        out.push_str(hash);
    }
    out
}

fn query_value(text: &str) -> String {
    let mut out = String::new();
    for byte in text.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(byte as char);
            }
            _ => out.push_str(&format!("%{byte:02X}")),
        }
    }
    out
}

pub async fn open(handle: &Handle, code: &str) -> Result<Option<String>> {
    let Some(code) = accepted_code(code) else {
        return Ok(None);
    };
    let mut response = handle
        .conn()
        .query(
            "UPDATE short_link SET clicks = clicks + 1 WHERE code = $code
             RETURN url, source, medium, campaign",
        )
        .bind(("code", code))
        .await
        .map_err(AppError::from)?;
    let opened: Vec<Opened> = response.take(0).map_err(AppError::from)?;
    Ok(opened.into_iter().next().map(|opened| {
        with_campaign(
            &opened.url,
            opened.source.as_deref(),
            opened.medium.as_deref(),
            opened.campaign.as_deref(),
        )
    }))
}

fn out<T: Serialize>(value: &T) -> Result<serde_json::Value> {
    serde_json::to_value(value).map_err(|_| AppError::internal("action.bad_output"))
}

pub fn definitions() -> Vec<ActionDef> {
    vec![
        ActionDef {
            name: "links.list",
            permission: "links.read",
            kind: ActionKind::Read,
            confirm: false,
            script_safe: false,
            summary: "The workspace's short links and how often each was opened",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let page: Page = crate::wire::read(input)?;
                    crate::page::answer(list(ctx.handle(), &page).await?).await
                })
            },
        },
        ActionDef {
            name: "links.create",
            permission: "links.write",
            kind: ActionKind::Write,
            confirm: false,
            script_safe: false,
            summary: "A short link to a web page; opening it counts, and the opener is not stored",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let link: NewLink = crate::wire::read(input)?;
                    out(&create(ctx.handle(), link).await?)
                })
            },
        },
    ]
}
