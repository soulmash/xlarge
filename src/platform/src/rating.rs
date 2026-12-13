//! A rating of a record (spec 178).
//!
//! A mail carries five links. Opening one records that score once. The link's
//! secret is kept only as a digest. Who opened it is not stored.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::context::Ctx;
use crate::db::Handle;
use crate::error::{AppError, Result};
use crate::page::{Listing, Page};
use crate::registry::{ActionDef, ActionKind};

/// What a person sends to ask for a rating.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Ask {
    pub kind: String,
    /// The record's own id.
    pub record: String,
    pub address: String,
}

/// The invite that was made. The secret is only in the mail.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Made {
    pub id: String,
}

/// What opening a link did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    /// This open recorded the score.
    Kept,
    /// The link was already used. The score stays as it was.
    Again,
    /// No such link, or a score this does not take.
    Missing,
}

/// One record's scores, as the report shows them.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Row {
    /// Not `kind`: a column of that name is drawn as a closed set.
    #[serde(rename = "recordKind")]
    pub kind: String,
    pub record: String,
    pub count: i64,
    pub average: String,
}

fn kind_of(raw: &str) -> Result<String> {
    let kind = raw.trim();
    let ok = (1..=40).contains(&kind.len())
        && kind
            .chars()
            .next()
            .is_some_and(|ch| ch.is_ascii_lowercase())
        && kind
            .chars()
            .all(|ch| ch.is_ascii_lowercase() || ch.is_ascii_digit() || ch == '_');
    if ok {
        Ok(kind.to_string())
    } else {
        Err(AppError::new("rating.not_a_record").on_field("kind"))
    }
}

fn record_of(raw: &str) -> Result<String> {
    let Some(record) = crate::wire::tidy(Some(raw.to_string())) else {
        return Err(AppError::new("rating.not_a_record").on_field("record"));
    };
    let ok = (1..=80).contains(&record.chars().count())
        && record
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || ch == '_' || ch == '-');
    if ok {
        Ok(record)
    } else {
        Err(AppError::new("rating.not_a_record").on_field("record"))
    }
}

fn address_of(raw: &str) -> Result<String> {
    let address = raw.trim().to_string();
    if address.parse::<lettre::Address>().is_err() {
        return Err(AppError::new("field.not_an_email").on_field("address"));
    }
    Ok(address)
}

fn base_of(raw: &str) -> Result<String> {
    let base = raw.trim().trim_end_matches('/');
    let web = base.starts_with("https://") || base.starts_with("http://");
    if web && !base.chars().any(char::is_whitespace) && base.len() <= 200 && !base.contains('@') {
        Ok(base.to_string())
    } else {
        Err(AppError::new("rating.no_address"))
    }
}

fn links(base: &str, secret: &str) -> String {
    (1..=5)
        .map(|score| format!("{base}/rate/{secret}/{score}"))
        .collect::<Vec<_>>()
        .join("\n")
}

fn text_at(row: &Value, key: &str) -> Option<String> {
    match row.get(key)? {
        Value::String(text) => Some(text.clone()),
        other => other.as_str().map(str::to_string),
    }
}

/// Send the five links. `base` is the workspace's public address, with no
/// trailing slash. The secret is not in the answer.
pub async fn ask_at(ctx: &Ctx, input: Ask, base: &str) -> Result<Made> {
    let kind = kind_of(&input.kind)?;
    let record = record_of(&input.record)?;
    let address = address_of(&input.address)?;
    let base = base_of(base)?;
    let (secret, hash) = crate::identity::new_link_secret();
    let id = crate::ids::new_id();
    ctx.handle()
        .conn()
        .query(
            "CREATE type::record('rating_invite', $id) SET
                 token_hash = $hash, kind = $kind, ref = $ref, used = false",
        )
        .bind(("id", id.clone()))
        .bind(("hash", hash))
        .bind(("kind", kind))
        .bind(("ref", record))
        .await
        .map_err(AppError::from)?
        .check()
        .map_err(AppError::from)?;
    let language = ctx.language();
    let subject = crate::i18n::say(language, "rating.mail.subject", &[]);
    let sentence = crate::i18n::say(language, "rating.mail.body", &[]);
    crate::outgoing::queue(
        ctx,
        crate::outgoing::Outgoing {
            kind: "rating".into(),
            about: format!("rating:{id}"),
            address,
            subject,
            body: format!("{sentence}\n\n{}", links(&base, &secret)),
            files: Vec::new(),
            draft: false,
            for_whom: None,
        },
    )
    .await?;
    Ok(Made { id })
}

/// Send the five links, when this server has a public address to put on them.
pub async fn ask(ctx: &Ctx, input: Ask) -> Result<Made> {
    let Some(base) = crate::mail::address_of(ctx.tenant()) else {
        return Err(AppError::new("rating.no_address"));
    };
    ask_at(ctx, input, &base).await
}

/// Record the score the link names, once.
///
/// The first open marks the link used and writes the score. A later open of
/// the same link changes nothing. A link this does not know, or a score
/// outside 1 to 5, writes nothing. The caller is not a parameter.
pub async fn open(handle: &Handle, secret: &str, score: i64) -> Result<Outcome> {
    if !(1..=5).contains(&score) {
        return Ok(Outcome::Missing);
    }
    let secret = secret.trim();
    if secret.is_empty() || secret.len() > 200 {
        return Ok(Outcome::Missing);
    }
    let hash = crate::identity::digest_of(secret);
    let mut response = handle
        .conn()
        .query(
            "UPDATE rating_invite SET used = true
             WHERE token_hash = $hash AND used = false
             RETURN kind, ref",
        )
        .bind(("hash", hash.clone()))
        .await
        .map_err(AppError::from)?;
    let taken: Vec<Value> = response.take(0).map_err(AppError::from)?;
    if let Some(row) = taken.into_iter().next() {
        let kind = text_at(&row, "kind").unwrap_or_default();
        let record = text_at(&row, "ref").unwrap_or_default();
        handle
            .conn()
            .query(
                "CREATE type::record('rating', $id) SET
                     kind = $kind, ref = $ref, score = $score",
            )
            .bind(("id", crate::ids::new_id()))
            .bind(("kind", kind))
            .bind(("ref", record))
            .bind(("score", score))
            .await
            .map_err(AppError::from)?
            .check()
            .map_err(AppError::from)?;
        return Ok(Outcome::Kept);
    }
    let mut response = handle
        .conn()
        .query("SELECT VALUE record::id(id) FROM rating_invite WHERE token_hash = $hash LIMIT 1")
        .bind(("hash", hash))
        .await
        .map_err(AppError::from)?;
    let found: Vec<String> = response.take(0).map_err(AppError::from)?;
    if found.is_empty() {
        Ok(Outcome::Missing)
    } else {
        Ok(Outcome::Again)
    }
}

/// One decimal, half away from zero, from whole scores. `count` is at least one.
fn average(sum: i64, count: i64) -> String {
    let tenths = (sum * 10 + count / 2) / count;
    format!("{}.{}", tenths / 10, tenths % 10)
}

/// Scores grouped by the record they belong to, newest first, at most five hundred.
pub async fn report(handle: &Handle, page: &Page) -> Result<Listing<Row>> {
    let mut response = handle
        .conn()
        .query("SELECT kind, ref, score FROM rating ORDER BY created_at DESC LIMIT 500")
        .await
        .map_err(AppError::from)?;
    let stored: Vec<Value> = response.take(0).map_err(AppError::from)?;
    let mut groups: BTreeMap<(String, String), (i64, i64)> = BTreeMap::new();
    for row in stored {
        let Some(kind) = text_at(&row, "kind") else {
            continue;
        };
        let Some(record) = text_at(&row, "ref") else {
            continue;
        };
        let Some(score) = row.get("score").and_then(Value::as_i64) else {
            continue;
        };
        let entry = groups.entry((kind, record)).or_insert((0, 0));
        entry.0 += score;
        entry.1 += 1;
    }
    let typed = page.searched().map(crate::i18n::fold_key);
    let rows = groups
        .into_iter()
        .filter(|((kind, record), _)| {
            typed.as_ref().is_none_or(|typed| {
                crate::i18n::fold_key(kind).contains(typed)
                    || crate::i18n::fold_key(record).contains(typed)
            })
        })
        .map(|((kind, record), (sum, count))| Row {
            kind,
            record,
            count,
            average: average(sum, count),
        })
        .collect();
    Ok(Listing::of_all(rows, page))
}

fn out<T: Serialize>(value: &T) -> Result<Value> {
    serde_json::to_value(value).map_err(|_| AppError::internal("action.bad_output"))
}

pub fn definitions() -> Vec<ActionDef> {
    vec![
        ActionDef {
            name: "rating.ask",
            permission: "rating.write",
            kind: ActionKind::Write,
            confirm: false,
            script_safe: false,
            summary: "Send a mail with five links, one for each score from 1 to 5",
            personal: &["address"],
            handler: |ctx, input| {
                Box::pin(async move {
                    let asked: Ask = crate::wire::read(input)?;
                    out(&ask(&ctx, asked).await?)
                })
            },
        },
        ActionDef {
            name: "rating.report",
            permission: "rating.read",
            kind: ActionKind::Read,
            confirm: false,
            script_safe: false,
            summary: "Scores given for each record, and their average",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let page: Page = crate::wire::read(input)?;
                    crate::page::answer(report(ctx.handle(), &page).await?).await
                })
            },
        },
    ]
}
