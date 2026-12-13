//! Report requests (spec 038): anybody signed in asks for a report; the owner
//! and the managers fulfil it — with a file, a note, or both — or refuse it
//! with a reason.
//!
//! The platform's, for every product: a report somebody needs is not one
//! module's. Three things the previous system got wrong are what this is for:
//!
//! - **The person who asked is told**, on the bell, whichever way it went; the
//!   previous system never told them.
//! - **Their own words are kept** beside the answer: what they asked for and
//!   what they were given are two fields, and the first is never written
//!   again. The previous system wrote the answer over the request's note.
//! - **The leaders are told once**, when a request arrives, not reminded every
//!   three days.
//!
//! A request is decided once, at the version it was read at, in one statement
//! on its own record: two leaders deciding at once, and the second is told it
//! changed.

use surrealdb::types::SurrealValue;

use crate::context::Ctx;
use crate::error::{AppError, Result};
use crate::identity::Role;
use crate::notify::{self, Message, To};
use crate::page::{Cursor, Listing, Page, SortKey, Source};
use crate::registry::{ActionDef, ActionKind, SubjectDef};

/// Who asks: everybody signed in, for themselves.
pub const ASK: &str = "reports.own";

/// Who decides: the owner and the managers.
pub const DECIDE: &str = "reports.admin";

/// The longest a title and what is needed may be.
const LONGEST_TITLE: usize = 200;
const LONGEST_TEXT: usize = 4000;

/// One request, as its screens show it.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, SurrealValue)]
#[serde(rename_all = "camelCase")]
pub struct Request {
    pub id: String,
    pub title: String,
    /// What the person who asked needs, in their words, as they wrote them.
    pub need: String,
    pub asked_by: String,
    pub asked_by_name: Option<String>,
    pub asked_at: chrono::DateTime<chrono::Utc>,
    /// `pending`, `fulfilled` or `refused`.
    pub state: String,
    /// What the person who fulfilled it wrote back.
    pub answer: Option<String>,
    /// The file it was fulfilled with: an attachment's id.
    pub file: Option<String>,
    pub reason: Option<String>,
    pub decided_by_name: Option<String>,
    pub decided_at: Option<chrono::DateTime<chrono::Utc>>,
    pub version: i64,
}

const FIELDS: &str = "record::id(id) AS id, title, need, record::id(asked_by) AS asked_by, \
     asked_by.name AS asked_by_name, asked_at, state, answer, file, reason, \
     decided_by.name AS decided_by_name, decided_at, version";

#[derive(Debug, Clone, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Asking {
    pub title: String,
    pub need: String,
}

#[derive(Debug, Clone, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Fulfilling {
    pub id: String,
    pub version: i64,
    #[serde(default)]
    pub answer: Option<String>,
    #[serde(default)]
    pub file: Option<String>,
}

#[derive(Debug, Clone, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Refusing {
    pub id: String,
    pub version: i64,
    #[serde(default)]
    pub reason: Option<String>,
}

#[derive(Debug, Clone, Default, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Listed {
    #[serde(default)]
    pub state: Option<String>,
    #[serde(flatten)]
    pub page: Page,
}

#[derive(Debug, Clone, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct ById {
    id: String,
}

/// Words a person typed, trimmed, and no longer than they may be.
fn words(given: Option<String>, field: &str, longest: usize) -> Result<Option<String>> {
    let Some(text) = given
        .map(|text| text.trim().to_string())
        .filter(|text| !text.is_empty())
    else {
        return Ok(None);
    };
    if text.chars().count() > longest {
        return Err(AppError::new("reports.too_long")
            .with("most", longest)
            .on_field(field));
    }
    Ok(Some(text))
}

fn needed(given: Option<String>, field: &str, longest: usize) -> Result<String> {
    words(given, field, longest)?.ok_or_else(|| AppError::new("field.required").on_field(field))
}

/// Whether this person decides requests.
fn decides(ctx: &Ctx) -> bool {
    crate::permission::allows_for(ctx.principal(), DECIDE)
}

/// One request: anybody's to a leader, one's own to the person who asked,
/// and nobody else's — another person's request is not found, as if it were
/// not there.
pub async fn get(ctx: &Ctx, id: &str) -> Result<Request> {
    let mut response = ctx
        .handle()
        .conn()
        .query(format!(
            "SELECT {FIELDS} FROM type::record('report_request', $id)"
        ))
        .bind(("id", id.to_string()))
        .await
        .map_err(AppError::from)?;
    let found: Option<Request> = response.take(0).map_err(AppError::from)?;
    found
        .filter(|request| decides(ctx) || request.asked_by == ctx.principal().user)
        .ok_or_else(|| AppError::not_found("reports.no_such_request").with("id", id))
}

/// A page of requests, newest first: everybody's for a leader, one's own
/// otherwise; and those in one state when one is named.
pub async fn list(ctx: &Ctx, asked: &Listed, everybody: bool) -> Result<Listing<Request>> {
    let mut filter: Vec<&str> = Vec::new();
    let mut params: Vec<(&str, serde_json::Value)> = Vec::new();
    if !everybody {
        filter.push("asked_by = type::record('app_user', $me)");
        params.push(("me", ctx.principal().user.clone().into()));
    }
    if let Some(state) = asked.state.as_deref().filter(|state| !state.is_empty()) {
        if !["pending", "fulfilled", "refused"].contains(&state) {
            return Err(AppError::new("reports.unknown_state")
                .with("state", state)
                .on_field("state"));
        }
        filter.push("state = $state");
        params.push(("state", state.into()));
    }
    crate::page::read(
        ctx.handle(),
        Source {
            table: "report_request",
            fields: FIELDS,
            order_by: "asked_at",
            sort_key: SortKey::Time,
            newest_first: true,
            filter: &filter,
        },
        &asked.page,
        params,
        |row: &Request| Cursor::at(row.asked_at.to_rfc3339(), row.id.clone()),
    )
    .await
}

/// Ask for a report, and tell the leaders — once.
pub async fn ask(ctx: &Ctx, input: Asking) -> Result<Request> {
    let title = needed(Some(input.title), "title", LONGEST_TITLE)?;
    let need = needed(Some(input.need), "need", LONGEST_TEXT)?;
    let id = crate::ids::new_id();
    ctx.handle()
        .guarded(
            "CREATE type::record('report_request', $id) SET
                 title = $title, need = $need, asked_by = type::record('app_user', $by);",
        )
        .bind("id", &id)
        .bind("title", &title)
        .bind("need", &need)
        .bind("by", &ctx.principal().user)
        .run()
        .await?;
    let made = get(ctx, &id).await?;
    // The owner reads what the managers are told (`Role::covers`).
    let mut told = Message::to(To::Role(Role::Manager), "reports.asked_notice")
        .with(serde_json::json!({
            "title": made.title,
            "who": made.asked_by_name.clone().unwrap_or_default(),
        }))
        .pointing_at("screen:reports.request");
    told.rule = Some("reports.asked".into());
    told.about = Some(made.id.clone());
    notify::raise(ctx.handle(), told).await?;
    Ok(made)
}

/// Decide a request, at the version it was read at: one statement on its own
/// record, refused as stale when somebody decided it first.
async fn decide(
    ctx: &Ctx,
    id: &str,
    version: i64,
    state: &str,
    answer: Option<String>,
    file: Option<String>,
    reason: Option<String>,
) -> Result<Request> {
    let before = get(ctx, id).await?;
    ctx.remember(&before);
    ctx.handle()
        .guarded(
            "LET $decided = (UPDATE type::record('report_request', $id) SET
                 state = $state, answer = $answer ?? NONE, file = $file ?? NONE,
                 reason = $reason ?? NONE, decided_by = type::record('app_user', $by),
                 decided_at = time::now(), version = version + 1
             WHERE state = 'pending' AND version = $version
             RETURN VALUE record::id(id));
             IF array::len($decided) = 0 {
                 THROW '{\"code\":\"reports.stale\",\"field\":\"version\"}'
             };",
        )
        .bind("id", id)
        .bind("version", version)
        .bind("state", state)
        .bind("answer", answer)
        .bind("file", file.clone())
        .bind("reason", reason)
        .bind("by", &ctx.principal().user)
        .run()
        .await?;
    // The file is the request's from now on, and read as the request's.
    if let Some(file) = &file {
        crate::files::set_about(ctx.handle(), file, Some(&format!("report_request:{id}"))).await?;
    }
    let made = get(ctx, id).await?;
    let mut told = Message::to(
        To::Person(made.asked_by.clone()),
        if state == "fulfilled" {
            "reports.fulfilled_notice"
        } else {
            "reports.refused_notice"
        },
    )
    .with(serde_json::json!({ "title": made.title }))
    .pointing_at("screen:reports.request");
    told.rule = Some("reports.decided".into());
    told.about = Some(made.id.clone());
    notify::raise(ctx.handle(), told).await?;
    Ok(made)
}

/// Fulfil a request with a file, a note, or both.
pub async fn fulfil(ctx: &Ctx, input: Fulfilling) -> Result<Request> {
    let answer = words(input.answer, "answer", LONGEST_TEXT)?;
    let file = input
        .file
        .map(|file| file.trim().to_string())
        .filter(|file| !file.is_empty());
    if answer.is_none() && file.is_none() {
        return Err(AppError::new("reports.nothing_given").on_field("answer"));
    }
    if let Some(file) = &file {
        // A file this workspace holds, and nobody else's record's.
        let held = crate::files::get(ctx.handle(), file).await?;
        if held.about.is_some() {
            return Err(AppError::new("reports.file_is_another_s").on_field("file"));
        }
    }
    decide(
        ctx,
        &input.id,
        input.version,
        "fulfilled",
        answer,
        file,
        None,
    )
    .await
}

/// Refuse a request, saying why.
pub async fn refuse(ctx: &Ctx, input: Refusing) -> Result<Request> {
    let reason = needed(input.reason, "reason", LONGEST_TEXT)?;
    decide(
        ctx,
        &input.id,
        input.version,
        "refused",
        None,
        None,
        Some(reason),
    )
    .await
}

/// What each write is about, for the chain (spec 008).
pub const SUBJECTS: &[SubjectDef] = &[
    SubjectDef {
        action: "reports.ask",
        kind: "report_request",
        id: "id",
    },
    SubjectDef {
        action: "reports.fulfil",
        kind: "report_request",
        id: "id",
    },
    SubjectDef {
        action: "reports.refuse",
        kind: "report_request",
        id: "id",
    },
];

fn answer<T: serde::Serialize>(value: T) -> Result<serde_json::Value> {
    serde_json::to_value(value).map_err(|_| AppError::internal("action.bad_output"))
}

/// One request, with the file it was fulfilled with where a download finds
/// it (`printed.file`).
fn with_its_file(request: Request) -> Result<serde_json::Value> {
    let file = request.file.clone();
    let mut answered = answer(request)?;
    if let Some(file) = file {
        answered["printed"] = serde_json::json!({ "file": file });
    }
    Ok(answered)
}

pub fn definitions() -> Vec<ActionDef> {
    vec![
        ActionDef {
            name: "reports.ask",
            permission: ASK,
            kind: ActionKind::Write,
            confirm: false,
            script_safe: false,
            summary: "Ask for a report: a title and what is needed; the leaders are told",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let asked: Asking = crate::wire::read(input)?;
                    let mut made = answer(ask(&ctx, asked).await?)?;
                    made["said"] = serde_json::json!({ "code": "reports.asked" });
                    Ok(made)
                })
            },
        },
        ActionDef {
            name: "reports.mine",
            permission: ASK,
            kind: ActionKind::Read,
            confirm: false,
            script_safe: false,
            summary: "The reports this person asked for, newest first",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let asked: Listed = crate::wire::read(input)?;
                    answer(list(&ctx, &asked, false).await?)
                })
            },
        },
        ActionDef {
            name: "reports.requests",
            permission: DECIDE,
            kind: ActionKind::Read,
            confirm: false,
            script_safe: false,
            summary: "Every report request, newest first, or those in one state",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let asked: Listed = crate::wire::read(input)?;
                    answer(list(&ctx, &asked, true).await?)
                })
            },
        },
        ActionDef {
            name: "reports.request",
            permission: ASK,
            kind: ActionKind::Read,
            confirm: false,
            script_safe: false,
            summary: "One report request: one's own, or anybody's to a leader",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let asked: ById = crate::wire::read(input)?;
                    with_its_file(get(&ctx, &asked.id).await?)
                })
            },
        },
        ActionDef {
            name: "reports.fulfil",
            permission: DECIDE,
            kind: ActionKind::Write,
            confirm: false,
            script_safe: false,
            summary: "Fulfil a report request with a file, a note or both, at the version read; the person who asked is told",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let given: Fulfilling = crate::wire::read(input)?;
                    let mut made = with_its_file(fulfil(&ctx, given).await?)?;
                    made["said"] = serde_json::json!({ "code": "reports.fulfilled" });
                    Ok(made)
                })
            },
        },
        ActionDef {
            name: "reports.refuse",
            permission: DECIDE,
            kind: ActionKind::Write,
            confirm: false,
            script_safe: false,
            summary: "Refuse a report request, saying why, at the version read; the person who asked is told",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let given: Refusing = crate::wire::read(input)?;
                    let mut made = answer(refuse(&ctx, given).await?)?;
                    made["said"] = serde_json::json!({ "code": "reports.refused" });
                    Ok(made)
                })
            },
        },
    ]
}
