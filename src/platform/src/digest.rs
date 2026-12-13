//! The figures mail (spec 178). Each person turns it on, on their own account,
//! and picks every day or every week. It stays off until they do. A scheduled
//! job sends it. The numbers are only the modules that person may see in this
//! workspace, and only the companies they belong to (spec 189). Another
//! workspace is another job, on another database.
//!
//! What those numbers are is a port (ADR 0050). This crate does not name a
//! sales, invoice or stock table. Unwired, the mail still goes and says there
//! is nothing to show.

use std::sync::OnceLock;

use serde::Deserialize;
use surrealdb::types::SurrealValue;

use crate::context::Ctx;
use crate::db::Handle;
use crate::error::{AppError, Result};
use crate::jobs::{self, NewJob, Schedule};
use crate::outgoing::{self, Outgoing};
use crate::permission;

/// Which figures to count. A false one is a module this person may not see,
/// and the port must not read it.
#[derive(Debug, Clone, Copy)]
pub struct Asked {
    pub sales: bool,
    pub collections: bool,
    pub open_invoices: bool,
    pub stock_alerts: bool,
}

/// The counts, one per asked figure. `None` is a figure that was not asked.
#[derive(Debug, Clone, Copy, Default)]
pub struct Figures {
    pub sales: Option<i64>,
    pub collections: Option<i64>,
    pub open_invoices: Option<i64>,
    pub stock_alerts: Option<i64>,
}

/// The host's answer. The platform calls it; a test stands one in.
pub trait FiguresOf: Send + Sync {
    fn figures<'a>(
        &'a self,
        ctx: &'a Ctx,
        since: &'a str,
        asked: Asked,
    ) -> futures::future::BoxFuture<'a, Result<Figures>>;
}

static PORT: OnceLock<&'static dyn FiguresOf> = OnceLock::new();

/// Say, once, who counts. A second call is ignored.
pub fn wire(port: &'static dyn FiguresOf) {
    let _ = PORT.set(port);
}

/// Whether a host has answered.
pub fn is_wired() -> bool {
    PORT.get().is_some()
}

/// The daily job. Safe at every boot: a job already here keeps when it is due.
pub async fn prepare(handle: &Handle) -> Result<()> {
    jobs::ensure(
        handle,
        NewJob {
            key: "auth.send_digest".into(),
            action: "auth.send_digest".into(),
            input: None,
            schedule: Schedule::Daily,
            every_seconds: None,
            at_hour: Some(7),
            at_minute: Some(0),
        },
        "UTC",
    )
    .await?;
    Ok(())
}

/// This person's choice, `off` when they have never set one.
pub async fn get(ctx: &Ctx) -> Result<String> {
    let mut response = ctx
        .handle()
        .conn()
        .query("SELECT digest FROM type::record('app_user', $id)")
        .bind(("id", ctx.principal().user.clone()))
        .await
        .map_err(AppError::from)?;
    let row: Option<serde_json::Value> = response.take(0).map_err(AppError::from)?;
    Ok(row
        .as_ref()
        .and_then(|row| row.get("digest"))
        .and_then(|value| value.as_str())
        .unwrap_or("off")
        .to_string())
}

#[derive(Debug, Deserialize)]
pub struct Choice {
    pub digest: String,
}

/// Turn it on or off, on the caller's own account and nobody else's.
pub async fn set(ctx: &Ctx, choice: &str) -> Result<String> {
    if !matches!(choice, "off" | "daily" | "weekly") {
        return Err(AppError::new("auth.digest.unknown").on_field("digest"));
    }
    let mut response = ctx
        .handle()
        .conn()
        .query(
            "UPDATE type::record('app_user', $id) SET digest = $digest
             RETURN record::id(id) AS id, digest",
        )
        .bind(("id", ctx.principal().user.clone()))
        .bind(("digest", choice.to_string()))
        .await
        .map_err(AppError::from)?;
    let row: Option<serde_json::Value> = response.take(0).map_err(AppError::from)?;
    row.ok_or_else(|| AppError::not_found("identity.user_not_found"))?;
    Ok(choice.to_string())
}

#[derive(Debug, Deserialize, SurrealValue)]
struct DueUser {
    id: String,
    email: String,
    digest: String,
    digest_sent_on: Option<String>,
}

/// Send what is due today, by the workspace's clock. One mail each, and a
/// second pass the same day finds the day already written and sends nothing.
pub async fn send_due(ctx: &Ctx) -> Result<usize> {
    let today = ctx.today();
    let day = today.date.format("%Y-%m-%d").to_string();
    let week = today
        .date
        .checked_sub_signed(chrono::Duration::days(7))
        .unwrap_or(today.date)
        .format("%Y-%m-%d")
        .to_string();
    let mut response = ctx
        .handle()
        .conn()
        .query(
            "SELECT record::id(id) AS id, email, digest, digest_sent_on FROM app_user
             WHERE state = 'active' AND digest IN ['daily', 'weekly']",
        )
        .await
        .map_err(AppError::from)?;
    let people: Vec<DueUser> = response.take(0).map_err(AppError::from)?;
    let mut sent = 0usize;
    for person in people {
        let due = match person.digest.as_str() {
            "daily" => person
                .digest_sent_on
                .as_deref()
                .is_none_or(|on| on < day.as_str()),
            "weekly" => person
                .digest_sent_on
                .as_deref()
                .is_none_or(|on| on <= week.as_str()),
            _ => false,
        };
        if !due {
            continue;
        }
        let Some(as_them) = ctx.as_scheduled_by(&person.id).await.ok() else {
            continue;
        };
        let since = if person.digest == "weekly" {
            week.as_str()
        } else {
            day.as_str()
        };
        let asked = asked_of(ctx, as_them.principal());
        // The job is the machine. The numbers are this person's: their
        // modules, and only the companies they belong to (spec 189).
        let figures = match PORT.get() {
            Some(port) => port.figures(&as_them, since, asked).await?,
            None => Figures::default(),
        };
        let previous = person.digest_sent_on.clone();
        if !claim(ctx, &person.id, &person.digest, &day, &week).await? {
            continue;
        }
        let (subject, body) = letter(&day, &figures);
        if let Err(err) = outgoing::queue(
            ctx,
            Outgoing {
                kind: "digest".into(),
                about: format!("{}:{day}", person.id),
                address: person.email.clone(),
                subject,
                body,
                files: Vec::new(),
                draft: false,
                for_whom: None,
            },
        )
        .await
        {
            restore(ctx, &person.id, previous.as_deref()).await?;
            return Err(err);
        }
        sent += 1;
    }
    Ok(sent)
}

/// Sales, collections, open invoices and stock alerts, and only when this
/// workspace has the module and this person may read it.
fn asked_of(ctx: &Ctx, principal: &crate::identity::Principal) -> Asked {
    let see = |module: &str| {
        ctx.workspace_has(module)
            && principal.reaches(module)
            && permission::allows_for(principal, &format!("{module}.read"))
    };
    let invoice = see("invoice");
    Asked {
        sales: see("sales"),
        collections: invoice,
        open_invoices: invoice,
        stock_alerts: see("stock"),
    }
}

fn letter(day: &str, figures: &Figures) -> (String, String) {
    let lines = [
        ("auth.digest.line.sales", figures.sales),
        ("auth.digest.line.collections", figures.collections),
        ("auth.digest.line.open_invoices", figures.open_invoices),
        ("auth.digest.line.stock_alerts", figures.stock_alerts),
    ];
    let present: Vec<(&str, i64)> = lines
        .into_iter()
        .filter_map(|(code, count)| count.map(|count| (code, count)))
        .collect();
    let subject = crate::i18n::in_every_language("auth.digest.subject", &[("day", day)]);
    let body = if present.is_empty() {
        crate::i18n::in_every_language("auth.digest.empty", &[])
    } else {
        ["tr", "en", "de"]
            .into_iter()
            .map(|language| {
                present
                    .iter()
                    .map(|(code, count)| {
                        crate::i18n::say(language, code, &[("count", &count.to_string())])
                    })
                    .collect::<Vec<_>>()
                    .join("\n")
            })
            .collect::<Vec<_>>()
            .join("\n\n---\n\n")
    };
    (subject, body)
}

async fn claim(ctx: &Ctx, id: &str, digest: &str, today: &str, week: &str) -> Result<bool> {
    let mut response = ctx
        .handle()
        .conn()
        .query(
            "UPDATE type::record('app_user', $id) SET digest_sent_on = $today
             WHERE digest = $digest AND state = 'active' AND (
                 digest_sent_on = NONE
                 OR ($digest = 'daily' AND digest_sent_on < $today)
                 OR ($digest = 'weekly' AND digest_sent_on <= $week)
             )",
        )
        .bind(("id", id.to_string()))
        .bind(("digest", digest.to_string()))
        .bind(("today", today.to_string()))
        .bind(("week", week.to_string()))
        .await
        .map_err(AppError::from)?;
    let rows: Vec<serde_json::Value> = response.take(0).map_err(AppError::from)?;
    Ok(!rows.is_empty())
}

async fn restore(ctx: &Ctx, id: &str, previous: Option<&str>) -> Result<()> {
    ctx.handle()
        .conn()
        .query("UPDATE type::record('app_user', $id) SET digest_sent_on = $previous")
        .bind(("id", id.to_string()))
        .bind(("previous", previous.map(str::to_string)))
        .await
        .map_err(AppError::from)?
        .check()
        .map_err(AppError::from)?;
    Ok(())
}
