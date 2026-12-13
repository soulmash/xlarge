//! A dated rewrite of a declaration tag already stored on issued lines
//! (spec 196). The person names the first day, the tag those lines carry,
//! and the tag that replaces it. The log is written in the same transaction
//! as the lines, and an issued line accepts the change only when that log
//! names this pair and starts on or before the invoice's day.
//!
//! xlarge has no tax lock date. A closed month already refuses a journal
//! entry, and this rewrite does not post one, so there is no lock warning.

use serde::{Deserialize, Serialize};
use surrealdb::types::SurrealValue;
use xlarge_platform::company;
use xlarge_platform::context::Ctx;
use xlarge_platform::error::{AppError, Result};
use xlarge_platform::ids;

/// What the wizard sends: the first day, and the tag that replaces the one
/// already stored.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NewRewrite {
    pub from_on: String,
    pub old_tag: String,
    pub new_tag: String,
}

/// The log row: how many issued lines moved, and the pair that moved them.
#[derive(Debug, Clone, Serialize, Deserialize, SurrealValue)]
#[serde(rename_all = "camelCase")]
pub struct TagRewrite {
    pub id: String,
    pub from_on: String,
    pub old_tag: String,
    pub new_tag: String,
    pub lines: i64,
}

fn day(text: &str) -> bool {
    text.len() == 10
        && text.as_bytes()[4] == b'-'
        && text.as_bytes()[7] == b'-'
        && text
            .chars()
            .enumerate()
            .all(|(at, c)| at == 4 || at == 7 || c.is_ascii_digit())
        && chrono::NaiveDate::parse_from_str(text, "%Y-%m-%d").is_ok()
}

fn tag(text: &str) -> bool {
    !text.is_empty() && text.chars().count() <= 40
}

/// Rewrite `old_tag` to `new_tag` on issued lines dated on or after `from_on`.
/// A line issued earlier, or carrying another tag, stays. The count is the
/// lines this call moved, including zero.
pub async fn rewrite(ctx: &Ctx, input: NewRewrite) -> Result<TagRewrite> {
    let from_on = input.from_on.trim();
    if !day(from_on) {
        return Err(AppError::new("invoice.bad_post_on").on_field("fromOn"));
    }
    let old_tag = input.old_tag.trim();
    let new_tag = input.new_tag.trim();
    if old_tag.is_empty() {
        return Err(AppError::new("field.required").on_field("oldTag"));
    }
    if new_tag.is_empty() {
        return Err(AppError::new("field.required").on_field("newTag"));
    }
    if !tag(old_tag) {
        return Err(AppError::new("invoice.bad_tag").on_field("oldTag"));
    }
    if !tag(new_tag) {
        return Err(AppError::new("invoice.bad_tag").on_field("newTag"));
    }
    if old_tag == new_tag {
        return Err(AppError::new("invoice.tag_unchanged").on_field("newTag"));
    }
    let company = company::write_company(ctx.handle(), None)?;
    let (open, companies) = company::bound(ctx.handle());
    let id = ids::new_id();
    ctx.handle()
        .guarded(
            "LET $due = (
                 SELECT VALUE record::id(id) FROM invoice_line
                 WHERE declaration_tag = $old
                   AND invoice.state = 'issued'
                   AND (invoice.issued_on ?? '') >= $from
                   AND ($xl_open = true
                        OR record::id(invoice.company ?? type::record('company', 'the'))
                           IN $xl_companies)
             );
             CREATE type::record('tax_tag_rewrite', $id) SET
                 from_on = $from,
                 old_tag = $old,
                 new_tag = $new,
                 lines = array::len($due),
                 company = type::record('company', $company),
                 created_by = type::record('app_user', $by);
             FOR $line IN $due {
                 UPDATE type::record('invoice_line', $line) SET declaration_tag = $new;
             };",
        )
        .bind("from", from_on.to_string())
        .bind("old", old_tag.to_string())
        .bind("new", new_tag.to_string())
        .bind("id", id.clone())
        .bind("company", company)
        .bind("by", ctx.principal().user.clone())
        .bind("xl_open", open)
        .bind("xl_companies", companies)
        .run()
        .await?;
    let mut response = ctx
        .handle()
        .conn()
        .query(
            "SELECT record::id(id) AS id, from_on, old_tag, new_tag, lines
             FROM type::record('tax_tag_rewrite', $id)",
        )
        .bind(("id", id))
        .await
        .map_err(AppError::from)?;
    let rows: Vec<TagRewrite> = response.take(0).map_err(AppError::from)?;
    rows.into_iter()
        .next()
        .ok_or_else(|| AppError::internal("db.unexpected"))
}
