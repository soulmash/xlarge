//! Extra PDF pages on a printed quote (spec 178, A41).
//!
//! A draft keeps the attachment ids in order. The printed page appends those
//! files after the quote itself. A sent quote is left as it was sent.

use serde::Deserialize;
use surrealdb::types::SurrealValue;
use xlarge_platform::context::Ctx;
use xlarge_platform::db::Handle;
use xlarge_platform::error::{AppError, Result};
use xlarge_platform::registry::{ActionDef, ActionKind};

use crate::actions::{a_draft, get, out, row};
use crate::model::Quote;

/// One extra file on a draft quote. `id` is the quote, `file` an attachment.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NewExtraPage {
    pub id: String,
    pub version: i64,
    pub file: String,
    /// Where it sits. Left out, it goes after the pages already there.
    #[serde(default)]
    pub position: Option<i64>,
}

/// The extra pages of one quote, in the order they should print.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PageOrder {
    pub id: String,
    pub version: i64,
    /// Every extra page's attachment id, once, in the new order. The same ids
    /// the printed page lists.
    pub pages: Vec<String>,
}

/// The attachment ids, in print order.
pub(crate) async fn file_ids(handle: &Handle, quote: &str) -> Result<Vec<String>> {
    let mut response = handle
        .conn()
        .query(
            "SELECT VALUE file FROM quote_extra_page
             WHERE quote = type::record('quote', $quote)
             ORDER BY position",
        )
        .bind(("quote", quote.to_string()))
        .await
        .map_err(AppError::from)?;
    response.take(0).map_err(AppError::from)
}

#[derive(Debug, Deserialize, SurrealValue)]
struct Held {
    id: String,
    file: String,
}

/// The pages this quote already has, in the order they print now.
async fn held(handle: &Handle, quote: &str) -> Result<Vec<Held>> {
    let mut response = handle
        .conn()
        .query(
            "SELECT record::id(id) AS id, file FROM quote_extra_page
             WHERE quote = type::record('quote', $quote)
             ORDER BY position",
        )
        .bind(("quote", quote.to_string()))
        .await
        .map_err(AppError::from)?;
    response.take(0).map_err(AppError::from)
}

/// The row ids for these attachment ids, in the order asked. `None` when the
/// list is not exactly the pages this quote has.
fn row_ids_for(held: &[Held], asked: &[String]) -> Option<Vec<String>> {
    let mut unused: Vec<&Held> = held.iter().collect();
    let mut ids = Vec::with_capacity(asked.len());
    for file in asked {
        let at = unused.iter().position(|row| row.file == *file)?;
        ids.push(unused.remove(at).id.clone());
    }
    unused.is_empty().then_some(ids)
}

/// Append one uploaded PDF, or place it at `position` when that place is free.
pub async fn add(ctx: &Ctx, input: NewExtraPage) -> Result<Quote> {
    let handle = ctx.handle();
    let quote = row(handle, &input.id).await?;
    a_draft(&quote)?;
    if quote.version != input.version {
        return Err(AppError::conflict("sales.stale").on_field("version"));
    }
    let file = input.file.trim();
    if file.is_empty() {
        return Err(AppError::new("field.required").on_field("file"));
    }
    if let Some(position) = input.position
        && position < 1
    {
        return Err(AppError::new("sales.extra_page_position").on_field("position"));
    }
    let (attachment, bytes) = xlarge_platform::files::read(handle, ctx.files(), file).await?;
    let pages = pages_of(&attachment.content_type, &bytes)?;
    let name = {
        let trimmed = attachment.name.trim();
        if trimmed.is_empty() {
            "page.pdf".to_string()
        } else {
            trimmed.to_string()
        }
    };
    let taken = positions(handle, &quote.id).await?;
    if let Some(position) = input.position
        && taken.contains(&position)
    {
        return Err(AppError::new("sales.extra_page_position").on_field("position"));
    }
    handle
        .guarded(
            "LET $quote = type::record('quote', $id);
             IF $quote.version != $version {
                 THROW '{\"code\":\"sales.stale\",\"field\":\"version\"}'
             };
             LET $taken = SELECT VALUE position FROM quote_extra_page WHERE quote = $quote;
             LET $next = IF $set_position THEN $position
                         ELSE IF array::len($taken) = 0 THEN 1
                         ELSE math::max($taken) + 1 END;
             CREATE quote_extra_page SET
                 quote = $quote, position = $next, file = $file, name = $name, pages = $pages;
             UPDATE $quote SET version = version + 1;",
        )
        .bind("id", quote.id.clone())
        .bind("version", input.version)
        .bind("set_position", input.position.is_some())
        .bind("position", input.position.unwrap_or(0))
        .bind("file", file.to_string())
        .bind("name", name)
        .bind("pages", pages)
        .run()
        .await?;
    get(handle, &quote.id).await
}

/// Rewrite the order. The list is every page of this quote, once each.
pub async fn order(ctx: &Ctx, input: PageOrder) -> Result<Quote> {
    let handle = ctx.handle();
    let quote = row(handle, &input.id).await?;
    a_draft(&quote)?;
    if quote.version != input.version {
        return Err(AppError::conflict("sales.stale").on_field("version"));
    }
    let have = held(handle, &quote.id).await?;
    let Some(ids) = row_ids_for(&have, &input.pages) else {
        return Err(AppError::new("sales.extra_page_set").on_field("pages"));
    };
    if ids.is_empty() {
        return get(handle, &quote.id).await;
    }
    let parked: Vec<serde_json::Value> = ids
        .iter()
        .enumerate()
        .map(|(index, id)| {
            serde_json::json!({
                "id": id,
                "position": index as i64 + 100_001,
            })
        })
        .collect();
    let placed: Vec<serde_json::Value> = ids
        .iter()
        .enumerate()
        .map(|(index, id)| serde_json::json!({ "id": id, "position": index as i64 + 1 }))
        .collect();
    handle
        .guarded(
            "LET $quote = type::record('quote', $id);
             IF $quote.version != $version {
                 THROW '{\"code\":\"sales.stale\",\"field\":\"version\"}'
             };
             FOR $page IN $parked {
                 UPDATE type::record('quote_extra_page', $page.id)
                 SET position = $page.position
                 WHERE quote = $quote;
             };
             FOR $page IN $placed {
                 UPDATE type::record('quote_extra_page', $page.id)
                 SET position = $page.position
                 WHERE quote = $quote;
             };
             UPDATE $quote SET version = version + 1;",
        )
        .bind("id", quote.id.clone())
        .bind("version", input.version)
        .bind("parked", parked)
        .bind("placed", placed)
        .run()
        .await?;
    get(handle, &quote.id).await
}

async fn positions(handle: &Handle, quote: &str) -> Result<Vec<i64>> {
    let mut response = handle
        .conn()
        .query(
            "SELECT VALUE position FROM quote_extra_page
             WHERE quote = type::record('quote', $quote)",
        )
        .bind(("quote", quote.to_string()))
        .await
        .map_err(AppError::from)?;
    response.take(0).map_err(AppError::from)
}

/// How many pages a file holds, once it is a PDF this page can append.
fn pages_of(content_type: &str, bytes: &[u8]) -> Result<i64> {
    let kind = content_type.split(';').next().unwrap_or("").trim();
    if !kind.eq_ignore_ascii_case("application/pdf") {
        return Err(AppError::new("sales.extra_page_not_a_pdf").on_field("file"));
    }
    match xlarge_platform::report::pdf_page_count(bytes) {
        Ok(pages) if pages > 0 => Ok(i64::try_from(pages).unwrap_or(i64::MAX)),
        Err(err) if err.code == "report.not_a_pdf" => {
            Err(AppError::new("sales.extra_page_not_a_pdf").on_field("file"))
        }
        _ => Err(AppError::new("sales.extra_page_unreadable").on_field("file")),
    }
}

pub fn definitions() -> Vec<ActionDef> {
    vec![
        ActionDef {
            name: "sales.add_extra_page",
            permission: "sales.write",
            kind: ActionKind::Write,
            confirm: false,
            script_safe: false,
            summary: "Append an uploaded PDF to a draft quote, or place it at a free position",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let input: NewExtraPage = xlarge_platform::wire::read(input)?;
                    ctx.remember(&row(ctx.handle(), &input.id).await?);
                    out(add(&ctx, input).await?)
                })
            },
        },
        ActionDef {
            name: "sales.order_extra_pages",
            permission: "sales.write",
            kind: ActionKind::Write,
            confirm: false,
            script_safe: true,
            summary: "Set the order of a draft quote's extra PDF pages",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let input: PageOrder = xlarge_platform::wire::read(input)?;
                    ctx.remember(&row(ctx.handle(), &input.id).await?);
                    out(order(&ctx, input).await?)
                })
            },
        },
    ]
}
