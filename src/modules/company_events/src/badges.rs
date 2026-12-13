//! Printed badges (spec 190): one page per confirmed attendee, and every
//! confirmed attendee on the print-all page.
//!
//! The first column is the ticket code. The label printer draws that column
//! as the QR, so a scanner at the door reads the same secret the ticket
//! already carries. A pending, waiting or cancelled registration has no badge.

use serde::Deserialize;
use surrealdb::types::SurrealValue;
use xlarge_platform::context::Ctx;
use xlarge_platform::error::{AppError, Result};
use xlarge_platform::wire::tidy;

use crate::model::Badge;

const FIELDS: &str =
    "record::id(id) AS id, name, company ?? '' AS company, ticket.name ?? '' AS ticket";

#[derive(Debug, Deserialize, SurrealValue)]
struct Row {
    id: String,
    name: String,
    company: String,
    ticket: String,
}

/// Confirmed, and a confirmed person already checked in. Both have a badge.
fn attending(state: &str) -> bool {
    matches!(state, "confirmed" | "checked_in")
}

/// Every badge for an event, the person's name first. Its organiser, or a
/// manager: the code on the badge is the visitor's way in.
pub async fn of_event(ctx: &Ctx, event: &str) -> Result<Vec<Badge>> {
    let was = crate::agenda::row(ctx.handle(), event).await?;
    crate::agenda::may_change(ctx, &was)?;
    let mut found = ctx
        .handle()
        .conn()
        .query(format!(
            "SELECT {FIELDS} FROM event_registration
             WHERE event = type::record('event', $event)
                   AND state IN ['confirmed', 'checked_in']
             ORDER BY name, id"
        ))
        .bind(("event", event.to_string()))
        .await
        .map_err(AppError::from)?;
    let rows: Vec<Row> = found.take(0).map_err(AppError::from)?;
    let ids: Vec<String> = rows.iter().map(|row| row.id.clone()).collect();
    let codes = crate::tickets::codes_of(ctx.handle(), &ids).await?;
    let mut badges = Vec::new();
    for row in rows {
        let Some(code) = codes.get(&row.id).filter(|code| !code.is_empty()) else {
            continue;
        };
        badges.push(Badge {
            id: row.id,
            code: code.clone(),
            name: row.name,
            company: row.company,
            ticket: row.ticket,
        });
    }
    Ok(badges)
}

/// One attendee's badge. Missing is not found; not confirmed is no badge.
pub async fn one(ctx: &Ctx, id: &str) -> Result<Badge> {
    let row = crate::tickets::registration(ctx.handle(), id).await?;
    let event = crate::agenda::row(ctx.handle(), &row.event).await?;
    crate::agenda::may_change(ctx, &event)?;
    if !attending(&row.state) {
        return Err(AppError::new("company_events.no_badge").on_field("id"));
    }
    let code = row.ticket_code.clone().unwrap_or_default();
    if code.is_empty() {
        return Err(AppError::new("company_events.no_badge").on_field("id"));
    }
    let kind = crate::tickets::ticket_type(ctx.handle(), &row.ticket).await?;
    Ok(Badge {
        id: row.id,
        code,
        name: row.name,
        company: row.company.unwrap_or_default(),
        ticket: kind.name,
    })
}

/// The company printed on a confirmed attendee's badge.
pub async fn set_company(ctx: &Ctx, id: &str, company: &str) -> Result<Badge> {
    let row = crate::tickets::registration(ctx.handle(), id).await?;
    let event = crate::agenda::row(ctx.handle(), &row.event).await?;
    crate::agenda::may_change(ctx, &event)?;
    if !attending(&row.state) {
        return Err(AppError::new("company_events.no_badge").on_field("id"));
    }
    let company = tidy(Some(company.to_string()))
        .ok_or_else(|| AppError::new("company_events.company_needed").on_field("company"))?;
    if company.chars().count() > 120 {
        return Err(AppError::new("company_events.company_long").on_field("company"));
    }
    ctx.remember(&row);
    ctx.handle()
        .guarded(
            "UPDATE type::record('event_registration', $id) SET company = $company
             WHERE state IN ['confirmed', 'checked_in'];",
        )
        .bind("id", id.to_string())
        .bind("company", company)
        .run()
        .await?;
    one(ctx, id).await
}
