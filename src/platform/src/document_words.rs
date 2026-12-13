//! A document's own opening and closing words, the workspace's, for each
//! language it is printed in (spec 133): what a quote says above its lines
//! and under its totals — "Thank you for your enquiry", the terms of payment —
//! and the same for an invoice, printed on the workspace's paper in the
//! language the page is printed in.
//!
//! The platform's, read by the sales module's quote sheet and the invoice
//! module's, so neither depends on the ready texts of `content_templates`
//! (spec 122). One row a kind and a language, its id the two, changed at the
//! version read; a row with no words left is taken away.

use serde::{Deserialize, Serialize};
use surrealdb::types::SurrealValue;

use crate::context::Ctx;
use crate::db::Handle;
use crate::error::{AppError, Result};

/// The documents a workspace writes its own words for.
pub const KINDS: [&str; 2] = ["quote", "invoice"];

/// The most a word may hold: a paragraph, not a contract.
pub const MOST: usize = 2000;

const STALE: &str = "{\"code\":\"branding.words_stale\",\"field\":\"version\"}";

/// A kind's words in a language.
#[derive(Debug, Clone, Serialize, Deserialize, SurrealValue)]
#[serde(rename_all = "camelCase")]
pub struct Words {
    /// `<kind>:<language>`.
    pub id: String,
    pub kind: String,
    pub language: String,
    pub opening: Option<String>,
    pub closing: Option<String>,
    pub version: i64,
}

const FIELDS: &str = "record::id(id) AS id, kind, language, opening, closing, version";

/// Words written, or changed at the version read: the kind and the language
/// on a new one, the id on one opened.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Writing {
    #[serde(default)]
    pub id: Option<String>,
    #[serde(default)]
    pub kind: Option<String>,
    #[serde(default)]
    pub language: Option<String>,
    #[serde(default)]
    pub opening: Option<String>,
    #[serde(default)]
    pub closing: Option<String>,
    #[serde(default, deserialize_with = "crate::wire::optional_whole")]
    pub version: Option<i64>,
}

fn key_of(kind: &str, language: &str) -> String {
    format!("{kind}:{language}")
}

/// Every kind's words, by kind and language.
pub async fn list(handle: &Handle) -> Result<Vec<Words>> {
    let mut found = handle
        .conn()
        .query(format!(
            "SELECT {FIELDS} FROM document_words ORDER BY kind, language"
        ))
        .await
        .map_err(AppError::from)?;
    found.take(0).map_err(AppError::from)
}

pub async fn get(handle: &Handle, id: &str) -> Result<Option<Words>> {
    let mut found = handle
        .conn()
        .query(format!(
            "SELECT {FIELDS} FROM type::record('document_words', $id)"
        ))
        .bind(("id", id.trim().to_string()))
        .await
        .map_err(AppError::from)?;
    found.take(0).map_err(AppError::from)
}

/// A kind's words in the language a page is printed in, when the workspace
/// wrote any.
pub async fn of(handle: &Handle, kind: &str, language: Option<&str>) -> Result<Option<Words>> {
    let Some(language) = language else {
        return Ok(None);
    };
    get(handle, &key_of(kind, language)).await
}

/// What a document's page prints (`printed`): its heading and closing lines,
/// and, when the workspace wrote words for it in this language, the words
/// above and under them as the page's parts in order.
pub async fn printed(
    handle: &Handle,
    kind: &str,
    language: Option<&str>,
    heading: Vec<serde_json::Value>,
    closing: Vec<serde_json::Value>,
) -> Result<serde_json::Value> {
    let Some(words) = of(handle, kind, language).await? else {
        return Ok(serde_json::json!({ "heading": heading, "closing": closing }));
    };
    let mut blocks = Vec::new();
    if let Some(opening) = &words.opening {
        blocks.push(serde_json::json!({ "kind": "text", "text": opening }));
    }
    blocks.push(serde_json::json!({ "kind": "lines", "lines": heading }));
    blocks.push(serde_json::json!({ "kind": "table" }));
    blocks.push(serde_json::json!({ "kind": "totals", "lines": closing }));
    if let Some(closing_words) = &words.closing {
        blocks.push(serde_json::json!({ "kind": "text", "text": closing_words }));
    }
    Ok(serde_json::json!({ "heading": heading, "closing": closing, "blocks": blocks }))
}

fn said(text: Option<String>, field: &str) -> Result<Option<String>> {
    let text = crate::wire::tidy(text);
    if text
        .as_ref()
        .is_some_and(|text| text.chars().count() > MOST)
    {
        return Err(AppError::new("branding.words_too_long")
            .with("most", MOST)
            .on_field(field));
    }
    Ok(text)
}

/// Write a kind's words in a language, or change them at the version read.
/// Words with nothing left in them are taken away, and the document prints
/// as it did before.
pub async fn write(ctx: &Ctx, writing: Writing) -> Result<serde_json::Value> {
    let opening = said(writing.opening.clone(), "opening")?;
    let closing = said(writing.closing.clone(), "closing")?;
    let version = writing.version.unwrap_or(0);
    let id = match crate::wire::tidy(writing.id.clone()) {
        Some(id) => id,
        None => {
            let kind = crate::wire::tidy(writing.kind.clone()).unwrap_or_default();
            if !KINDS.contains(&kind.as_str()) {
                return Err(AppError::new("branding.no_such_document").on_field("kind"));
            }
            let language = crate::wire::tidy(writing.language.clone()).unwrap_or_default();
            if !crate::i18n::LANGUAGES.contains(&language.as_str()) {
                return Err(AppError::new("branding.no_such_language").on_field("language"));
            }
            key_of(&kind, &language)
        }
    };
    let (kind, language) = id
        .split_once(':')
        .filter(|(kind, language)| {
            KINDS.contains(kind) && crate::i18n::LANGUAGES.contains(language)
        })
        .ok_or_else(|| AppError::not_found("branding.no_such_words").on_field("id"))?;
    if let Some(before) = get(ctx.handle(), &id).await? {
        ctx.remember(&before);
    }
    if opening.is_none() && closing.is_none() {
        // Nothing left: taken away, at the version read.
        ctx.handle()
            .guarded(format!(
                "LET $gone = (DELETE type::record('document_words', $id)
                     WHERE version = $version RETURN BEFORE);
                 IF array::len($gone) = 0 {{ THROW '{STALE}' }};"
            ))
            .bind("id", &id)
            .bind("version", version)
            .run()
            .await?;
        return Ok(
            serde_json::json!({ "removed": id, "next": { "screen": "screen:branding.words" } }),
        );
    }
    let guarded = if version == 0 {
        ctx.handle().guarded(format!(
            "IF record::exists(type::record('document_words', $id)) {{ THROW '{STALE}' }};
             CREATE type::record('document_words', $id) SET kind = $kind,
                 language = $language, opening = $opening ?? NONE,
                 closing = $closing ?? NONE, changed_by = type::record('app_user', $by);"
        ))
    } else {
        ctx.handle().guarded(format!(
            "LET $done = (UPDATE type::record('document_words', $id) SET
                 opening = $opening ?? NONE, closing = $closing ?? NONE,
                 changed_by = type::record('app_user', $by), version += 1
                 WHERE version = $version RETURN VALUE id);
             IF array::len($done) = 0 {{ THROW '{STALE}' }};"
        ))
    };
    guarded
        .bind("id", &id)
        .bind("kind", kind)
        .bind("language", language)
        .bind("opening", opening)
        .bind("closing", closing)
        .bind("by", ctx.actor())
        .bind("version", version)
        .run()
        .await?;
    let written = get(ctx.handle(), &id)
        .await?
        .ok_or_else(|| AppError::internal("branding.words_not_written"))?;
    serde_json::to_value(written).map_err(|_| AppError::internal("action.bad_output"))
}

/// The words' actions: the leaders', as the workspace's paper is.
pub fn definitions() -> Vec<crate::registry::ActionDef> {
    use crate::registry::{ActionDef, ActionKind};
    vec![
        ActionDef {
            name: "branding.words",
            permission: "branding.read",
            kind: ActionKind::Read,
            confirm: false,
            script_safe: false,
            summary: "The workspace's own opening and closing words on a quote and an invoice, by language",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let page: crate::page::Page = crate::wire::read(input)?;
                    let rows = list(ctx.handle()).await?;
                    serde_json::to_value(crate::page::Listing::of_all(rows, &page))
                        .map_err(|_| AppError::internal("action.bad_output"))
                })
            },
        },
        ActionDef {
            name: "branding.words_of",
            permission: "branding.read",
            kind: ActionKind::Read,
            confirm: false,
            script_safe: false,
            summary: "One document's words in one language",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    #[derive(Deserialize)]
                    struct ById {
                        id: String,
                    }
                    let at: ById = crate::wire::read(input)?;
                    let words = get(ctx.handle(), &at.id)
                        .await?
                        .ok_or_else(|| AppError::not_found("branding.no_such_words"))?;
                    serde_json::to_value(words).map_err(|_| AppError::internal("action.bad_output"))
                })
            },
        },
        ActionDef {
            name: "branding.write_words",
            permission: "branding.write",
            kind: ActionKind::Write,
            confirm: false,
            script_safe: false,
            summary: "Write a quote's or an invoice's own opening and closing words in a language, or change them; emptied, they are taken away",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let writing: Writing = crate::wire::read(input)?;
                    write(&ctx, writing).await
                })
            },
        },
    ]
}
