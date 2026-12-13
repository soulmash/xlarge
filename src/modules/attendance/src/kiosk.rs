//! Kiosk check-in (spec 178): a shared device takes a badge barcode or a
//! person and their PIN, checks them in or out at the server's moment, and
//! keeps where they were. A PIN is never stored, only a keyed digest.

use serde::Serialize;
use surrealdb::types::SurrealValue;
use xlarge_platform::context::Ctx;
use xlarge_platform::db::Handle;
use xlarge_platform::error::{AppError, Result};
use xlarge_platform::wire::tidy;

use crate::model::{KioskLine, KioskStamp, NewBadge};

const BADGE_FIELDS: &str = "record::id(id) AS id, record::id(person) AS person, badge, \
     pin_digest, active";

#[derive(Debug, Clone, SurrealValue)]
struct Badge {
    id: String,
    person: String,
    badge: Option<String>,
    pin_digest: Option<String>,
    active: bool,
}

/// The digest a PIN is kept under. A label of its own, so it cannot stand for
/// a link's tag or a survey's answer.
fn digest(handle: &Handle, pin: &str) -> String {
    handle.keyed_digest("attendance.kiosk", pin)
}

fn a_pin(pin: &str) -> Result<String> {
    let pin = pin.trim();
    if !(4..=12).contains(&pin.chars().count()) || !pin.chars().all(|ch| ch.is_ascii_digit()) {
        return Err(AppError::new("attendance.bad_pin").on_field("pin"));
    }
    Ok(pin.to_string())
}

async fn badge_of(handle: &Handle, person: &str) -> Result<Option<Badge>> {
    let mut found = handle
        .conn()
        .query(format!(
            "SELECT {BADGE_FIELDS} FROM kiosk_badge
             WHERE person = type::record('app_user', $person)"
        ))
        .bind(("person", person.to_string()))
        .await
        .map_err(AppError::from)?;
    found.take(0).map_err(AppError::from)
}

/// A manager lets a person use the shared device: a badge barcode, a PIN, or
/// both. Writing again replaces what is given and leaves the rest as it was.
pub async fn set_badge(ctx: &Ctx, input: NewBadge) -> Result<serde_json::Value> {
    let person = crate::people::person(ctx.handle(), &input.person).await?;
    let badge = tidy(input.badge).map(|badge| badge.chars().take(80).collect::<String>());
    let pin = match tidy(input.pin) {
        Some(pin) => Some(a_pin(&pin)?),
        None => None,
    };
    if badge.is_none() && pin.is_none() && badge_of(ctx.handle(), &person).await?.is_none() {
        return Err(AppError::new("attendance.badge_needed"));
    }
    let active = input.active.unwrap_or(true);
    let digest = pin.as_deref().map(|pin| digest(ctx.handle(), pin));
    ctx.handle()
        .guarded(
            "UPSERT type::record('kiosk_badge', $person) SET
                 person = type::record('app_user', $person),
                 badge = $badge ?? badge, pin_digest = $pin_digest ?? pin_digest,
                 active = $active, version = (version ?? 0) + 1;",
        )
        .bind("person", &person)
        .bind("badge", badge)
        .bind("pin_digest", digest)
        .bind("active", active)
        .run()
        .await?;
    let kept = badge_of(ctx.handle(), &person)
        .await?
        .ok_or_else(|| AppError::not_found("attendance.no_such_person"))?;
    Ok(serde_json::json!({
        "person": kept.person,
        "badge": kept.badge,
        "hasPin": kept.pin_digest.is_some(),
        "active": kept.active,
    }))
}

/// Check in or out with a badge, or with the person and their PIN (spec 178).
/// With the person out, this is a check-in; otherwise it is a check-out. The
/// optional place is kept on the line.
pub async fn stamp(ctx: &Ctx, input: KioskStamp) -> Result<serde_json::Value> {
    let handle = ctx.handle();
    let badge = tidy(input.badge);
    let pin = tidy(input.pin);
    let named = tidy(input.person);

    let found = match badge.as_deref() {
        Some(badge) => {
            let mut answer = handle
                .conn()
                .query(format!(
                    "SELECT {BADGE_FIELDS} FROM kiosk_badge
                     WHERE badge_key = fn::fold_key($badge) AND active = true"
                ))
                .bind(("badge", badge.to_string()))
                .await
                .map_err(AppError::from)?;
            let one: Option<Badge> = answer.take(0).map_err(AppError::from)?;
            one
        }
        None => match named.as_deref() {
            Some(named) => {
                let person = crate::people::person(handle, named).await?;
                badge_of(handle, &person)
                    .await?
                    .filter(|badge| badge.active)
            }
            None => None,
        },
    }
    .ok_or_else(|| AppError::new("attendance.kiosk_refused").on_field("badge"))?;

    // A badge with no PIN is a way in. A badge that has a PIN needs that PIN.
    // A PIN that is given must be the right one, whichever way the person was found.
    let pin_ok = match found.pin_digest.as_deref() {
        Some(stored) => pin
            .as_deref()
            .is_some_and(|pin| stored == digest(handle, pin)),
        None => badge.is_some(),
    };
    if !pin_ok {
        return Err(AppError::new("attendance.kiosk_refused").on_field("pin"));
    }

    let person = found.person;
    let state = crate::clock::state_now(handle, &person, ctx.now()).await?;
    let kind = if state == "out" { "in" } else { "out" };
    crate::clock::stamp_for(ctx, &person, kind, input.location).await?;
    Ok(serde_json::json!({
        "person": person,
        "kind": kind,
        "now": if kind == "in" { "in" } else { "out" },
    }))
}

/// Today's kiosk lines: who came and went, newest first, for the shared
/// device's own screen.
pub async fn today(ctx: &Ctx) -> Result<Vec<KioskLine>> {
    let mut found = ctx
        .handle()
        .conn()
        .query(
            "SELECT record::id(id) AS id, record::id(person) AS person,
                    person.email AS email, person.name AS name, kind, at, location
             FROM clock_line
             WHERE day = $day AND kind IN ['in', 'out']
             ORDER BY at DESC LIMIT 200",
        )
        .bind(("day", crate::leave::today(ctx)))
        .await
        .map_err(AppError::from)?;
    found.take(0).map_err(AppError::from)
}

/// Where today's arrivals were, for the list a device shows (kept public so
/// a test can read the same answer the screen does).
#[derive(Debug, Clone, Serialize)]
pub struct Place {
    pub location: Option<String>,
}
