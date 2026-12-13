//! Appointments (spec 125): the kinds a workspace offers, with their length,
//! how many at once and the hours they are offered in; the slots of their
//! grid, read, never kept; bookings by the staff or by a customer in the
//! portal, the slot's place taken once in the statement that books it; done,
//! cancelled or a no-show; on the month.

use chrono::{DateTime, Datelike, Duration, NaiveDate, NaiveTime, Utc};
use xlarge_platform::clock::{LocalDay, instant, stamp};
use xlarge_platform::context::Ctx;
use xlarge_platform::db::Handle;
use xlarge_platform::error::{AppError, Result};
use xlarge_platform::page::{Cursor, Listing, Page};
use xlarge_platform::wire::tidy;

use crate::model::{
    Appointment, AppointmentRow, Assigning, At, Booking, Cancelling, Filter, Kind, NewType,
    Pickable, Settings, SettingsChange, Slot, SlotFilter, TypeChange, TypeFilter, TypeRow,
};

const TYPE_FIELDS: &str = "record::id(id) AS id, name, minutes, capacity, bookable, days, opens, closes, archived, version";

const FIELDS: &str = "record::id(id) AS id, record::id(kind) AS kind, kind.name AS type_name, \
     partner, starts_at, ends_at, day, \
     IF taker = NONE THEN NONE ELSE record::id(taker) END AS taker, taker.email AS taker_email, \
     note, state, cancelled_by, reason, from_portal, version";

const STALE: &str = "{\"code\":\"appointment.stale\",\"field\":\"version\"}";
const NOT_NOW: &str = "{\"code\":\"appointment.not_now\",\"field\":\"state\"}";

/// How many slots one type may cut one day into: five-minute slots round
/// the clock, and no more.
const MOST_SLOTS: usize = 288;

fn today(ctx: &Ctx) -> NaiveDate {
    ctx.today().date
}

fn a_day(text: &str, field: &str) -> Result<NaiveDate> {
    NaiveDate::parse_from_str(text.trim(), "%Y-%m-%d")
        .map_err(|_| AppError::new("appointment.bad_day").on_field(field))
}

fn a_time(text: &str, field: &str) -> Result<NaiveTime> {
    NaiveTime::parse_from_str(text.trim(), "%H:%M")
        .map_err(|_| AppError::new("appointment.bad_time").on_field(field))
}

/// "1-5" or "1,3,5", Monday 1 to Sunday 7, each once and in order.
pub fn weekdays_of(text: &str) -> Result<Vec<i64>> {
    let mut days: Vec<i64> = Vec::new();
    for part in text
        .split(',')
        .map(str::trim)
        .filter(|part| !part.is_empty())
    {
        let bad = || AppError::new("appointment.bad_weekdays").on_field("weekdays");
        let (from, to) = match part.split_once('-') {
            Some((from, to)) => (from.trim(), to.trim()),
            None => (part, part),
        };
        let from: i64 = from.parse().map_err(|_| bad())?;
        let to: i64 = to.parse().map_err(|_| bad())?;
        if !(1..=7).contains(&from) || !(1..=7).contains(&to) || from > to {
            return Err(bad());
        }
        days.extend(from..=to);
    }
    days.sort_unstable();
    days.dedup();
    if days.is_empty() {
        return Err(AppError::new("appointment.bad_weekdays").on_field("weekdays"));
    }
    Ok(days)
}

/// The days as they are typed: runs written as "1-5".
pub fn weekdays_text(days: &[i64]) -> String {
    let mut parts: Vec<String> = Vec::new();
    let mut at = 0;
    while at < days.len() {
        let mut end = at;
        while end + 1 < days.len() && days[end + 1] == days[end] + 1 {
            end += 1;
        }
        parts.push(if end > at {
            format!("{}-{}", days[at], days[end])
        } else {
            days[at].to_string()
        });
        at = end + 1;
    }
    parts.join(",")
}

/// The workspace's working days, where it keeps them (spec 112).
async fn working_days(ctx: &Ctx) -> Result<Vec<i64>> {
    if !ctx.workspace_has("attendance") {
        return Ok(vec![1, 2, 3, 4, 5]);
    }
    let (days, _) = xlarge_module_attendance::published::working_days(ctx.handle()).await?;
    let mut days: Vec<i64> = days.into_iter().map(i64::from).collect();
    days.sort_unstable();
    days.dedup();
    Ok(if days.is_empty() {
        vec![1, 2, 3, 4, 5]
    } else {
        days
    })
}

// ───────────────────────────── settings ─────────────────────────────

pub async fn settings(handle: &Handle) -> Result<Settings> {
    let mut found = handle
        .conn()
        .query(
            "SELECT portal_on, cancel_hours, version FROM type::record('appointment_settings', 'the')",
        )
        .await
        .map_err(AppError::from)?;
    let row: Option<Settings> = found.take(0).map_err(AppError::from)?;
    Ok(row.unwrap_or(Settings {
        portal_on: false,
        cancel_hours: 24,
        version: 0,
    }))
}

/// Booking in the portal turned on or off, and the hours before a customer
/// may still cancel: the owner's alone.
pub async fn set_settings(ctx: &Ctx, change: SettingsChange) -> Result<Settings> {
    if ctx.role() != xlarge_platform::identity::Role::Owner {
        return Err(AppError::forbidden("appointment.owner_sets_this"));
    }
    if change
        .cancel_hours
        .is_some_and(|hours| !(0..=720).contains(&hours))
    {
        return Err(AppError::new("appointment.bad_hours").on_field("cancelHours"));
    }
    let guarded = if change.version == 0 {
        ctx.handle().guarded(format!(
            "IF record::exists(type::record('appointment_settings', 'the')) {{ THROW '{STALE}' }};
             CREATE type::record('appointment_settings', 'the') SET
                 portal_on = $on ?? false, cancel_hours = $hours ?? 24;"
        ))
    } else {
        ctx.handle().guarded(format!(
            "LET $done = (UPDATE type::record('appointment_settings', 'the')
                 SET portal_on = $on ?? portal_on, cancel_hours = $hours ?? cancel_hours,
                     version = version + 1
                 WHERE version = $version RETURN VALUE id);
             IF array::len($done) = 0 {{ THROW '{STALE}' }};"
        ))
    };
    guarded
        .bind("on", change.portal_on)
        .bind("hours", change.cancel_hours)
        .bind("version", change.version)
        .run()
        .await?;
    settings(ctx.handle()).await
}

// ───────────────────────────── types ─────────────────────────────

pub async fn type_row(handle: &Handle, id: &str) -> Result<TypeRow> {
    let mut found = handle
        .conn()
        .query(format!(
            "SELECT {TYPE_FIELDS} FROM type::record('appointment_type', $id)"
        ))
        .bind(("id", id.trim().to_string()))
        .await
        .map_err(AppError::from)?;
    let one: Option<TypeRow> = found.take(0).map_err(AppError::from)?;
    one.ok_or_else(|| AppError::not_found("appointment.no_such_type").with("id", id))
}

fn kind_of(row: TypeRow) -> Kind {
    Kind {
        weekdays: weekdays_text(&row.days),
        hours: format!("{} – {}", row.opens, row.closes),
        in_use: !row.archived,
        row,
    }
}

pub async fn kind(handle: &Handle, id: &str) -> Result<Kind> {
    Ok(kind_of(type_row(handle, id).await?))
}

/// The types, the latest first, searched by name; archived ones too.
pub async fn kinds(handle: &Handle, filter: TypeFilter) -> Result<Listing<Kind>> {
    let page = Page {
        cursor: filter.cursor.clone(),
        limit: filter.limit.and_then(|limit| u32::try_from(limit).ok()),
        query: filter.query.clone(),
    };
    let mut conditions: Vec<&'static str> = Vec::new();
    if page.searched().is_some() {
        conditions.push("fn::fold_key(name) CONTAINS fn::fold_key($query)");
    }
    let binds = page.query_binds();
    let listing = xlarge_platform::page::read(
        handle,
        xlarge_platform::page::Source {
            table: "appointment_type",
            fields: TYPE_FIELDS,
            order_by: "id",
            sort_key: xlarge_platform::page::SortKey::Id,
            newest_first: true,
            filter: &conditions,
        },
        &page,
        binds,
        |row: &TypeRow| Cursor::by_id(row.id.clone()),
    )
    .await?;
    Ok(Listing {
        rows: listing.rows.into_iter().map(kind_of).collect(),
        next_cursor: listing.next_cursor,
    })
}

/// Every type, one page after another. The slot list and the portal need a
/// type that sits past the first page `kinds` would return on its own.
async fn every_type(handle: &Handle) -> Result<Vec<Kind>> {
    let mut cursor = None;
    let mut rows = Vec::new();
    loop {
        let page = kinds(
            handle,
            TypeFilter {
                query: None,
                cursor,
                limit: Some(i64::from(xlarge_platform::page::MAX_LIMIT)),
            },
        )
        .await?;
        let finished = page.next_cursor.is_none();
        rows.extend(page.rows);
        if finished {
            break;
        }
        cursor = page.next_cursor;
    }
    Ok(rows)
}

/// A note or a reason, or nothing. Longer than the field allows is refused
/// here, before the write, rather than as a database value error.
fn limited(text: Option<String>, field: &'static str, most: usize) -> Result<Option<String>> {
    let Some(text) = tidy(text) else {
        return Ok(None);
    };
    if text.chars().count() > most {
        return Err(AppError::new("appointment.too_long").on_field(field));
    }
    Ok(Some(text))
}

fn checked_name(text: &str) -> Result<String> {
    let text = text.trim();
    if text.is_empty() || text.chars().count() > 120 {
        return Err(AppError::new("appointment.say_it").on_field("name"));
    }
    Ok(text.to_string())
}

fn checked_hours(opens: &str, closes: &str) -> Result<(String, String)> {
    let from = a_time(opens, "opens")?;
    let to = a_time(closes, "closes")?;
    if to <= from {
        return Err(AppError::new("appointment.closes_before_it_opens").on_field("closes"));
    }
    Ok((
        from.format("%H:%M").to_string(),
        to.format("%H:%M").to_string(),
    ))
}

/// A new type: its length, how many at once (one unless given), whether a
/// customer may book it, its days (the workspace's working days unless
/// given) and its hours.
pub async fn create_type(ctx: &Ctx, input: NewType) -> Result<Kind> {
    let name = checked_name(&input.name)?;
    if !(5..=480).contains(&input.minutes) {
        return Err(AppError::new("appointment.bad_minutes").on_field("minutes"));
    }
    let capacity = input.capacity.unwrap_or(1);
    if !(1..=100).contains(&capacity) {
        return Err(AppError::new("appointment.bad_capacity").on_field("capacity"));
    }
    let days = match tidy(input.weekdays) {
        Some(typed) => weekdays_of(&typed)?,
        None => working_days(ctx).await?,
    };
    let (opens, closes) = checked_hours(&input.opens, &input.closes)?;
    let id = xlarge_platform::ids::new_id();
    ctx.handle()
        .guarded(
            "CREATE type::record('appointment_type', $id) SET name = $name, minutes = $minutes,
                 capacity = $capacity, bookable = $bookable, days = $days, opens = $opens,
                 closes = $closes;",
        )
        .bind("id", &id)
        .bind("name", name)
        .bind("minutes", input.minutes)
        .bind("capacity", capacity)
        .bind("bookable", input.bookable.unwrap_or(false))
        .bind("days", days)
        .bind("opens", opens)
        .bind("closes", closes)
        .run()
        .await?;
    kind(ctx.handle(), &id).await
}

/// A type's name, how many at once, whether a customer may book it, its
/// days or its hours, at the version read; or it put away and back. Its
/// length stays, since the appointments already on its grid have it.
pub async fn update_type(ctx: &Ctx, change: TypeChange) -> Result<Kind> {
    let was = type_row(ctx.handle(), &change.id).await?;
    let name = change.name.as_deref().map(checked_name).transpose()?;
    if change
        .capacity
        .is_some_and(|capacity| !(1..=100).contains(&capacity))
    {
        return Err(AppError::new("appointment.bad_capacity").on_field("capacity"));
    }
    let days = tidy(change.weekdays)
        .map(|typed| weekdays_of(&typed))
        .transpose()?;
    let (opens, closes) = match (change.opens, change.closes) {
        (None, None) => (None, None),
        (opens, closes) => {
            let (opens, closes) = checked_hours(
                opens.as_deref().unwrap_or(&was.opens),
                closes.as_deref().unwrap_or(&was.closes),
            )?;
            (Some(opens), Some(closes))
        }
    };
    ctx.handle()
        .guarded(format!(
            "LET $changed = (UPDATE type::record('appointment_type', $id) SET
                 name = $name ?? name, capacity = $capacity ?? capacity,
                 bookable = $bookable ?? bookable, days = $days ?? days,
                 opens = $opens ?? opens, closes = $closes ?? closes,
                 archived = $archived ?? archived, version = version + 1
             WHERE version = $version RETURN VALUE id);
             IF array::len($changed) = 0 {{ THROW '{STALE}' }};"
        ))
        .bind("id", &was.id)
        .bind("version", change.version)
        .bind("name", name)
        .bind("capacity", change.capacity)
        .bind("bookable", change.bookable)
        .bind("days", days)
        .bind("opens", opens)
        .bind("closes", closes)
        .bind("archived", change.archived)
        .run()
        .await?;
    kind(ctx.handle(), &was.id).await
}

// ───────────────────────────── slots ─────────────────────────────

/// A slot's key in its row: the start, in UTC, to the second.
fn slot_key(at: DateTime<Utc>) -> String {
    at.format("%Y-%m-%dT%H:%M:%SZ").to_string()
}

/// The starts a type's grid has on a day, where the workspace is: from its
/// opening, one length after another, each ending by its closing; none on a
/// day it is not offered or once it is put away.
fn grid(row: &TypeRow, day: NaiveDate, timezone: &str) -> Vec<(String, String, DateTime<Utc>)> {
    let weekday = i64::from(day.weekday().number_from_monday());
    if row.archived || !row.days.contains(&weekday) || row.minutes <= 0 {
        return Vec::new();
    }
    let (Ok(opens), Ok(closes)) = (a_time(&row.opens, "opens"), a_time(&row.closes, "closes"))
    else {
        return Vec::new();
    };
    let step = Duration::minutes(row.minutes);
    let mut starts = Vec::new();
    let mut at = opens;
    while at + step <= closes && starts.len() < MOST_SLOTS {
        let local = day.and_time(at).format("%Y-%m-%dT%H:%M").to_string();
        if let Some(instant) = instant(&local, timezone) {
            starts.push((at.format("%H:%M").to_string(), local, instant));
        }
        let (next, wrapped) = at.overflowing_add_signed(step);
        if wrapped != 0 {
            break;
        }
        at = next;
    }
    starts
}

/// What each slot of a type has taken, by its key.
async fn taken(handle: &Handle, kind: &str, keys: &[String]) -> Result<Vec<(String, i64)>> {
    if keys.is_empty() {
        return Ok(Vec::new());
    }
    let mut found = handle
        .conn()
        .query(
            "SELECT record::id(id)[1] AS key, taken FROM appointment_slot
                 WHERE id IN $keys.map(|$k| type::record('appointment_slot', [$kind, $k]))",
        )
        .bind(("kind", kind.to_string()))
        .bind(("keys", keys.to_vec()))
        .await
        .map_err(AppError::from)?;
    let rows: Vec<serde_json::Value> = found.take(0).map_err(AppError::from)?;
    Ok(rows
        .into_iter()
        .filter_map(|row| Some((row["key"].as_str()?.to_string(), row["taken"].as_i64()?)))
        .collect())
}

/// The slots of a type on a day, with the places left in each.
pub async fn slots_of(ctx: &Ctx, row: &TypeRow, day: NaiveDate) -> Result<Vec<Slot>> {
    let starts = grid(row, day, ctx.timezone());
    let keys: Vec<String> = starts.iter().map(|(_, _, at)| slot_key(*at)).collect();
    let taken = taken(ctx.handle(), &row.id, &keys).await?;
    let now = ctx.now();
    Ok(starts
        .into_iter()
        .map(|(time, local, at)| {
            let used = taken
                .iter()
                .find(|(key, _)| *key == slot_key(at))
                .map_or(0, |(_, used)| *used);
            let free = (row.capacity - used).max(0);
            Slot {
                id: [row.id.as_str(), "@", &local].concat(),
                kind: row.id.clone(),
                type_name: row.name.clone(),
                day: day.format("%Y-%m-%d").to_string(),
                time,
                starts_at: at,
                capacity: row.capacity,
                free,
                full: free == 0,
                open: free > 0 && at > now,
            }
        })
        .collect())
}

/// The slots of the type asked for on the day asked for, today unless
/// given; the first type in use when none is asked.
pub async fn slots(ctx: &Ctx, filter: SlotFilter, only_bookable: bool) -> Result<Vec<Slot>> {
    let day = match tidy(filter.day) {
        Some(day) => a_day(&day, "day")?,
        None => today(ctx),
    };
    let row = match tidy(filter.kind) {
        Some(kind) => Some(type_row(ctx.handle(), &kind).await?),
        None => every_type(ctx.handle())
            .await?
            .into_iter()
            .map(|kind| kind.row)
            .find(|row| !row.archived && (row.bookable || !only_bookable)),
    };
    match row {
        Some(row) if !only_bookable || row.bookable => slots_of(ctx, &row, day).await,
        _ => Ok(Vec::new()),
    }
}

/// One slot, by its id.
pub async fn slot(ctx: &Ctx, id: &str) -> Result<Slot> {
    let (kind, local) = split_slot(id)?;
    let row = type_row(ctx.handle(), &kind).await?;
    let day = a_day(&local[..10.min(local.len())], "id")?;
    let found = slots_of(ctx, &row, day).await?;
    found
        .into_iter()
        .find(|one| one.id == id.trim())
        .ok_or_else(|| AppError::new("appointment.off_the_grid").on_field("startsAt"))
}

fn split_slot(id: &str) -> Result<(String, String)> {
    id.trim()
        .split_once('@')
        .map(|(kind, local)| (kind.to_string(), local.to_string()))
        .ok_or_else(|| AppError::not_found("appointment.no_such_slot").on_field("id"))
}

// ───────────────────────────── appointments ─────────────────────────────

pub async fn row(handle: &Handle, id: &str) -> Result<AppointmentRow> {
    let mut found = handle
        .conn()
        .query(format!(
            "SELECT {FIELDS} FROM type::record('appointment', $id)"
        ))
        .bind(("id", id.trim().to_string()))
        .await
        .map_err(AppError::from)?;
    let one: Option<AppointmentRow> = found.take(0).map_err(AppError::from)?;
    one.ok_or_else(|| AppError::not_found("appointment.no_such_appointment").with("id", id))
}

fn when(row: &AppointmentRow, timezone: &str) -> String {
    let from = stamp(row.starts_at, timezone);
    let to = stamp(row.ends_at, timezone);
    let day_and_time = |text: &str| {
        let mut words = text.split(' ');
        (
            words.next().unwrap_or_default().to_string(),
            words.next().unwrap_or_default().to_string(),
        )
    };
    let ((day, start), (_, end)) = (day_and_time(&from), day_and_time(&to));
    format!("{day} {start} – {end}")
}

async fn shown(ctx: &Ctx, row: AppointmentRow) -> Result<Appointment> {
    let partner_name = xlarge_module_partners::published::by_id(ctx.handle(), &row.partner)
        .await?
        .map(|partner| partner.name);
    Ok(Appointment {
        when: when(&row, ctx.timezone()),
        booked: row.state == "booked",
        partner_name,
        row,
    })
}

pub async fn appointment(ctx: &Ctx, id: &str) -> Result<Appointment> {
    let row = row(ctx.handle(), id).await?;
    shown(ctx, row).await
}

/// The appointments of a day, or from today on, soonest first, by state,
/// searched by type and note.
pub async fn list(ctx: &Ctx, filter: Filter) -> Result<Listing<Appointment>> {
    let page = Page {
        cursor: filter.cursor.clone(),
        limit: filter.limit.and_then(|limit| u32::try_from(limit).ok()),
        query: filter.query.clone(),
    };
    let mut conditions: Vec<&'static str> = Vec::new();
    let mut binds = page.query_binds();
    match tidy(filter.day) {
        Some(day) => {
            conditions.push("day = $day");
            binds.push((
                "day",
                serde_json::json!(a_day(&day, "day")?.format("%Y-%m-%d").to_string()),
            ));
        }
        None => {
            conditions.push("day >= $from");
            binds.push((
                "from",
                serde_json::json!(today(ctx).format("%Y-%m-%d").to_string()),
            ));
        }
    }
    if let Some(state) = tidy(filter.state).filter(|state| state != "all") {
        conditions.push("state = $state");
        binds.push(("state", serde_json::json!(state)));
    }
    if page.searched().is_some() {
        conditions.push(
            "(fn::fold_key(kind.name) CONTAINS fn::fold_key($query)
              OR fn::fold_key(note ?? '') CONTAINS fn::fold_key($query))",
        );
    }
    let listing = xlarge_platform::page::read(
        ctx.handle(),
        xlarge_platform::page::Source {
            table: "appointment",
            fields: FIELDS,
            order_by: "starts_at",
            sort_key: xlarge_platform::page::SortKey::Time,
            newest_first: false,
            filter: &conditions,
        },
        &page,
        binds,
        |row: &AppointmentRow| Cursor::at(row.starts_at.to_rfc3339(), row.id.clone()),
    )
    .await?;
    let mut rows = Vec::with_capacity(listing.rows.len());
    for row in listing.rows {
        rows.push(shown(ctx, row).await?);
    }
    Ok(Listing {
        rows,
        next_cursor: listing.next_cursor,
    })
}

/// An account, by its e-mail, that may take an appointment.
async fn person(ctx: &Ctx, email: &str) -> Result<String> {
    let user = xlarge_platform::identity::get_user(ctx.handle(), email.trim())
        .await
        .map_err(|_| AppError::not_found("appointment.no_such_person").on_field("taker"))?;
    if matches!(user.state.as_str(), "disabled" | "deleted") {
        return Err(AppError::new("appointment.no_such_person").on_field("taker"));
    }
    Ok(user.id)
}

/// Where a start lies on a type's grid (869), and its slot's key.
fn on_the_grid(
    ctx: &Ctx,
    row: &TypeRow,
    starts_at: &str,
) -> Result<(DateTime<Utc>, DateTime<Utc>, String)> {
    let at = instant(starts_at, ctx.timezone())
        .ok_or_else(|| AppError::new("appointment.bad_moment").on_field("startsAt"))?;
    let day = LocalDay::of(at, ctx.timezone()).date;
    let on = grid(row, day, ctx.timezone())
        .into_iter()
        .any(|(_, _, start)| start == at);
    if !on {
        return Err(AppError::new("appointment.off_the_grid").on_field("startsAt"));
    }
    if at <= ctx.now() {
        return Err(AppError::new("appointment.in_the_past").on_field("startsAt"));
    }
    Ok((
        at,
        at + Duration::minutes(row.minutes),
        day.format("%Y-%m-%d").to_string(),
    ))
}

/// A booking on a type's grid: the slot's place taken where one is left,
/// the customer holding it once, and whoever takes it free then, all in the
/// statement that books it (867, 869, 870, 1061, 1089, 1116).
async fn book(
    ctx: &Ctx,
    kind: &str,
    partner: &str,
    starts_at: &str,
    taker: Option<String>,
    note: Option<String>,
    from_portal: bool,
) -> Result<Appointment> {
    let handle = ctx.handle();
    let row = type_row(handle, kind).await?;
    if row.archived {
        return Err(AppError::new("appointment.put_away").on_field("kind"));
    }
    if from_portal && (!row.bookable || !settings(handle).await?.portal_on) {
        return Err(AppError::forbidden("appointment.not_bookable"));
    }
    if xlarge_module_partners::published::by_id(handle, partner)
        .await?
        .is_none()
    {
        return Err(AppError::not_found("appointment.no_such_partner").on_field("partner"));
    }
    let (start, end, day) = on_the_grid(ctx, &row, starts_at)?;
    let taker = match taker {
        Some(email) => Some(person(ctx, &email).await?),
        None => None,
    };
    let key = slot_key(start);
    let note = limited(note, "note", 1000)?;
    let id = xlarge_platform::ids::new_id();
    let made = handle
        .guarded(
            "LET $counted = (UPSERT type::record('appointment_slot', [$kind, $key])
                 SET taken += 1 RETURN VALUE taken);
             IF $counted[0] > $capacity { THROW '{\"code\":\"appointment.full\",\"field\":\"startsAt\"}' };
             IF ($taker ?? NONE) != NONE {
                 UPSERT type::record('appointment_taker_day', [$taker, $day]) SET touched += 1;
                 IF array::len(SELECT VALUE id FROM appointment
                         WHERE taker = type::record('app_user', $taker) AND state = 'booked'
                           AND starts_at < <datetime> $end AND ends_at > <datetime> $start) > 0 {
                     THROW '{\"code\":\"appointment.taker_busy\",\"field\":\"taker\"}'
                 };
             };
             CREATE type::record('appointment', $id) SET
                 kind = type::record('appointment_type', $kind), partner = $partner,
                 starts_at = <datetime> $start, ends_at = <datetime> $end, day = $day,
                 taker = IF ($taker ?? NONE) = NONE THEN NONE ELSE type::record('app_user', $taker) END,
                 note = $note ?? NONE, from_portal = $portal, holds = $holds,
                 created_by = IF $portal THEN NONE ELSE type::record('app_user', $me) END;",
        )
        .bind("id", &id)
        .bind("kind", &row.id)
        .bind("key", &key)
        .bind("capacity", row.capacity)
        .bind("taker", taker)
        .bind("day", &day)
        .bind("start", start)
        .bind("end", end)
        .bind("partner", partner)
        .bind("note", note)
        .bind("portal", from_portal)
        .bind("holds", format!("{}|{key}|{partner}", row.id))
        .bind("me", ctx.actor())
        .run()
        .await;
    if let Err(err) = made {
        if err.code == "db.duplicate" || (err.status == 409 && err.code != "db.conflict") {
            return Err(AppError::conflict("appointment.booked_already").on_field("startsAt"));
        }
        return Err(err);
    }
    appointment(ctx, &id).await
}

/// A booking by the staff, for any type in use, a customer may book or not.
pub async fn create(ctx: &Ctx, input: Booking) -> Result<Appointment> {
    let partner = input
        .partner
        .trim()
        .trim_start_matches("partner:")
        .to_string();
    book(
        ctx,
        &input.kind,
        &partner,
        &input.starts_at,
        tidy(input.taker),
        input.note,
        false,
    )
    .await
}

/// Done or a no-show, from booked at the version read (1097).
async fn close(ctx: &Ctx, at: At, to: &str) -> Result<Appointment> {
    let was = row(ctx.handle(), &at.id).await?;
    ctx.handle()
        .guarded(format!(
            "LET $r = (SELECT version, state FROM ONLY type::record('appointment', $id));
             IF $r.version != $version {{ THROW '{STALE}' }};
             IF $r.state != 'booked' {{ THROW '{NOT_NOW}' }};
             LET $moved = (UPDATE type::record('appointment', $id) SET state = $to, holds = NONE,
                 version = version + 1
                 WHERE version = $version AND state = 'booked' RETURN VALUE id);
             IF array::len($moved) = 0 {{ THROW '{STALE}' }};"
        ))
        .bind("id", &was.id)
        .bind("version", at.version)
        .bind("to", to)
        .run()
        .await?;
    appointment(ctx, &was.id).await
}

pub async fn done(ctx: &Ctx, at: At) -> Result<Appointment> {
    close(ctx, at, "done").await
}

pub async fn no_show(ctx: &Ctx, at: At) -> Result<Appointment> {
    close(ctx, at, "no_show").await
}

/// Cancelled from booked at the version read, who cancelled kept, and the
/// slot's place given back in the same statement (874).
async fn cancel_as(
    ctx: &Ctx,
    was: &AppointmentRow,
    version: i64,
    by_customer: bool,
    reason: Option<String>,
) -> Result<()> {
    let reason = limited(reason, "reason", 500)?;
    ctx.handle()
        .guarded(format!(
            "LET $r = (SELECT version, state FROM ONLY type::record('appointment', $id));
             IF $r.version != $version {{ THROW '{STALE}' }};
             IF $r.state != 'booked' {{ THROW '{NOT_NOW}' }};
             LET $moved = (UPDATE type::record('appointment', $id) SET state = 'cancelled',
                 holds = NONE, cancelled_by = $by, reason = $reason ?? NONE,
                 cancelled_by_user = IF $customer THEN NONE ELSE type::record('app_user', $me) END,
                 version = version + 1
                 WHERE version = $version AND state = 'booked' RETURN VALUE id);
             IF array::len($moved) = 0 {{ THROW '{STALE}' }};
             UPDATE type::record('appointment_slot', [$kind, $key]) SET taken -= 1 WHERE taken > 0;"
        ))
        .bind("id", &was.id)
        .bind("version", version)
        .bind("by", if by_customer { "customer" } else { "staff" })
        .bind("customer", by_customer)
        .bind("reason", reason)
        .bind("me", ctx.actor())
        .bind("kind", &was.kind)
        .bind("key", slot_key(was.starts_at))
        .run()
        .await
        .map(|_| ())
}

pub async fn cancel(ctx: &Ctx, input: Cancelling) -> Result<Appointment> {
    let was = row(ctx.handle(), &input.id).await?;
    cancel_as(ctx, &was, input.version, false, input.reason).await?;
    appointment(ctx, &was.id).await
}

/// Who takes a booked appointment, named, changed or cleared at the version
/// read; free then, the appointment itself left out of the question (1062).
pub async fn assign(ctx: &Ctx, input: Assigning) -> Result<Appointment> {
    let was = row(ctx.handle(), &input.id).await?;
    if was.state != "booked" {
        return Err(AppError::new("appointment.not_booked").on_field("state"));
    }
    let taker = match tidy(input.taker) {
        Some(email) => Some(person(ctx, &email).await?),
        None => None,
    };
    ctx.handle()
        .guarded(format!(
            "IF ($taker ?? NONE) != NONE {{
                 UPSERT type::record('appointment_taker_day', [$taker, $day]) SET touched += 1;
                 IF array::len(SELECT VALUE id FROM appointment
                         WHERE taker = type::record('app_user', $taker) AND state = 'booked'
                           AND id != type::record('appointment', $id)
                           AND starts_at < <datetime> $end AND ends_at > <datetime> $start) > 0 {{
                     THROW '{{\"code\":\"appointment.taker_busy\",\"field\":\"taker\"}}'
                 }};
             }};
             LET $moved = (UPDATE type::record('appointment', $id) SET
                 taker = IF ($taker ?? NONE) = NONE THEN NONE ELSE type::record('app_user', $taker) END,
                 version = version + 1
                 WHERE version = $version AND state = 'booked' RETURN VALUE id);
             IF array::len($moved) = 0 {{ THROW '{STALE}' }};"
        ))
        .bind("id", &was.id)
        .bind("version", input.version)
        .bind("taker", taker)
        .bind("day", &was.day)
        .bind("start", was.starts_at)
        .bind("end", was.ends_at)
        .run()
        .await?;
    appointment(ctx, &was.id).await
}

/// Everybody who may sign in, to take an appointment.
pub async fn people(handle: &Handle, page: &Page) -> Result<Listing<Pickable>> {
    let listing = xlarge_platform::identity::list_users_page(handle, page).await?;
    Ok(Listing {
        rows: listing
            .rows
            .into_iter()
            .map(|user| Pickable {
                email: user.email,
                name: user.name,
            })
            .collect(),
        next_cursor: listing.next_cursor,
    })
}

/// The appointments between two days, for the month (spec 111), not
/// cancelled.
pub async fn calendar(
    ctx: &Ctx,
    range: xlarge_platform::calendar::Range,
) -> Result<serde_json::Value> {
    let mut found = ctx
        .handle()
        .conn()
        .query(
            "SELECT record::id(id) AS id, day, starts_at AS start, ends_at AS end,
                    kind.name AS title, 'screen:appointment.appointment' AS screen,
                    IF state = 'done' THEN 'success' ELSE IF state = 'no_show' THEN 'warning' ELSE 'info' END AS tone
                 FROM appointment
                 WHERE state != 'cancelled' AND day >= $from AND day <= $to
                 ORDER BY starts_at",
        )
        .bind(("from", range.from))
        .bind(("to", range.to))
        .await
        .map_err(AppError::from)?;
    let rows: Vec<serde_json::Value> = found.take(0).map_err(AppError::from)?;
    Ok(serde_json::json!({ "rows": rows }))
}

// ───────────────────────────── the portal ─────────────────────────────

/// The customer a portal session was opened for.
fn customer(ctx: &Ctx) -> Result<String> {
    ctx.principal()
        .portal
        .clone()
        .ok_or_else(|| AppError::forbidden("portal.only_for_a_customer"))
}

/// What the customer is shown of an appointment: not who takes it, nor
/// what the staff noted.
fn for_the_customer(mut one: Appointment) -> Appointment {
    one.row.taker = None;
    one.row.taker_email = None;
    one.row.note = None;
    one
}

/// The customer's own appointments, the latest first, one page at a time (866).
pub async fn portal_appointments(ctx: &Ctx, page: &Page) -> Result<Listing<Appointment>> {
    let partner = customer(ctx)?;
    let mut binds = page.query_binds();
    binds.push(("partner", serde_json::json!(partner)));
    let listing = xlarge_platform::page::read(
        ctx.handle(),
        xlarge_platform::page::Source {
            table: "appointment",
            fields: FIELDS,
            order_by: "starts_at",
            sort_key: xlarge_platform::page::SortKey::Time,
            newest_first: true,
            filter: &["partner = $partner"],
        },
        page,
        binds,
        |row: &AppointmentRow| Cursor::at(row.starts_at.to_rfc3339(), row.id.clone()),
    )
    .await?;
    let mut shown_rows = Vec::with_capacity(listing.rows.len());
    for row in listing.rows {
        shown_rows.push(for_the_customer(shown(ctx, row).await?));
    }
    Ok(Listing {
        rows: shown_rows,
        next_cursor: listing.next_cursor,
    })
}

/// One of the customer's own; another's is one not there.
pub async fn portal_appointment(ctx: &Ctx, id: &str) -> Result<Appointment> {
    let partner = customer(ctx)?;
    let row = row(ctx.handle(), id).await?;
    if row.partner != partner {
        return Err(AppError::not_found("appointment.no_such_appointment").with("id", id));
    }
    Ok(for_the_customer(shown(ctx, row).await?))
}

/// The types a customer may book, while the owner lets them.
pub async fn portal_kinds(ctx: &Ctx) -> Result<Listing<Kind>> {
    customer(ctx)?;
    if !settings(ctx.handle()).await?.portal_on {
        return Ok(Listing {
            rows: Vec::new(),
            next_cursor: None,
        });
    }
    let rows = every_type(ctx.handle())
        .await?
        .into_iter()
        .filter(|kind| kind.row.bookable && !kind.row.archived)
        .collect();
    Ok(Listing {
        rows,
        next_cursor: None,
    })
}

/// The open slots a customer may book: of the type asked for or of every
/// type they may book, on the day asked for or over the next two weeks;
/// searched by type, day and time; three hundred at most.
pub async fn portal_slots(ctx: &Ctx, filter: SlotFilter) -> Result<Vec<Slot>> {
    customer(ctx)?;
    if !settings(ctx.handle()).await?.portal_on {
        return Ok(Vec::new());
    }
    let rows: Vec<TypeRow> = match tidy(filter.kind) {
        Some(kind) => vec![type_row(ctx.handle(), &kind).await?],
        None => every_type(ctx.handle())
            .await?
            .into_iter()
            .map(|kind| kind.row)
            .collect(),
    };
    let days: Vec<NaiveDate> = match tidy(filter.day) {
        Some(day) => vec![a_day(&day, "day")?],
        None => (0..14)
            .map(|ahead| today(ctx) + Duration::days(ahead))
            .collect(),
    };
    let typed = tidy(filter.query).map(|query| xlarge_platform::import::fold(&query));
    let mut open = Vec::new();
    for day in days {
        for row in rows.iter().filter(|row| row.bookable && !row.archived) {
            for slot in slots_of(ctx, row, day).await? {
                let matches = typed.as_ref().is_none_or(|typed| {
                    xlarge_platform::import::fold(&format!(
                        "{} {} {}",
                        slot.type_name, slot.day, slot.time
                    ))
                    .contains(typed.as_str())
                });
                if slot.open && matches {
                    open.push(slot);
                }
            }
        }
        if open.len() >= 300 {
            break;
        }
    }
    open.truncate(300);
    open.sort_by_key(|slot| slot.starts_at);
    Ok(open)
}

/// One slot a customer may book.
pub async fn portal_slot(ctx: &Ctx, id: &str) -> Result<Slot> {
    customer(ctx)?;
    let (kind, _) = split_slot(id)?;
    let row = type_row(ctx.handle(), &kind).await?;
    if !row.bookable || !settings(ctx.handle()).await?.portal_on {
        return Err(AppError::forbidden("appointment.not_bookable"));
    }
    slot(ctx, id).await
}

/// A slot booked by the customer for themselves (868, 869).
pub async fn portal_book(ctx: &Ctx, id: &str) -> Result<Appointment> {
    let partner = customer(ctx)?;
    let (kind, local) = split_slot(id)?;
    let booked = book(ctx, &kind, &partner, &local, None, None, true).await?;
    Ok(for_the_customer(booked))
}

/// One of the customer's own cancelled, up to the owner's hours before it.
pub async fn portal_cancel(ctx: &Ctx, at: At) -> Result<Appointment> {
    let partner = customer(ctx)?;
    let was = row(ctx.handle(), &at.id).await?;
    if was.partner != partner {
        return Err(AppError::not_found("appointment.no_such_appointment").with("id", &at.id));
    }
    let hours = settings(ctx.handle()).await?.cancel_hours;
    if ctx.now() + Duration::hours(hours) > was.starts_at {
        return Err(AppError::new("appointment.too_late")
            .with("hours", hours.to_string())
            .on_field("state"));
    }
    cancel_as(ctx, &was, at.version, true, None).await?;
    portal_appointment(ctx, &was.id).await
}
