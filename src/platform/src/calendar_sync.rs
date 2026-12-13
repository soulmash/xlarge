//! A calendar shared with Google Calendar or Microsoft Graph (spec 178, B44).
//!
//! The workspace grant is the mail server's, sealed the same way. A person
//! may keep their own grant beside it (`person_account`); their events and
//! cursor stay off the workspace calendar. One pass reads only what changed
//! since the cursor, then writes a local move that the other side has not
//! yet seen. A change that came from the other side is stamped on both
//! clocks, so the next pass does not send it back.

use std::collections::HashMap;

use chrono::{DateTime, SecondsFormat, TimeDelta, Utc};
use serde_json::Value;
use surrealdb::types::SurrealValue;

use crate::db::Handle;
use crate::egress::Egress;
use crate::error::{AppError, Result};
use crate::ids;

/// Google Calendar's event collection.
const GOOGLE_EVENTS: &str = "https://www.googleapis.com/calendar/v3/calendars/primary/events";
/// Microsoft Graph's delta collection. A later pass calls the delta link
/// the previous answer gave, which stays on this host.
const GRAPH_DELTA: &str = "https://graph.microsoft.com/v1.0/me/events/delta";
/// How many pages one pass follows. Past this, the provider is not done
/// and the cursor is left where it was.
const MOST_PAGES: usize = 20;
const TITLE_MOST: usize = 500;
const REMOTE_MOST: usize = 2000;
const CURSOR_MOST: usize = 4000;

/// One event, as this workspace keeps it.
#[derive(Debug, Clone, PartialEq, SurrealValue)]
pub struct Appointment {
    pub id: String,
    pub title: String,
    pub starts_at: DateTime<Utc>,
    pub ends_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

/// What one pass did.
#[derive(Debug, Clone, PartialEq)]
pub struct Pass {
    pub pulled: u32,
    pub pushed: u32,
    pub cursor: String,
}

#[derive(Debug, Clone, SurrealValue)]
struct Link {
    item: String,
    remote_id: String,
    remote_at: DateTime<Utc>,
    local_at: DateTime<Utc>,
}

#[derive(Debug, SurrealValue)]
struct MailSide {
    auth: String,
    provider: Option<String>,
}

#[derive(Debug, Clone, SurrealValue)]
struct KeptCursor {
    cursor: String,
}

struct Remote {
    id: String,
    title: String,
    starts: DateTime<Utc>,
    ends: DateTime<Utc>,
    updated: DateTime<Utc>,
    gone: bool,
}

/// Put an event on the workspace calendar. It leaves on the next sync.
pub async fn add(
    handle: &Handle,
    title: &str,
    starts: DateTime<Utc>,
    ends: DateTime<Utc>,
    now: DateTime<Utc>,
) -> Result<Appointment> {
    let title = title_of(title)?;
    let (starts, ends) = span(starts, ends)?;
    let updated = whole_seconds(now);
    let id = ids::new_id();
    write_new(handle, &id, "", &title, starts, ends, updated).await?;
    get(handle, &id).await
}

/// Put an event on one person's calendar. The workspace pass does not see it.
pub async fn add_for(
    handle: &Handle,
    owner: &str,
    title: &str,
    starts: DateTime<Utc>,
    ends: DateTime<Utc>,
    now: DateTime<Utc>,
) -> Result<Appointment> {
    if owner.is_empty() || owner.chars().count() > 80 {
        return Err(AppError::new("calendar.sync_refused"));
    }
    let title = title_of(title)?;
    let (starts, ends) = span(starts, ends)?;
    let updated = whole_seconds(now);
    let id = ids::new_id();
    write_new(handle, &id, owner, &title, starts, ends, updated).await?;
    get(handle, &id).await
}

/// Move an event. The other side hears it once, on the next sync.
pub async fn move_to(
    handle: &Handle,
    id: &str,
    starts: DateTime<Utc>,
    ends: DateTime<Utc>,
    now: DateTime<Utc>,
) -> Result<Appointment> {
    let current = get(handle, id).await?;
    let (starts, ends) = span(starts, ends)?;
    let mut updated = whole_seconds(now);
    if updated <= current.updated_at {
        updated += TimeDelta::seconds(1);
    }
    write_item(handle, id, &current.title, starts, ends, updated).await?;
    get(handle, id).await
}

/// One event. Missing is `calendar.no_such`.
pub async fn get(handle: &Handle, id: &str) -> Result<Appointment> {
    let mut found = handle
        .conn()
        .query(
            "SELECT record::id(id) AS id, title, starts_at, ends_at, updated_at
             FROM ONLY type::record('calendar_item', $id)",
        )
        .bind(("id", id.to_string()))
        .await
        .map_err(AppError::from)?;
    let row: Option<Appointment> = found.take(0).map_err(AppError::from)?;
    row.ok_or_else(|| AppError::not_found("calendar.no_such"))
}

/// Read the other side's changes, then send ours. A still-valid access
/// token does not call the token endpoint. `now` is the clock a test moves.
pub async fn sync(handle: &Handle, egress: &Egress, now: DateTime<Utc>) -> Result<Pass> {
    let provider = provider_of(handle).await?;
    let token = crate::mail_server::refresh_grant(handle, egress, now).await?;
    one_pass(handle, egress, provider, "", provider, &token, now).await
}

/// The same pass for one person, with their own grant and their own cursor.
/// The cursor's id is the provider and the person, so it is not the workspace's.
pub async fn sync_person(
    handle: &Handle,
    egress: &Egress,
    person: &str,
    now: DateTime<Utc>,
) -> Result<Pass> {
    let (provider, token) = crate::person_account::access(handle, egress, person, now).await?;
    let cursor_id = format!("{provider}-{person}");
    one_pass(handle, egress, &provider, person, &cursor_id, &token, now).await
}

async fn one_pass(
    handle: &Handle,
    egress: &Egress,
    provider: &str,
    owner: &str,
    cursor_id: &str,
    token: &str,
    now: DateTime<Utc>,
) -> Result<Pass> {
    let kept = read_cursor(handle, cursor_id).await?;
    let (remote, cursor) = pull(egress, provider, kept.as_deref(), token).await?;
    let pulled = apply(handle, provider, owner, &remote).await?;
    save_cursor(handle, cursor_id, provider, owner, &cursor, now).await?;
    let pushed = push(handle, egress, provider, owner, token).await?;
    Ok(Pass {
        pulled,
        pushed,
        cursor,
    })
}

async fn provider_of(handle: &Handle) -> Result<&'static str> {
    let mut found = handle
        .conn()
        .query(
            "SELECT auth ?? 'password' AS auth, provider
             FROM ONLY type::record('mail_server', 'the')",
        )
        .await
        .map_err(AppError::from)?;
    let row: Option<MailSide> = found.take(0).map_err(AppError::from)?;
    match row.as_ref().and_then(|row| {
        if row.auth == "xoauth2" {
            row.provider.as_deref()
        } else {
            None
        }
    }) {
        Some("gmail") => Ok("gmail"),
        Some("outlook") => Ok("outlook"),
        _ => Err(AppError::new("calendar.sync_needs_grant")),
    }
}

async fn read_cursor(handle: &Handle, id: &str) -> Result<Option<String>> {
    let mut found = handle
        .conn()
        .query("SELECT cursor FROM ONLY type::record('calendar_cursor', $id)")
        .bind(("id", id.to_string()))
        .await
        .map_err(AppError::from)?;
    let row: Option<KeptCursor> = found.take(0).map_err(AppError::from)?;
    Ok(row.map(|row| row.cursor))
}

async fn save_cursor(
    handle: &Handle,
    id: &str,
    provider: &str,
    owner: &str,
    cursor: &str,
    now: DateTime<Utc>,
) -> Result<()> {
    if cursor.is_empty() || cursor.chars().count() > CURSOR_MOST {
        return Err(AppError::new("calendar.sync_refused"));
    }
    handle
        .guarded(
            "UPSERT type::record('calendar_cursor', $id) SET
                 provider = $provider, owner_key = $owner, cursor = $cursor,
                 taken_at = type::datetime($at)",
        )
        .bind("id", id.to_string())
        .bind("provider", provider.to_string())
        .bind("owner", owner.to_string())
        .bind("cursor", cursor.to_string())
        .bind("at", stamp(whole_seconds(now)))
        .run()
        .await?;
    Ok(())
}

async fn pull(
    egress: &Egress,
    provider: &str,
    cursor: Option<&str>,
    token: &str,
) -> Result<(Vec<Remote>, String)> {
    let mut url = list_url(provider, cursor)?;
    let mut events = Vec::new();
    for _ in 0..MOST_PAGES {
        let body = ask(egress, "GET", &url, token, None).await?;
        events.extend(read_events(provider, &body)?);
        if let Some(next) = next_page(provider, &body)? {
            url = next;
            continue;
        }
        let cursor = sync_cursor(provider, &body)?;
        return Ok((events, cursor));
    }
    Err(AppError::new("calendar.sync_refused"))
}

fn list_url(provider: &str, cursor: Option<&str>) -> Result<String> {
    match (provider, cursor.filter(|cursor| !cursor.is_empty())) {
        ("gmail", None) => Ok(GOOGLE_EVENTS.to_string()),
        ("gmail", Some(cursor)) => Ok(with_query(GOOGLE_EVENTS, "syncToken", cursor)),
        ("outlook", None) => Ok(GRAPH_DELTA.to_string()),
        ("outlook", Some(cursor)) => graph_url(cursor),
        _ => Err(AppError::new("calendar.sync_refused")),
    }
}

fn next_page(provider: &str, body: &Value) -> Result<Option<String>> {
    match provider {
        "gmail" => Ok(text_at(body, "nextPageToken")
            .map(|token| with_query(GOOGLE_EVENTS, "pageToken", &token))),
        "outlook" => match text_at(body, "@odata.nextLink") {
            Some(link) => graph_url(&link).map(Some),
            None => Ok(None),
        },
        _ => Err(AppError::new("calendar.sync_refused")),
    }
}

fn sync_cursor(provider: &str, body: &Value) -> Result<String> {
    let cursor = match provider {
        "gmail" => text_at(body, "nextSyncToken"),
        "outlook" => match text_at(body, "@odata.deltaLink") {
            Some(link) => Some(graph_url(&link)?),
            None => None,
        },
        _ => None,
    };
    cursor
        .filter(|cursor| !cursor.is_empty() && cursor.chars().count() <= CURSOR_MOST)
        .ok_or_else(|| AppError::new("calendar.sync_refused"))
}

fn read_events(provider: &str, body: &Value) -> Result<Vec<Remote>> {
    let key = if provider == "gmail" {
        "items"
    } else {
        "value"
    };
    let Some(rows) = body.get(key).and_then(Value::as_array) else {
        return Ok(Vec::new());
    };
    rows.iter().map(|row| read_one(provider, row)).collect()
}

fn read_one(provider: &str, row: &Value) -> Result<Remote> {
    let id = text_at(row, "id")
        .filter(|id| !id.is_empty() && id.chars().count() <= REMOTE_MOST)
        .ok_or_else(|| AppError::new("calendar.sync_refused"))?;
    let gone = if provider == "gmail" {
        text_at(row, "status").as_deref() == Some("cancelled")
    } else {
        row.get("@removed").is_some()
    };
    if gone {
        return Ok(Remote {
            id,
            title: String::new(),
            starts: whole_seconds(Utc::now()),
            ends: whole_seconds(Utc::now()),
            updated: updated_of(provider, row).unwrap_or_else(|| whole_seconds(Utc::now())),
            gone: true,
        });
    }
    let title_key = if provider == "gmail" {
        "summary"
    } else {
        "subject"
    };
    let named = text_at(row, title_key).unwrap_or_default();
    let title: String = if named.trim().is_empty() {
        id.clone()
    } else {
        named
    }
    .chars()
    .take(TITLE_MOST)
    .collect();
    let starts = row
        .get("start")
        .and_then(|start| text_at(start, "dateTime"))
        .and_then(|text| instant(&text))
        .ok_or_else(|| AppError::new("calendar.sync_refused"))?;
    let ends = row
        .get("end")
        .and_then(|end| text_at(end, "dateTime"))
        .and_then(|text| instant(&text))
        .ok_or_else(|| AppError::new("calendar.sync_refused"))?;
    let (starts, ends) = span(starts, ends)?;
    let updated =
        updated_of(provider, row).ok_or_else(|| AppError::new("calendar.sync_refused"))?;
    Ok(Remote {
        id,
        title,
        starts,
        ends,
        updated,
        gone: false,
    })
}

fn updated_of(provider: &str, row: &Value) -> Option<DateTime<Utc>> {
    let key = if provider == "gmail" {
        "updated"
    } else {
        "lastModifiedDateTime"
    };
    text_at(row, key)
        .and_then(|text| instant(&text))
        .map(whole_seconds)
}

async fn apply(handle: &Handle, provider: &str, owner: &str, remote: &[Remote]) -> Result<u32> {
    let links = links_of(handle, provider, owner).await?;
    let mut by_remote: HashMap<String, Link> = links
        .into_iter()
        .map(|link| (link.remote_id.clone(), link))
        .collect();
    let mut pulled = 0u32;
    for change in remote {
        if change.gone {
            if let Some(link) = by_remote.remove(&change.id) {
                forget(handle, &link.item).await?;
                pulled += 1;
            }
            continue;
        }
        if let Some(link) = by_remote.get(&change.id).cloned() {
            if change.updated <= link.remote_at {
                continue;
            }
            write_item(
                handle,
                &link.item,
                &change.title,
                change.starts,
                change.ends,
                change.updated,
            )
            .await?;
            stamp_link(handle, &link.item, change.updated).await?;
            if let Some(kept) = by_remote.get_mut(&change.id) {
                kept.remote_at = change.updated;
                kept.local_at = change.updated;
            }
            pulled += 1;
            continue;
        }
        let id = ids::new_id();
        write_linked(handle, &id, provider, owner, change).await?;
        by_remote.insert(
            change.id.clone(),
            Link {
                item: id,
                remote_id: change.id.clone(),
                remote_at: change.updated,
                local_at: change.updated,
            },
        );
        pulled += 1;
    }
    Ok(pulled)
}

async fn push(
    handle: &Handle,
    egress: &Egress,
    provider: &str,
    owner: &str,
    token: &str,
) -> Result<u32> {
    let items = items_of(handle, owner).await?;
    let links = links_of(handle, provider, owner).await?;
    let by_item: HashMap<String, Link> = links
        .into_iter()
        .map(|link| (link.item.clone(), link))
        .collect();
    let mut pushed = 0u32;
    for item in items {
        let link = by_item.get(&item.id);
        let due = link.is_none_or(|link| item.updated_at > link.local_at);
        if !due {
            continue;
        }
        let (remote_id, at) = send_one(
            egress,
            provider,
            token,
            link.map(|link| link.remote_id.as_str()),
            &item,
        )
        .await?;
        remember(handle, provider, owner, &item.id, &remote_id, at).await?;
        pushed += 1;
    }
    Ok(pushed)
}

async fn send_one(
    egress: &Egress,
    provider: &str,
    token: &str,
    remote_id: Option<&str>,
    item: &Appointment,
) -> Result<(String, DateTime<Utc>)> {
    let collection = if provider == "gmail" {
        GOOGLE_EVENTS
    } else {
        "https://graph.microsoft.com/v1.0/me/events"
    };
    let (method, url) = match remote_id {
        Some(id) => ("PATCH", joined(collection, id)),
        None => ("POST", collection.to_string()),
    };
    let body = event_body(provider, item);
    let answer = ask(egress, method, &url, token, Some(body)).await?;
    let id = text_at(&answer, "id")
        .filter(|id| !id.is_empty() && id.chars().count() <= REMOTE_MOST)
        .or_else(|| remote_id.map(str::to_string))
        .ok_or_else(|| AppError::new("calendar.sync_refused"))?;
    let at = updated_of(provider, &answer).unwrap_or(item.updated_at);
    let at = if at < item.updated_at {
        item.updated_at
    } else {
        at
    };
    Ok((id, at))
}

fn event_body(provider: &str, item: &Appointment) -> Vec<u8> {
    let starts = stamp(item.starts_at);
    let ends = stamp(item.ends_at);
    let value = if provider == "gmail" {
        serde_json::json!({
            "summary": item.title,
            "start": {"dateTime": starts},
            "end": {"dateTime": ends},
        })
    } else {
        serde_json::json!({
            "subject": item.title,
            "start": {"dateTime": starts, "timeZone": "UTC"},
            "end": {"dateTime": ends, "timeZone": "UTC"},
        })
    };
    value.to_string().into_bytes()
}

async fn items_of(handle: &Handle, owner: &str) -> Result<Vec<Appointment>> {
    let mut found = handle
        .conn()
        .query(
            "SELECT record::id(id) AS id, title, starts_at, ends_at, updated_at
             FROM calendar_item WHERE owner_key = $owner",
        )
        .bind(("owner", owner.to_string()))
        .await
        .map_err(AppError::from)?;
    found.take(0).map_err(AppError::from)
}

async fn links_of(handle: &Handle, provider: &str, owner: &str) -> Result<Vec<Link>> {
    let mut found = handle
        .conn()
        .query(
            "SELECT record::id(item) AS item, remote_id, remote_at, local_at
             FROM calendar_link WHERE provider = $provider AND owner_key = $owner",
        )
        .bind(("provider", provider.to_string()))
        .bind(("owner", owner.to_string()))
        .await
        .map_err(AppError::from)?;
    found.take(0).map_err(AppError::from)
}

async fn write_item(
    handle: &Handle,
    id: &str,
    title: &str,
    starts: DateTime<Utc>,
    ends: DateTime<Utc>,
    updated: DateTime<Utc>,
) -> Result<()> {
    handle
        .conn()
        .query(
            "UPSERT type::record('calendar_item', $id) SET
                 title = $title,
                 starts_at = type::datetime($starts),
                 ends_at = type::datetime($ends),
                 updated_at = type::datetime($updated)",
        )
        .bind(("id", id.to_string()))
        .bind(("title", title.to_string()))
        .bind(("starts", stamp(starts)))
        .bind(("ends", stamp(ends)))
        .bind(("updated", stamp(updated)))
        .await
        .and_then(|response| response.check())
        .map_err(AppError::from)?;
    Ok(())
}

async fn write_new(
    handle: &Handle,
    id: &str,
    owner: &str,
    title: &str,
    starts: DateTime<Utc>,
    ends: DateTime<Utc>,
    updated: DateTime<Utc>,
) -> Result<()> {
    handle
        .conn()
        .query(
            "UPSERT type::record('calendar_item', $id) SET
                 title = $title,
                 owner_key = $owner,
                 starts_at = type::datetime($starts),
                 ends_at = type::datetime($ends),
                 updated_at = type::datetime($updated)",
        )
        .bind(("id", id.to_string()))
        .bind(("owner", owner.to_string()))
        .bind(("title", title.to_string()))
        .bind(("starts", stamp(starts)))
        .bind(("ends", stamp(ends)))
        .bind(("updated", stamp(updated)))
        .await
        .and_then(|response| response.check())
        .map_err(AppError::from)?;
    Ok(())
}

async fn write_linked(
    handle: &Handle,
    id: &str,
    provider: &str,
    owner: &str,
    change: &Remote,
) -> Result<()> {
    handle
        .guarded(
            "UPSERT type::record('calendar_item', $id) SET
                 title = $title,
                 owner_key = $owner,
                 starts_at = type::datetime($starts),
                 ends_at = type::datetime($ends),
                 updated_at = type::datetime($updated);
             UPSERT type::record('calendar_link', $id) SET
                 item = type::record('calendar_item', $id),
                 provider = $provider,
                 owner_key = $owner,
                 remote_id = $remote,
                 remote_at = type::datetime($updated),
                 local_at = type::datetime($updated);",
        )
        .bind("id", id.to_string())
        .bind("title", change.title.clone())
        .bind("starts", stamp(change.starts))
        .bind("ends", stamp(change.ends))
        .bind("updated", stamp(change.updated))
        .bind("provider", provider.to_string())
        .bind("owner", owner.to_string())
        .bind("remote", change.id.clone())
        .run()
        .await?;
    Ok(())
}

async fn stamp_link(handle: &Handle, id: &str, at: DateTime<Utc>) -> Result<()> {
    handle
        .conn()
        .query(
            "UPDATE type::record('calendar_link', $id) SET
                 remote_at = type::datetime($at), local_at = type::datetime($at)",
        )
        .bind(("id", id.to_string()))
        .bind(("at", stamp(at)))
        .await
        .and_then(|response| response.check())
        .map_err(AppError::from)?;
    Ok(())
}

async fn remember(
    handle: &Handle,
    provider: &str,
    owner: &str,
    item: &str,
    remote_id: &str,
    at: DateTime<Utc>,
) -> Result<()> {
    handle
        .guarded(
            "UPDATE type::record('calendar_item', $item) SET updated_at = type::datetime($at);
             UPSERT type::record('calendar_link', $item) SET
                 item = type::record('calendar_item', $item),
                 provider = $provider,
                 owner_key = $owner,
                 remote_id = $remote,
                 remote_at = type::datetime($at),
                 local_at = type::datetime($at);",
        )
        .bind("item", item.to_string())
        .bind("provider", provider.to_string())
        .bind("owner", owner.to_string())
        .bind("remote", remote_id.to_string())
        .bind("at", stamp(at))
        .run()
        .await?;
    Ok(())
}

async fn forget(handle: &Handle, id: &str) -> Result<()> {
    handle
        .guarded(
            "DELETE type::record('calendar_link', $id);
             DELETE type::record('calendar_item', $id);",
        )
        .bind("id", id.to_string())
        .run()
        .await?;
    Ok(())
}

async fn ask(
    egress: &Egress,
    method: &'static str,
    url: &str,
    token: &str,
    body: Option<Vec<u8>>,
) -> Result<Value> {
    let mut headers = vec![
        ("authorization".into(), format!("Bearer {token}")),
        ("accept".into(), "application/json".into()),
    ];
    if body.is_some() {
        headers.push(("content-type".into(), "application/json".into()));
    }
    let answer = egress
        .call(method, url, headers, body.unwrap_or_default())
        .await
        .map_err(|_| AppError::new("calendar.sync_refused"))?;
    if !matches!(answer.status, 200 | 201) {
        return Err(AppError::new("calendar.sync_refused"));
    }
    serde_json::from_slice(&answer.body).map_err(|_| AppError::new("calendar.sync_refused"))
}

fn title_of(text: &str) -> Result<String> {
    let title = text.trim();
    if title.is_empty() || title.chars().count() > TITLE_MOST {
        return Err(AppError::new("calendar.title_needed").on_field("title"));
    }
    Ok(title.to_string())
}

fn span(starts: DateTime<Utc>, ends: DateTime<Utc>) -> Result<(DateTime<Utc>, DateTime<Utc>)> {
    let starts = whole_seconds(starts);
    let ends = whole_seconds(ends);
    if ends <= starts {
        return Err(AppError::new("calendar.bad_time").on_field("endsAt"));
    }
    Ok((starts, ends))
}

fn whole_seconds(at: DateTime<Utc>) -> DateTime<Utc> {
    DateTime::from_timestamp(at.timestamp(), 0).unwrap_or(at)
}

fn stamp(at: DateTime<Utc>) -> String {
    at.to_rfc3339_opts(SecondsFormat::Secs, true)
}

fn instant(text: &str) -> Option<DateTime<Utc>> {
    let text = text.trim();
    DateTime::parse_from_rfc3339(text)
        .or_else(|_| DateTime::parse_from_rfc3339(&format!("{text}Z")))
        .ok()
        .map(|at| at.with_timezone(&Utc))
}

fn text_at(value: &Value, key: &str) -> Option<String> {
    match value.get(key)? {
        Value::String(text) if !text.is_empty() => Some(text.clone()),
        other => other
            .get("datetime")
            .and_then(Value::as_str)
            .filter(|text| !text.is_empty())
            .map(str::to_string),
    }
}

fn with_query(base: &str, key: &str, value: &str) -> String {
    let mut url = reqwest::Url::parse(base).expect("a constant address");
    url.query_pairs_mut().append_pair(key, value);
    url.to_string()
}

fn joined(base: &str, id: &str) -> String {
    let mut url = reqwest::Url::parse(base).expect("a constant address");
    url.path_segments_mut().expect("a base").push(id);
    url.to_string()
}

fn graph_url(url: &str) -> Result<String> {
    let parsed = reqwest::Url::parse(url).map_err(|_| AppError::new("calendar.sync_refused"))?;
    if parsed.scheme() == "https" && parsed.host_str() == Some("graph.microsoft.com") {
        Ok(parsed.to_string())
    } else {
        Err(AppError::new("calendar.sync_refused"))
    }
}
