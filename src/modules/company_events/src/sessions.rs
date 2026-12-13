//! An event's sessions (spec 188, spec 190): a time, a room, the speakers
//! with a biography and a photo, the track's tags, and the course code when
//! the session is that course's quiz.
//!
//! The public page prints the agenda from these rows and links
//! `/learn/<code>`. This module does not import trainings: the code is the
//! tie, and the course stays where it is.

use chrono::{DateTime, Utc};
use serde::Deserialize;
use surrealdb::types::SurrealValue;
use xlarge_platform::clock::{instant, stamp};
use xlarge_platform::context::Ctx;
use xlarge_platform::db::Handle;
use xlarge_platform::error::{AppError, Result};
use xlarge_platform::ids;
use xlarge_platform::wire::tidy;

use crate::model::{NewSession, Session, SessionRow, Speaker};

const FIELDS: &str = "record::id(id) AS id, record::id(event) AS event, title, \
     starts_at, ends_at, room, speakers, tags ?? [] AS tags, quiz, live, created_at";

/// How long a biography may be. A talk's note, not a paper.
const BIO: usize = 2000;

/// How long a photo address may be. The same bound a sponsor logo uses.
const PHOTO: usize = 500;

/// How many tags one session carries.
const TAGS: usize = 20;

/// How long one tag may be.
const TAG: usize = 40;

/// How many names one session holds. A pasted page is not a list of speakers.
const SPEAKERS: usize = 40;

/// Whether `now` falls in the session. The start counts and the end does not,
/// so the page embeds the stream while the session is on and the quiz can
/// follow the moment it ends.
pub fn on_air(start: DateTime<Utc>, end: DateTime<Utc>, now: DateTime<Utc>) -> bool {
    now >= start && now < end
}

/// `2026-10-20 09:30 – 10:15 Europe/Istanbul`, or both days when it crosses one.
pub fn when_of(start: DateTime<Utc>, end: DateTime<Utc>, timezone: &str) -> String {
    let opening = stamp(start, timezone);
    let closing = stamp(end, timezone);
    match (
        opening.get(..16),
        opening.get(17..),
        closing.get(..10),
        closing.get(11..16),
    ) {
        (Some(start_at), Some(zone), Some(end_day), Some(end_at))
            if opening.starts_with(end_day) =>
        {
            format!("{start_at} – {end_at} {zone}")
        }
        _ => format!("{opening} – {closing}"),
    }
}

fn view(row: SessionRow, timezone: &str) -> Session {
    let when = when_of(row.starts_at, row.ends_at, timezone);
    let who = row.speakers.join(", ");
    let tags_line = row.tags.join(", ");
    Session {
        row,
        when,
        who,
        tags_line,
    }
}

/// What the table returns. The speaker cards are another table, attached after.
#[derive(Debug, Deserialize, SurrealValue)]
struct StoredSession {
    id: String,
    event: String,
    title: String,
    starts_at: DateTime<Utc>,
    ends_at: DateTime<Utc>,
    room: Option<String>,
    #[serde(default)]
    speakers: Vec<String>,
    #[serde(default)]
    tags: Vec<String>,
    #[serde(default)]
    quiz: Option<String>,
    #[serde(default)]
    live: Option<String>,
    created_at: DateTime<Utc>,
}

#[derive(Debug, Deserialize, SurrealValue)]
struct StoredSpeaker {
    name: String,
    #[serde(default)]
    bio: Option<String>,
    #[serde(default)]
    photo: Option<String>,
}

struct Card {
    name: String,
    bio: Option<String>,
    photo: Option<String>,
}

/// The sessions of an event, the earliest first. A visitor's page reads this;
/// it does not ask who is calling.
pub async fn of_event(handle: &Handle, event: &str) -> Result<Vec<SessionRow>> {
    let mut found = handle
        .conn()
        .query(format!(
            "SELECT {FIELDS} FROM event_session
             WHERE event = type::record('event', $event) ORDER BY starts_at, id"
        ))
        .bind(("event", event.to_string()))
        .await
        .map_err(AppError::from)?;
    let stored: Vec<StoredSession> = found.take(0).map_err(AppError::from)?;
    let mut rows = Vec::with_capacity(stored.len());
    for stored in stored {
        rows.push(attach(handle, stored).await?);
    }
    Ok(rows)
}

async fn attach(handle: &Handle, stored: StoredSession) -> Result<SessionRow> {
    let cards = cards_of(handle, &stored.id).await?;
    Ok(SessionRow {
        id: stored.id,
        event: stored.event,
        title: stored.title,
        starts_at: stored.starts_at,
        ends_at: stored.ends_at,
        room: stored.room,
        speakers: stored.speakers,
        cards,
        tags: stored.tags,
        quiz: stored.quiz,
        live: stored.live,
        created_at: stored.created_at,
    })
}

async fn cards_of(handle: &Handle, session: &str) -> Result<Vec<Speaker>> {
    let mut found = handle
        .conn()
        .query(
            "SELECT name, bio, photo FROM event_speaker
             WHERE session = type::record('event_session', $talk)
             ORDER BY position, id",
        )
        .bind(("talk", session.to_string()))
        .await
        .map_err(AppError::from)?;
    let rows: Vec<StoredSpeaker> = found.take(0).map_err(AppError::from)?;
    Ok(rows
        .into_iter()
        .map(|row| Speaker {
            name: row.name,
            bio: row.bio,
            photo: row.photo,
        })
        .collect())
}

/// The same rows, with the line the organiser's screen shows.
pub async fn shown(handle: &Handle, event: &str, timezone: &str) -> Result<Vec<Session>> {
    let rows = of_event(handle, event).await?;
    Ok(rows.into_iter().map(|row| view(row, timezone)).collect())
}

/// Add a session while the event is planned. The organiser, or a manager.
pub async fn add(ctx: &Ctx, input: NewSession) -> Result<Session> {
    let handle = ctx.handle();
    let event = crate::agenda::row(handle, &input.id).await?;
    crate::agenda::may_change(ctx, &event)?;
    if !crate::agenda::is_open(&event.state) {
        return Err(AppError::new("company_events.session_while_planned").on_field("id"));
    }
    let title = tidy(Some(input.title))
        .ok_or_else(|| AppError::new("company_events.session_title_needed").on_field("title"))?;
    if title.chars().count() > 200 {
        return Err(AppError::new("company_events.session_title_long").on_field("title"));
    }
    let start = instant(input.starts_at.trim(), ctx.timezone())
        .ok_or_else(|| AppError::new("company_events.bad_moment").on_field("startsAt"))?;
    let end = instant(input.ends_at.trim(), ctx.timezone())
        .ok_or_else(|| AppError::new("company_events.bad_moment").on_field("endsAt"))?;
    if end <= start {
        return Err(AppError::new("company_events.ends_before_it_starts").on_field("endsAt"));
    }
    let room = room_of(input.room)?;
    let speakers = speakers_of(input.speakers)?;
    let cards = cards_from(&speakers, input.bios, input.photos)?;
    let tags = tags_of(input.tags)?;
    let quiz = quiz_of(input.quiz)?;
    let live = live_of(input.live)?;
    let id = ids::new_id();
    // The statement is this code's own words. Each speaker is a bound row:
    // a name, a biography or a photo from the caller never reaches the text.
    let cards_in: Vec<serde_json::Value> = cards
        .iter()
        .enumerate()
        .map(|(index, card)| {
            serde_json::json!({
                "id": ids::new_id(),
                "name": card.name,
                "bio": card.bio,
                "photo": card.photo,
                "position": i64::try_from(index).unwrap_or(i64::MAX),
            })
        })
        .collect();
    handle
        .guarded(
            "CREATE type::record('event_session', $id) SET
                 event = type::record('event', $event), title = $title,
                 starts_at = <datetime>$start, ends_at = <datetime>$end,
                 room = $room ?? NONE, speakers = $speakers, tags = $tags,
                 quiz = $quiz ?? NONE, live = $live ?? NONE;
             FOR $card IN $cards {
                 CREATE type::record('event_speaker', $card.id) SET
                     session = type::record('event_session', $id),
                     name = $card.name,
                     bio = IF ($card.bio ?? NONE) = NONE THEN NONE ELSE $card.bio END,
                     photo = IF ($card.photo ?? NONE) = NONE THEN NONE ELSE $card.photo END,
                     position = <int>$card.position;
             };",
        )
        .bind("id", &id)
        .bind("event", input.id)
        .bind("title", title)
        .bind("start", start)
        .bind("end", end)
        .bind("room", room)
        .bind("speakers", speakers)
        .bind("tags", tags)
        .bind("quiz", quiz)
        .bind("live", live)
        .bind("cards", cards_in)
        .run()
        .await?;
    let row = one(handle, &id).await?;
    Ok(view(row, ctx.timezone()))
}

pub(crate) async fn one(handle: &Handle, id: &str) -> Result<SessionRow> {
    let mut found = handle
        .conn()
        .query(format!(
            "SELECT {FIELDS} FROM type::record('event_session', $id)"
        ))
        .bind(("id", id.to_string()))
        .await
        .map_err(AppError::from)?;
    let row: Option<StoredSession> = found.take(0).map_err(AppError::from)?;
    let row =
        row.ok_or_else(|| AppError::not_found("company_events.no_such_session").with("id", id))?;
    attach(handle, row).await
}

fn room_of(text: Option<String>) -> Result<Option<String>> {
    let Some(room) = tidy(text) else {
        return Ok(None);
    };
    if room.chars().count() > 200 {
        return Err(AppError::new("company_events.bad_room").on_field("room"));
    }
    Ok(Some(room))
}

fn speakers_of(text: Option<String>) -> Result<Vec<String>> {
    let Some(text) = tidy(text) else {
        return Ok(Vec::new());
    };
    let mut names = Vec::new();
    for piece in text.split([',', '\n']) {
        let name = piece.trim();
        if name.is_empty() {
            continue;
        }
        if name.chars().count() > 120 {
            return Err(AppError::new("company_events.bad_speaker").on_field("speakers"));
        }
        names.push(name.to_string());
    }
    if names.len() > SPEAKERS {
        return Err(AppError::new("company_events.too_many_speakers").on_field("speakers"));
    }
    Ok(names)
}

/// Biographies and photos line up with the names. A session that names people
/// and says nothing more stores no speaker row: the names on the session are
/// enough, and a row from before this table stays that way.
fn cards_from(names: &[String], bios: Option<String>, photos: Option<String>) -> Result<Vec<Card>> {
    let bios = bios_of(bios, names.len())?;
    let photos = photos_of(photos, names.len())?;
    if bios.iter().all(Option::is_none) && photos.iter().all(Option::is_none) {
        return Ok(Vec::new());
    }
    Ok(names
        .iter()
        .zip(bios)
        .zip(photos)
        .map(|((name, bio), photo)| Card {
            name: name.clone(),
            bio,
            photo,
        })
        .collect())
}

fn bios_of(text: Option<String>, count: usize) -> Result<Vec<Option<String>>> {
    let Some(text) = tidy(text) else {
        return Ok(vec![None; count]);
    };
    let parts: Vec<Option<String>> = text
        .split("\n---\n")
        .map(|part| tidy(Some(part.to_string())))
        .collect();
    if parts.len() != count {
        return Err(AppError::new("company_events.speaker_bio_count").on_field("bios"));
    }
    for bio in parts.iter().flatten() {
        if bio.chars().count() > BIO {
            return Err(AppError::new("company_events.bad_speaker_bio").on_field("bios"));
        }
    }
    Ok(parts)
}

fn photos_of(text: Option<String>, count: usize) -> Result<Vec<Option<String>>> {
    let Some(text) = tidy(text) else {
        return Ok(vec![None; count]);
    };
    let parts: Vec<String> = text
        .split([',', '\n'])
        .map(str::trim)
        .filter(|part| !part.is_empty())
        .map(str::to_string)
        .collect();
    if parts.len() != count {
        return Err(AppError::new("company_events.speaker_photo_count").on_field("photos"));
    }
    let mut photos = Vec::with_capacity(parts.len());
    for photo in parts {
        if !photo_ok(&photo) {
            return Err(AppError::new("company_events.bad_speaker_photo").on_field("photos"));
        }
        photos.push(Some(photo));
    }
    Ok(photos)
}

fn photo_ok(photo: &str) -> bool {
    let lower = photo.to_ascii_lowercase();
    photo.chars().count() <= PHOTO
        && !photo.chars().any(char::is_whitespace)
        && (lower.starts_with("https://") || lower.starts_with("http://"))
}

fn tags_of(text: Option<String>) -> Result<Vec<String>> {
    let Some(text) = tidy(text) else {
        return Ok(Vec::new());
    };
    let mut tags = Vec::new();
    for piece in text.split([',', '\n']) {
        let tag = piece.trim();
        if tag.is_empty() {
            continue;
        }
        if tag.chars().count() > TAG {
            return Err(AppError::new("company_events.bad_tag").on_field("tags"));
        }
        if tags.iter().any(|kept: &String| kept == tag) {
            return Err(AppError::new("company_events.tag_twice").on_field("tags"));
        }
        tags.push(tag.to_string());
    }
    if tags.len() > TAGS {
        return Err(AppError::new("company_events.too_many_tags").on_field("tags"));
    }
    Ok(tags)
}

fn live_of(text: Option<String>) -> Result<Option<String>> {
    let Some(live) = tidy(text) else {
        return Ok(None);
    };
    if live.chars().count() > 500 {
        return Err(AppError::new("company_events.bad_live_link").on_field("live"));
    }
    Ok(Some(live))
}

fn quiz_of(text: Option<String>) -> Result<Option<String>> {
    let Some(text) = tidy(text) else {
        return Ok(None);
    };
    let code = text.to_ascii_uppercase();
    let shape = !code.is_empty()
        && code.chars().count() <= 24
        && code
            .chars()
            .all(|letter| letter.is_ascii_alphanumeric() || letter == '-');
    if !shape {
        return Err(AppError::new("company_events.bad_quiz_code").on_field("quiz"));
    }
    Ok(Some(code))
}

#[cfg(test)]
mod tests {
    use chrono::TimeZone;

    use super::on_air;

    #[test]
    fn a_session_is_live_only_while_it_is_on() {
        let start = chrono::Utc.with_ymd_and_hms(2026, 11, 17, 9, 0, 0).unwrap();
        let end = chrono::Utc
            .with_ymd_and_hms(2026, 11, 17, 10, 0, 0)
            .unwrap();
        let before = start - chrono::TimeDelta::seconds(1);
        let last = end - chrono::TimeDelta::seconds(1);
        assert!(!on_air(start, end, before));
        assert!(on_air(start, end, start));
        assert!(on_air(start, end, last));
        assert!(!on_air(start, end, end));
    }
}
