//! Mail schedules on an event (spec 190).
//!
//! A schedule says when a registration is written to: after they register, a
//! number of hours or days before the event starts, or after it ends. The
//! type's default mails are copied when the event is made. A pass queues each
//! due one once, through the platform's mail templates and its outgoing mail.
//! The sent row is unique per schedule and registration, so a second pass
//! finds it and queues nothing.

use chrono::{DateTime, Utc};
use serde::Deserialize;
use surrealdb::types::SurrealValue;
use xlarge_platform::context::Ctx;
use xlarge_platform::db::Handle;
use xlarge_platform::error::{AppError, Result};
use xlarge_platform::ids;
use xlarge_platform::outgoing::{self, Outgoing};
use xlarge_platform::wire::tidy;

use crate::model::{EventMail, MailsSent, NewEventMail};
use crate::types::{moment_of, unit_of};

const FIELDS: &str = "record::id(id) AS id, record::id(event) AS event, moment, offset_n, \
     offset_unit, template, created_at";

/// What the outbox calls one of these, so the same schedule and registration
/// cannot be queued twice even when the sent row was not written yet.
const KIND: &str = "company_events.mail";

/// A hundred years of hours. Longer than that is not a schedule this product
/// can place on a calendar, and `Duration::hours` refuses a number that does
/// not fit in a signed millisecond count.
const MAX_HOURS: i64 = 24 * 366 * 100;

/// The schedules on one event, the one added first first.
pub async fn of_event(handle: &Handle, event: &str) -> Result<Vec<EventMail>> {
    let mut found = handle
        .conn()
        .query(format!(
            "SELECT {FIELDS} FROM event_mail
             WHERE event = type::record('event', $event) ORDER BY created_at, id"
        ))
        .bind(("event", event.to_string()))
        .await
        .map_err(AppError::from)?;
    found.take(0).map_err(AppError::from)
}

/// A schedule on an event, while it is open. The organiser, or a manager.
pub async fn add(ctx: &Ctx, input: NewEventMail) -> Result<EventMail> {
    let handle = ctx.handle();
    let event = crate::agenda::row(handle, &input.id).await?;
    crate::agenda::may_change(ctx, &event)?;
    if !crate::agenda::is_open(&event.state) {
        return Err(AppError::new("company_events.mail_while_open").on_field("id"));
    }
    let moment = moment_of(&input.moment)?;
    let unit = unit_of(&input.offset_unit)?;
    if span(input.offset_n, &unit).is_none() {
        return Err(AppError::new("company_events.bad_mail_offset").on_field("offsetN"));
    }
    let template = tidy(Some(input.template))
        .ok_or_else(|| AppError::new("company_events.mail_template_needed").on_field("template"))?;
    if template.chars().count() > 64 {
        return Err(AppError::new("company_events.mail_template_long").on_field("template"));
    }
    let id = write(handle, &input.id, &moment, input.offset_n, &unit, &template).await?;
    one(handle, &id).await
}

/// Copy a type's default mails onto a new event.
pub async fn copy_from_type(handle: &Handle, event: &str, event_type: &str) -> Result<()> {
    for mail in crate::types::mails(handle, event_type).await? {
        write(
            handle,
            event,
            &mail.moment,
            mail.offset_n,
            &mail.offset_unit,
            &mail.template,
        )
        .await?;
    }
    Ok(())
}

/// Queue every schedule that is due, once per confirmed registration.
///
/// Confirmed and checked-in registrations are written to. A registration still
/// waiting for payment, on the waiting list, or cancelled is not. A schedule
/// whose moment has not arrived yet waits. A template the mail port does not
/// know is left for a later pass, so a missing text is not recorded as sent.
pub async fn send_due(ctx: &Ctx) -> Result<MailsSent> {
    let now = ctx.now();
    let handle = ctx.handle();
    let mut queued = 0i64;
    for schedule in every(handle).await? {
        let event = crate::agenda::row(handle, &schedule.event).await?;
        if event.state == "cancelled" {
            continue;
        }
        for person in attending(handle, &schedule.event).await? {
            if already(handle, &schedule.id, &person.id).await? {
                continue;
            }
            let Some(due) = due_at(
                &schedule.moment,
                schedule.offset_n,
                &schedule.offset_unit,
                person.registered_at,
                event.starts_at,
                event.ends_at,
            ) else {
                continue;
            };
            if due > now {
                continue;
            }
            let Some(filled) =
                xlarge_platform::mail_templates::fill(ctx, &schedule.template, &person.id).await?
            else {
                continue;
            };
            let subject = filled
                .subject
                .filter(|text| !text.trim().is_empty())
                .unwrap_or(filled.title);
            if subject.trim().is_empty() {
                continue;
            }
            let mailed = outgoing::queue(
                ctx,
                Outgoing {
                    kind: KIND.into(),
                    about: format!("{}:{}", schedule.id, person.id),
                    address: person.email.clone(),
                    subject,
                    body: filled.body,
                    files: Vec::new(),
                    draft: false,
                    for_whom: None,
                },
            )
            .await?;
            let fresh = mailed.is_some();
            match note(
                handle,
                &schedule.event,
                &schedule.id,
                &person.id,
                mailed.map(|mail| mail.id),
            )
            .await
            {
                Ok(()) => {
                    if fresh {
                        queued += 1;
                    }
                }
                Err(err) if err.code == "db.duplicate" => {}
                Err(err) => return Err(err),
            }
        }
    }
    Ok(MailsSent { queued })
}

fn span(offset_n: i64, unit: &str) -> Option<chrono::Duration> {
    let hours = match unit {
        "hours" => offset_n,
        "days" => offset_n.checked_mul(24)?,
        _ => return None,
    };
    if !(0..=MAX_HOURS).contains(&hours) {
        return None;
    }
    Some(chrono::Duration::hours(hours))
}

fn due_at(
    moment: &str,
    offset_n: i64,
    unit: &str,
    registered_at: DateTime<Utc>,
    starts_at: DateTime<Utc>,
    ends_at: DateTime<Utc>,
) -> Option<DateTime<Utc>> {
    let span = span(offset_n, unit)?;
    match moment {
        "after_registration" => registered_at.checked_add_signed(span),
        "before_event" => starts_at.checked_sub_signed(span),
        "after_event" => ends_at.checked_add_signed(span),
        _ => None,
    }
}

async fn write(
    handle: &Handle,
    event: &str,
    moment: &str,
    offset_n: i64,
    unit: &str,
    template: &str,
) -> Result<String> {
    let id = ids::new_id();
    handle
        .guarded(
            "CREATE type::record('event_mail', $id) SET
                 event = type::record('event', $event), moment = $moment,
                 offset_n = $n, offset_unit = $unit, template = $template;",
        )
        .bind("id", &id)
        .bind("event", event.to_string())
        .bind("moment", moment.to_string())
        .bind("n", offset_n)
        .bind("unit", unit.to_string())
        .bind("template", template.to_string())
        .run()
        .await?;
    Ok(id)
}

async fn one(handle: &Handle, id: &str) -> Result<EventMail> {
    let mut found = handle
        .conn()
        .query(format!(
            "SELECT {FIELDS} FROM type::record('event_mail', $id)"
        ))
        .bind(("id", id.to_string()))
        .await
        .map_err(AppError::from)?;
    let row: Option<EventMail> = found.take(0).map_err(AppError::from)?;
    row.ok_or_else(|| AppError::not_found("company_events.no_such_mail").with("id", id))
}

async fn every(handle: &Handle) -> Result<Vec<EventMail>> {
    let mut found = handle
        .conn()
        .query(format!(
            "SELECT {FIELDS} FROM event_mail ORDER BY created_at, id"
        ))
        .await
        .map_err(AppError::from)?;
    found.take(0).map_err(AppError::from)
}

#[derive(Debug, Deserialize, SurrealValue)]
struct Attendee {
    id: String,
    email: String,
    registered_at: DateTime<Utc>,
}

async fn attending(handle: &Handle, event: &str) -> Result<Vec<Attendee>> {
    let mut found = handle
        .conn()
        .query(
            "SELECT record::id(id) AS id, email, registered_at FROM event_registration
             WHERE event = type::record('event', $event)
                   AND state IN ['confirmed', 'checked_in']
             ORDER BY registered_at, id",
        )
        .bind(("event", event.to_string()))
        .await
        .map_err(AppError::from)?;
    found.take(0).map_err(AppError::from)
}

async fn already(handle: &Handle, schedule: &str, registration: &str) -> Result<bool> {
    let mut found = handle
        .conn()
        .query(
            "SELECT record::id(id) AS id FROM event_mail_sent
             WHERE schedule = type::record('event_mail', $schedule)
                   AND registration = type::record('event_registration', $registration)
             LIMIT 1",
        )
        .bind(("schedule", schedule.to_string()))
        .bind(("registration", registration.to_string()))
        .await
        .map_err(AppError::from)?;
    let rows: Vec<IdOnly> = found.take(0).map_err(AppError::from)?;
    Ok(!rows.is_empty())
}

#[derive(Debug, Deserialize, SurrealValue)]
struct IdOnly {
    id: String,
}

async fn note(
    handle: &Handle,
    event: &str,
    schedule: &str,
    registration: &str,
    mail: Option<String>,
) -> Result<()> {
    let id = ids::new_id();
    handle
        .guarded(
            "CREATE type::record('event_mail_sent', $id) SET
                 event = type::record('event', $event),
                 schedule = type::record('event_mail', $schedule),
                 registration = type::record('event_registration', $registration),
                 mail = $mail ?? NONE;",
        )
        .bind("id", id)
        .bind("event", event.to_string())
        .bind("schedule", schedule.to_string())
        .bind("registration", registration.to_string())
        .bind("mail", mail)
        .run()
        .await?;
    Ok(())
}
