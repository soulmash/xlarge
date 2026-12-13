//! The public list of events (spec 190).
//!
//! `/events` lists events the board has announced for everybody that have not
//! ended, with the date, the place, how many seats are left and a link to
//! `/events/<id>`. A department or a team event stays off this page.
//! A seat is left when a ticket type still has room after the registrations
//! that hold one: pending payment, confirmed and checked in. A person on the
//! waiting list holds none. The website module's schema is not touched.

use serde::Deserialize;
use surrealdb::types::SurrealValue;
use xlarge_platform::db::Handle;
use xlarge_platform::error::{AppError, Result};

/// One announced event a visitor may open.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PublicEvent {
    pub id: String,
    pub title: String,
    pub day: String,
    pub place: Option<String>,
    /// Seats still free across every ticket type. Never below zero.
    pub seats_left: i64,
}

#[derive(Debug, Deserialize, SurrealValue)]
struct Listed {
    id: String,
    title: String,
    day: String,
    place: Option<String>,
}

/// Announced events for everybody that have not ended, the soonest first.
///
/// A department or team event is not on the public page. Staff `list` and
/// `calendar` still show them to anyone who may read events.
pub async fn upcoming(handle: &Handle) -> Result<Vec<PublicEvent>> {
    let now = handle.now();
    let mut response = handle
        .conn()
        .query(
            "SELECT record::id(id) AS id, title, day, place FROM event
             WHERE state = 'announced' AND ends_at > $now
               AND audience = 'everybody'
             ORDER BY starts_at, id",
        )
        .bind(("now", now))
        .await
        .map_err(AppError::from)?;
    let rows: Vec<Listed> = response.take(0).map_err(AppError::from)?;
    let mut listed = Vec::with_capacity(rows.len());
    for row in rows {
        listed.push(PublicEvent {
            seats_left: seats_left(handle, &row.id).await?,
            id: row.id,
            title: row.title,
            day: row.day,
            place: row.place,
        });
    }
    Ok(listed)
}

/// Seats still free on this event. A held seat is a registration waiting on
/// payment, confirmed, or already checked in.
async fn seats_left(handle: &Handle, event: &str) -> Result<i64> {
    let mut seats = handle
        .conn()
        .query(
            "RETURN <int> (math::sum((SELECT VALUE seat_limit FROM event_ticket_type
             WHERE event = type::record('event', $event))) ?? 0);",
        )
        .bind(("event", event.to_string()))
        .await
        .map_err(AppError::from)?;
    let seats: Option<i64> = seats.take(0).map_err(AppError::from)?;
    let mut held = handle
        .conn()
        .query(
            "RETURN count(SELECT id FROM event_registration
             WHERE event = type::record('event', $event)
               AND state IN ['pending_payment', 'confirmed', 'checked_in']);",
        )
        .bind(("event", event.to_string()))
        .await
        .map_err(AppError::from)?;
    let held: Option<i64> = held.take(0).map_err(AppError::from)?;
    Ok((seats.unwrap_or(0) - held.unwrap_or(0)).max(0))
}

/// The `/events` page. Words come from this module's dictionary.
pub fn list_html(language: &str, rows: &[PublicEvent]) -> String {
    let language = match language {
        "tr" | "de" => language,
        _ => "en",
    };
    let title = escape(&word(language, "company_events.public.title"));
    let mut body = format!(
        "<!DOCTYPE html><html lang=\"{language}\"><head><meta charset=\"utf-8\"><title>{title}</title></head><body><h1>{title}</h1>"
    );
    if rows.is_empty() {
        let empty = escape(&word(language, "company_events.public.empty"));
        body.push_str(&format!("<p>{empty}</p>"));
    } else {
        let date = escape(&word(language, "company_events.public.date"));
        let place_label = escape(&word(language, "company_events.public.place"));
        let seats = escape(&word(language, "company_events.public.seats"));
        let no_place = word(language, "company_events.public.no_place");
        body.push_str("<ul>");
        for row in rows {
            let href = escape(&format!("/events/{}", row.id));
            let name = escape(&row.title);
            let day = escape(&row.day);
            let place = escape(row.place.as_deref().unwrap_or(no_place.as_str()));
            body.push_str(&format!(
                "<li><a href=\"{href}\">{name}</a> <span>{date}</span> <time datetime=\"{day}\">{day}</time> <span>{place_label}</span> <span>{place}</span> <span>{seats}</span> <span>{left}</span></li>",
                left = row.seats_left,
            ));
        }
        body.push_str("</ul>");
    }
    body.push_str("</body></html>");
    body
}

fn word(language: &str, code: &str) -> String {
    xlarge_platform::i18n::say_from(crate::dictionary, language, code, &[])
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}
