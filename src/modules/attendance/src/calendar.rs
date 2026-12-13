//! A resource calendar (spec 178): which hours a person or a work centre
//! works, in its own time zone, with a lunch cut out and with leave that
//! removes hours. `working_hours` is pure. Leave counting and the clock's
//! planned week read the same calendar where they used to assume a fixed
//! week.

use chrono::{DateTime, Datelike, Duration, NaiveDate, TimeZone, Utc};
use chrono_tz::Tz;
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use surrealdb::types::SurrealValue;
use xlarge_platform::context::Ctx;
use xlarge_platform::db::Handle;
use xlarge_platform::error::{AppError, Result};
use xlarge_platform::ids;
use xlarge_platform::money::Rounding;

use crate::model::Settings;

/// One open range on a weekday, minutes from local midnight. `24 * 60` is
/// the next midnight.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Span {
    pub weekday: u32,
    pub from_min: u32,
    pub to_min: u32,
}

/// An interval the calendar does not work, in UTC.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Interval {
    pub from: DateTime<Utc>,
    pub to: DateTime<Utc>,
}

/// The hours a calendar works. Pure: no database.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hours {
    pub tz: String,
    pub flexible: bool,
    pub hours_per_day: Decimal,
    pub lunch_from: Option<u32>,
    pub lunch_to: Option<u32>,
    pub spans: Vec<Span>,
}

impl Hours {
    /// The weekdays that have a span, Monday 1 to Sunday 7.
    pub fn weekdays(&self) -> Vec<u32> {
        let mut days: Vec<u32> = self.spans.iter().map(|span| span.weekday).collect();
        days.sort_unstable();
        days.dedup();
        days
    }

    fn zone(&self) -> Tz {
        self.tz.parse().unwrap_or(chrono_tz::UTC)
    }
}

/// Hours worked from `from` up to `to`, lunch and leave cut out.
///
/// A flexible calendar counts `hours_per_day` for each of its weekdays,
/// by the share of that local day the interval covers, and cuts leave the
/// same way. Any other calendar counts the clock inside its spans.
pub fn working_hours(
    calendar: &Hours,
    leaves: &[Interval],
    from: DateTime<Utc>,
    to: DateTime<Utc>,
) -> Decimal {
    if to <= from {
        return Decimal::ZERO;
    }
    if calendar.flexible {
        return flexible_hours(calendar, leaves, from, to);
    }
    let zone = calendar.zone();
    let mut seconds: i64 = 0;
    let mut day = from.with_timezone(&zone).date_naive();
    let last = to.with_timezone(&zone).date_naive();
    loop {
        let weekday = day.weekday().number_from_monday();
        for span in calendar.spans.iter().filter(|span| span.weekday == weekday) {
            let mut pieces = vec![(
                at_minute(zone, day, span.from_min),
                at_minute(zone, day, span.to_min),
            )];
            if let (Some(lunch_from), Some(lunch_to)) = (calendar.lunch_from, calendar.lunch_to) {
                pieces = cut(
                    pieces,
                    at_minute(zone, day, lunch_from),
                    at_minute(zone, day, lunch_to),
                );
            }
            for (start, end) in pieces {
                let start = start.max(from);
                let end = end.min(to);
                if end <= start {
                    continue;
                }
                let mut open = vec![(start, end)];
                for leave in leaves {
                    open = cut(open, leave.from, leave.to);
                }
                for (start, end) in open {
                    seconds += (end - start).num_seconds().max(0);
                }
            }
        }
        if day >= last {
            break;
        }
        day = day.succ_opt().expect("a day follows");
    }
    Decimal::from(seconds) / Decimal::from(3600)
}

fn flexible_hours(
    calendar: &Hours,
    leaves: &[Interval],
    from: DateTime<Utc>,
    to: DateTime<Utc>,
) -> Decimal {
    let zone = calendar.zone();
    let weekdays = calendar.weekdays();
    let mut seconds: i64 = 0;
    let mut day = from.with_timezone(&zone).date_naive();
    let last = (to - Duration::nanoseconds(1))
        .with_timezone(&zone)
        .date_naive();
    while day <= last {
        if weekdays.contains(&day.weekday().number_from_monday()) {
            let (day_start, day_end) = day_bounds(zone, day);
            let start = day_start.max(from);
            let end = day_end.min(to);
            if end > start {
                let mut open = vec![(start, end)];
                for leave in leaves {
                    open = cut(open, leave.from, leave.to);
                }
                for (start, end) in open {
                    seconds += (end - start).num_seconds().max(0);
                }
            }
        }
        day = day.succ_opt().expect("a day follows");
    }
    let whole = Decimal::from(86400);
    // A part-day of flexible hours, half up to four places: what a person reads.
    Rounding::HalfUp.apply(Decimal::from(seconds) * calendar.hours_per_day / whole, 4)
}

fn cut(
    pieces: Vec<(DateTime<Utc>, DateTime<Utc>)>,
    from: DateTime<Utc>,
    to: DateTime<Utc>,
) -> Vec<(DateTime<Utc>, DateTime<Utc>)> {
    if to <= from {
        return pieces;
    }
    let mut out = Vec::new();
    for (start, end) in pieces {
        if to <= start || from >= end {
            out.push((start, end));
            continue;
        }
        if from > start {
            out.push((start, from));
        }
        if to < end {
            out.push((to, end));
        }
    }
    out
}

fn day_bounds(zone: Tz, day: NaiveDate) -> (DateTime<Utc>, DateTime<Utc>) {
    (at_minute(zone, day, 0), at_minute(zone, day, 24 * 60))
}

fn at_minute(zone: Tz, day: NaiveDate, minutes: u32) -> DateTime<Utc> {
    if minutes >= 24 * 60 {
        let next = day.succ_opt().expect("a day follows");
        return at_minute(zone, next, minutes - 24 * 60);
    }
    let hour = minutes / 60;
    let minute = minutes % 60;
    let local = day.and_hms_opt(hour, minute, 0).expect("an hour");
    zone.from_local_datetime(&local)
        .earliest()
        .unwrap_or_else(|| zone.from_utc_datetime(&local))
        .with_timezone(&Utc)
}

/// A calendar as it is kept, with the leave that cuts its hours.
#[derive(Debug, Clone)]
pub struct Bound {
    pub id: String,
    pub name: String,
    pub hours: Hours,
    pub leaves: Vec<Interval>,
    pub person: Option<String>,
    pub centre: Option<String>,
    pub version: i64,
}

/// Leave days on this calendar: the calendar's weekdays, less a holiday and
/// less a day its leave covers completely. Half days stay half days.
pub fn counted_days(
    settings: &Settings,
    bound: Option<&Bound>,
    from: NaiveDate,
    to: NaiveDate,
    half_first: bool,
    half_last: bool,
) -> Decimal {
    let Some(bound) = bound else {
        return crate::leave::working_days(settings, from, to, half_first, half_last);
    };
    let mut holidays = settings.holidays.clone();
    let mut day = from;
    while day <= to {
        if bound
            .hours
            .weekdays()
            .contains(&day.weekday().number_from_monday())
        {
            let (start, end) = day_bounds(bound.hours.zone(), day);
            if working_hours(&bound.hours, &bound.leaves, start, end) <= Decimal::ZERO {
                holidays.push(day.format("%Y-%m-%d").to_string());
            }
        }
        day = day.succ_opt().expect("a day follows");
    }
    let shaped = Settings {
        working_days: bound.hours.weekdays(),
        holidays,
    };
    crate::leave::working_days(&shaped, from, to, half_first, half_last)
}

/// Minutes one weekday works. A flexible calendar counts `hours_per_day`
/// on a weekday that has a span. Any other calendar counts its spans and
/// cuts the lunch that falls inside them. Leave is a date, not a weekday,
/// so it is not in this figure.
pub fn minutes_of_weekday(hours: &Hours, weekday: u32) -> i64 {
    let works = hours.spans.iter().any(|span| span.weekday == weekday);
    if !works {
        return 0;
    }
    if hours.flexible {
        return Rounding::HalfUp
            .apply(hours.hours_per_day * Decimal::from(60), 0)
            .to_string()
            .parse()
            .unwrap_or(0);
    }
    let mut minutes: i64 = 0;
    for span in hours.spans.iter().filter(|span| span.weekday == weekday) {
        let mut length = i64::from(span.to_min.saturating_sub(span.from_min));
        if let (Some(from), Some(to)) = (hours.lunch_from, hours.lunch_to) {
            let start = span.from_min.max(from);
            let end = span.to_min.min(to);
            if end > start {
                length -= i64::from(end - start);
            }
        }
        minutes += length.max(0);
    }
    minutes
}

/// The minutes the calendar plans in the week of `monday`, leave cut out.
pub fn planned_minutes(bound: &Bound, monday: NaiveDate) -> i64 {
    let (start, _) = day_bounds(bound.hours.zone(), monday);
    let end_day = monday + Duration::days(7);
    let (end, _) = day_bounds(bound.hours.zone(), end_day);
    let hours = working_hours(&bound.hours, &bound.leaves, start, end);
    // Planned minutes are whole minutes, half up.
    Rounding::HalfUp
        .apply(hours * Decimal::from(60), 0)
        .to_string()
        .parse()
        .unwrap_or(0)
}

/// Dates a workspace calendar's leave covers completely, so a caller that
/// only knows weekdays and holidays still skips them.
pub fn full_days_off(bound: &Bound) -> Vec<String> {
    let mut days = Vec::new();
    for leave in &bound.leaves {
        if leave.to <= leave.from {
            continue;
        }
        let zone = bound.hours.zone();
        let mut day = leave.from.with_timezone(&zone).date_naive();
        let last = (leave.to - Duration::nanoseconds(1))
            .with_timezone(&zone)
            .date_naive();
        let mut stepped = 0;
        while day <= last && stepped < 400 {
            if bound
                .hours
                .weekdays()
                .contains(&day.weekday().number_from_monday())
            {
                let (start, end) = day_bounds(zone, day);
                if working_hours(&bound.hours, &bound.leaves, start, end) <= Decimal::ZERO {
                    days.push(day.format("%Y-%m-%d").to_string());
                }
            }
            day = day.succ_opt().expect("a day follows");
            stepped += 1;
        }
    }
    days.sort();
    days.dedup();
    days
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SpanIn {
    pub weekday: u32,
    pub hour_from: String,
    pub hour_to: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Saving {
    pub name: String,
    #[serde(default)]
    pub tz: Option<String>,
    #[serde(default)]
    pub flexible: Option<bool>,
    #[serde(default)]
    pub hours_per_day: Option<Decimal>,
    #[serde(default)]
    pub lunch_from: Option<String>,
    #[serde(default)]
    pub lunch_to: Option<String>,
    /// A person of this workspace, by address. None with no centre is the
    /// workspace's own calendar.
    #[serde(default)]
    pub person: Option<String>,
    /// A work centre's id. A calendar names a person or a centre, not both.
    #[serde(default)]
    pub centre: Option<String>,
    pub spans: Vec<SpanIn>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CalendarView {
    pub id: String,
    pub name: String,
    pub tz: String,
    pub flexible: bool,
    pub hours_per_day: Decimal,
    pub lunch_from: Option<String>,
    pub lunch_to: Option<String>,
    pub person: Option<String>,
    pub centre: Option<String>,
    pub spans: Vec<SpanView>,
    pub version: i64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SpanView {
    pub weekday: u32,
    pub hour_from: String,
    pub hour_to: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NewLeave {
    /// The calendar's id.
    pub calendar: String,
    /// A local moment `2026-11-16T09:00` in the calendar's zone, or an
    /// absolute instant.
    pub from: String,
    pub to: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct HoursAsked {
    pub from: String,
    pub to: String,
    #[serde(default)]
    pub person: Option<String>,
    #[serde(default)]
    pub centre: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HoursAnswer {
    pub hours: Decimal,
}

#[derive(Debug, Deserialize, SurrealValue)]
struct Kept {
    id: String,
    name: String,
    tz: String,
    flexible: bool,
    hours_per_day: Decimal,
    lunch_from: Option<String>,
    lunch_to: Option<String>,
    person: Option<String>,
    centre: Option<String>,
    version: i64,
}

#[derive(Debug, Deserialize, SurrealValue)]
struct KeptSpan {
    weekday: i64,
    hour_from: String,
    hour_to: String,
}

#[derive(Debug, Deserialize, SurrealValue)]
struct KeptLeave {
    from_at: DateTime<Utc>,
    to_at: DateTime<Utc>,
}

const KEPT: &str = "record::id(id) AS id, name, tz, flexible, hours_per_day, lunch_from, lunch_to, \
     IF person = NONE THEN NONE ELSE record::id(person) END AS person, centre, version";

fn hour_minutes(text: &str, field: &str, allow_midnight: bool) -> Result<u32> {
    let text = text.trim();
    if allow_midnight && text == "24:00" {
        return Ok(24 * 60);
    }
    let bad = || AppError::new("attendance.bad_hour").on_field(field);
    let (hour_text, minute_text) = text.split_once(':').ok_or_else(bad)?;
    if hour_text.len() != 2 || minute_text.len() != 2 {
        return Err(bad());
    }
    let hour: u32 = hour_text.parse().map_err(|_| bad())?;
    let minute: u32 = minute_text.parse().map_err(|_| bad())?;
    if hour > 23 || minute > 59 {
        return Err(bad());
    }
    Ok(hour * 60 + minute)
}

fn zone_of(name: &str) -> Result<Tz> {
    name.trim()
        .parse()
        .map_err(|_| AppError::new("attendance.bad_timezone").on_field("tz"))
}

fn moment(text: &str, zone: Tz, field: &str) -> Result<DateTime<Utc>> {
    let text = text.trim();
    if let Ok(absolute) = DateTime::parse_from_rfc3339(text) {
        return Ok(absolute.with_timezone(&Utc));
    }
    let bad = || AppError::new("attendance.bad_moment").on_field(field);
    let (day, time) = text.split_once('T').ok_or_else(bad)?;
    let day = NaiveDate::parse_from_str(day, "%Y-%m-%d").map_err(|_| bad())?;
    let minutes = hour_minutes(time, field, true)?;
    Ok(at_minute(zone, day, minutes))
}

enum Which {
    Person,
    Centre,
    Workspace,
    Id,
}

async fn load(handle: &Handle, which: Which, id: &str) -> Result<Option<Bound>> {
    let found = match which {
        Which::Person => {
            handle
                .conn()
                .query(format!(
                    "SELECT {KEPT} FROM resource_calendar
                     WHERE person = type::record('app_user', $id) LIMIT 1"
                ))
                .bind(("id", id.to_string()))
                .await
        }
        Which::Centre => {
            handle
                .conn()
                .query(format!(
                    "SELECT {KEPT} FROM resource_calendar WHERE centre = $id LIMIT 1"
                ))
                .bind(("id", id.to_string()))
                .await
        }
        Which::Workspace => {
            handle
                .conn()
                .query(format!(
                    "SELECT {KEPT} FROM resource_calendar
                     WHERE person = NONE AND centre = NONE LIMIT 1"
                ))
                .await
        }
        Which::Id => {
            handle
                .conn()
                .query(format!(
                    "SELECT {KEPT} FROM resource_calendar WHERE record::id(id) = $id LIMIT 1"
                ))
                .bind(("id", id.to_string()))
                .await
        }
    }
    .map_err(AppError::from)?;
    let mut found = found;
    let kept: Option<Kept> = found.take(0).map_err(AppError::from)?;
    match kept {
        Some(kept) => Ok(Some(assemble(handle, kept).await?)),
        None => Ok(None),
    }
}

async fn assemble(handle: &Handle, kept: Kept) -> Result<Bound> {
    let mut found = handle
        .conn()
        .query(
            "SELECT weekday, hour_from, hour_to FROM resource_calendar_span
                 WHERE calendar = type::record('resource_calendar', $id);
             SELECT from_at, to_at FROM resource_leave
                 WHERE calendar = type::record('resource_calendar', $id);",
        )
        .bind(("id", kept.id.clone()))
        .await
        .map_err(AppError::from)?;
    let spans: Vec<KeptSpan> = found.take(0).map_err(AppError::from)?;
    let leaves: Vec<KeptLeave> = found.take(1).map_err(AppError::from)?;
    let spans = spans
        .into_iter()
        .filter_map(|span| {
            let weekday = u32::try_from(span.weekday).ok()?;
            Some(Span {
                weekday,
                from_min: hour_minutes(&span.hour_from, "hourFrom", false).ok()?,
                to_min: hour_minutes(&span.hour_to, "hourTo", true).ok()?,
            })
        })
        .collect();
    Ok(Bound {
        id: kept.id,
        name: kept.name,
        hours: Hours {
            tz: kept.tz,
            flexible: kept.flexible,
            hours_per_day: kept.hours_per_day,
            lunch_from: kept
                .lunch_from
                .as_deref()
                .and_then(|text| hour_minutes(text, "lunchFrom", false).ok()),
            lunch_to: kept
                .lunch_to
                .as_deref()
                .and_then(|text| hour_minutes(text, "lunchTo", true).ok()),
            spans,
        },
        leaves: leaves
            .into_iter()
            .map(|leave| Interval {
                from: leave.from_at,
                to: leave.to_at,
            })
            .collect(),
        person: kept.person,
        centre: kept.centre,
        version: kept.version,
    })
}

fn view_of(bound: &Bound) -> CalendarView {
    CalendarView {
        id: bound.id.clone(),
        name: bound.name.clone(),
        tz: bound.hours.tz.clone(),
        flexible: bound.hours.flexible,
        hours_per_day: bound.hours.hours_per_day,
        lunch_from: bound.hours.lunch_from.map(show_minutes),
        lunch_to: bound.hours.lunch_to.map(show_minutes),
        person: bound.person.clone(),
        centre: bound.centre.clone(),
        spans: bound
            .hours
            .spans
            .iter()
            .map(|span| SpanView {
                weekday: span.weekday,
                hour_from: show_minutes(span.from_min),
                hour_to: show_minutes(span.to_min),
            })
            .collect(),
        version: bound.version,
    }
}

fn show_minutes(minutes: u32) -> String {
    if minutes >= 24 * 60 {
        return "24:00".into();
    }
    format!("{:02}:{:02}", minutes / 60, minutes % 60)
}

/// The workspace's own calendar, when one is kept.
pub async fn workspace(handle: &Handle) -> Result<Option<Bound>> {
    load(handle, Which::Workspace, "").await
}

/// The calendar bound to this person, or the workspace's own.
pub async fn for_person(handle: &Handle, person: &str) -> Result<Option<Bound>> {
    if let Some(bound) = load(handle, Which::Person, person).await? {
        return Ok(Some(bound));
    }
    workspace(handle).await
}

/// The calendar bound to this work centre.
pub async fn for_centre(handle: &Handle, centre: &str) -> Result<Option<Bound>> {
    load(handle, Which::Centre, centre.trim()).await
}

/// Planned minutes for the clock: the person's calendar, else the
/// workspace's, else nothing.
pub async fn planned_for(handle: &Handle, person: &str, monday: NaiveDate) -> Result<i64> {
    Ok(match for_person(handle, person).await? {
        Some(bound) => planned_minutes(&bound, monday),
        None => 0,
    })
}

pub async fn calendars(handle: &Handle) -> Result<Vec<CalendarView>> {
    let mut found = handle
        .conn()
        .query(format!(
            "SELECT {KEPT} FROM resource_calendar ORDER BY name"
        ))
        .await
        .map_err(AppError::from)?;
    let rows: Vec<Kept> = found.take(0).map_err(AppError::from)?;
    let mut views = Vec::with_capacity(rows.len());
    for kept in rows {
        views.push(view_of(&assemble(handle, kept).await?));
    }
    Ok(views)
}

/// Write the calendar for one subject. Writing it again replaces its spans
/// and keeps its leave.
pub async fn save(ctx: &Ctx, input: Saving) -> Result<CalendarView> {
    let handle = ctx.handle();
    let name = input.name.trim();
    if name.is_empty() || name.len() > 80 {
        return Err(AppError::new("attendance.name_needed").on_field("name"));
    }
    let tz = input.tz.unwrap_or_else(|| ctx.timezone().to_string());
    let zone = zone_of(&tz)?;
    let flexible = input.flexible.unwrap_or(false);
    let hours_per_day = input.hours_per_day.unwrap_or(Decimal::from(8));
    if hours_per_day <= Decimal::ZERO || hours_per_day > Decimal::from(24) {
        return Err(AppError::new("attendance.bad_hours").on_field("hoursPerDay"));
    }
    let lunch_from = match input
        .lunch_from
        .as_deref()
        .map(str::trim)
        .filter(|text| !text.is_empty())
    {
        Some(text) => Some(hour_minutes(text, "lunchFrom", false)?),
        None => None,
    };
    let lunch_to = match input
        .lunch_to
        .as_deref()
        .map(str::trim)
        .filter(|text| !text.is_empty())
    {
        Some(text) => Some(hour_minutes(text, "lunchTo", true)?),
        None => None,
    };
    match (lunch_from, lunch_to) {
        (None, None) => {}
        (Some(from), Some(to)) if from < to => {}
        _ => return Err(AppError::new("attendance.bad_hour").on_field("lunchFrom")),
    }
    if input.spans.is_empty() {
        return Err(AppError::new("attendance.bad_span").on_field("spans"));
    }
    let mut spans = Vec::with_capacity(input.spans.len());
    for span in &input.spans {
        if !(1..=7).contains(&span.weekday) {
            return Err(AppError::new("attendance.bad_working_days").on_field("weekday"));
        }
        let from_min = hour_minutes(&span.hour_from, "hourFrom", false)?;
        let to_min = hour_minutes(&span.hour_to, "hourTo", true)?;
        if to_min <= from_min {
            return Err(AppError::new("attendance.bad_hour").on_field("hourTo"));
        }
        spans.push(Span {
            weekday: span.weekday,
            from_min,
            to_min,
        });
    }
    let person = match input
        .person
        .as_deref()
        .map(str::trim)
        .filter(|text| !text.is_empty())
    {
        Some(named) => Some(crate::people::person(handle, named).await?),
        None => None,
    };
    let centre = input
        .centre
        .as_deref()
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .map(str::to_string);
    if person.is_some() && centre.is_some() {
        return Err(AppError::new("attendance.calendar_one_subject").on_field("centre"));
    }
    if let Some(centre) = &centre
        && centre.len() > 80
    {
        return Err(AppError::new("attendance.bad_span").on_field("centre"));
    }
    let existing = match (&person, &centre) {
        (Some(person), None) => load(handle, Which::Person, person).await?,
        (None, Some(centre)) => load(handle, Which::Centre, centre).await?,
        _ => workspace(handle).await?,
    };
    let id = existing
        .as_ref()
        .map(|bound| bound.id.clone())
        .unwrap_or_else(ids::new_id);
    if let Some(existing) = &existing {
        ctx.remember(&view_of(existing));
    }
    let lunch_from_text = lunch_from.map(show_minutes);
    let lunch_to_text = lunch_to.map(show_minutes);
    let spans_in: Vec<serde_json::Value> = spans
        .iter()
        .map(|span| {
            serde_json::json!({
                "weekday": span.weekday,
                "hour_from": show_minutes(span.from_min),
                "hour_to": show_minutes(span.to_min),
            })
        })
        .collect();
    let hours_text = hours_per_day.to_string();
    let zone_name = zone.name();
    let written = if existing.is_some() {
        let body = "UPDATE type::record('resource_calendar', $id) SET
             name = $name, tz = $tz, flexible = $flexible,
             hours_per_day = <decimal>$hours,
             lunch_from = $lunch_from ?? NONE, lunch_to = $lunch_to ?? NONE,
             version = version + 1;
         DELETE resource_calendar_span WHERE calendar = type::record('resource_calendar', $id);
         FOR $span IN $spans {
             CREATE resource_calendar_span SET
                 calendar = type::record('resource_calendar', $id),
                 weekday = $span.weekday, hour_from = $span.hour_from, hour_to = $span.hour_to;
         };";
        handle
            .guarded(body)
            .bind("id", &id)
            .bind("name", name)
            .bind("tz", zone_name)
            .bind("flexible", flexible)
            .bind("hours", hours_text.clone())
            .bind("lunch_from", lunch_from_text.clone())
            .bind("lunch_to", lunch_to_text.clone())
            .bind("spans", spans_in.clone())
            .run()
            .await
    } else {
        let body = "CREATE type::record('resource_calendar', $id) SET
             name = $name, tz = $tz, flexible = $flexible,
             hours_per_day = <decimal>$hours,
             lunch_from = $lunch_from ?? NONE, lunch_to = $lunch_to ?? NONE,
             person = IF ($person ?? NONE) = NONE THEN NONE
                      ELSE type::record('app_user', $person) END,
             centre = $centre ?? NONE;
         FOR $span IN $spans {
             CREATE resource_calendar_span SET
                 calendar = type::record('resource_calendar', $id),
                 weekday = $span.weekday, hour_from = $span.hour_from, hour_to = $span.hour_to;
         };";
        handle
            .guarded(body)
            .bind("id", &id)
            .bind("name", name)
            .bind("tz", zone_name)
            .bind("flexible", flexible)
            .bind("hours", hours_text)
            .bind("lunch_from", lunch_from_text)
            .bind("lunch_to", lunch_to_text)
            .bind("person", person.clone())
            .bind("centre", centre.clone())
            .bind("spans", spans_in)
            .run()
            .await
    };
    written.map_err(|err| {
        if err.code == "db.duplicate" {
            AppError::new("attendance.calendar_taken").on_field("name")
        } else {
            err
        }
    })?;
    let bound = load(handle, Which::Id, &id)
        .await?
        .ok_or_else(|| AppError::not_found("attendance.no_such_calendar"))?;
    Ok(view_of(&bound))
}

pub async fn add_leave(ctx: &Ctx, input: NewLeave) -> Result<CalendarView> {
    let handle = ctx.handle();
    let bound = load(handle, Which::Id, input.calendar.trim())
        .await?
        .ok_or_else(|| AppError::not_found("attendance.no_such_calendar").on_field("calendar"))?;
    let zone = zone_of(&bound.hours.tz)?;
    let from = moment(&input.from, zone, "from")?;
    let to = moment(&input.to, zone, "to")?;
    if to <= from {
        return Err(AppError::new("attendance.ends_before_it_starts").on_field("to"));
    }
    handle
        .guarded(
            "CREATE resource_leave SET calendar = type::record('resource_calendar', $id),
                 from_at = <datetime>$from, to_at = <datetime>$to;",
        )
        .bind("id", &bound.id)
        .bind("from", from)
        .bind("to", to)
        .run()
        .await?;
    let bound = load(handle, Which::Id, &bound.id)
        .await?
        .ok_or_else(|| AppError::not_found("attendance.no_such_calendar"))?;
    Ok(view_of(&bound))
}

pub async fn hours_between(ctx: &Ctx, input: HoursAsked) -> Result<HoursAnswer> {
    let handle = ctx.handle();
    let bound = if let Some(centre) = input
        .centre
        .as_deref()
        .map(str::trim)
        .filter(|text| !text.is_empty())
    {
        for_centre(handle, centre)
            .await?
            .ok_or_else(|| AppError::not_found("attendance.no_such_calendar").on_field("centre"))?
    } else if let Some(person) = input
        .person
        .as_deref()
        .map(str::trim)
        .filter(|text| !text.is_empty())
    {
        let person = crate::people::person(handle, person).await?;
        for_person(handle, &person)
            .await?
            .ok_or_else(|| AppError::not_found("attendance.no_such_calendar").on_field("person"))?
    } else {
        workspace(handle)
            .await?
            .ok_or_else(|| AppError::not_found("attendance.no_such_calendar"))?
    };
    let zone = zone_of(&bound.hours.tz)?;
    let from = moment(&input.from, zone, "from")?;
    let to = moment(&input.to, zone, "to")?;
    Ok(HoursAnswer {
        hours: working_hours(&bound.hours, &bound.leaves, from, to),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    fn office() -> Hours {
        Hours {
            tz: "Europe/Istanbul".into(),
            flexible: false,
            hours_per_day: Decimal::from(8),
            lunch_from: Some(12 * 60),
            lunch_to: Some(13 * 60),
            spans: (1..=5)
                .map(|weekday| Span {
                    weekday,
                    from_min: 8 * 60,
                    to_min: 17 * 60,
                })
                .collect(),
        }
    }

    fn utc(text: &str) -> DateTime<Utc> {
        DateTime::parse_from_rfc3339(text)
            .expect("a moment")
            .with_timezone(&Utc)
    }

    #[test]
    fn a_weekday_is_the_spans_with_lunch_cut_and_a_closed_day_is_nothing() {
        let calendar = office();
        assert_eq!(minutes_of_weekday(&calendar, 1), 8 * 60);
        assert_eq!(minutes_of_weekday(&calendar, 6), 0);
        let mut flexible = calendar.clone();
        flexible.flexible = true;
        flexible.hours_per_day = Decimal::from(6);
        assert_eq!(minutes_of_weekday(&flexible, 2), 6 * 60);
    }

    #[test]
    fn a_monday_is_eight_hours_once_lunch_is_cut_and_leave_cuts_the_morning() {
        let calendar = office();
        // Monday 2027-04-19 08:00–17:00 in Istanbul is 05:00–14:00 UTC.
        let from = utc("2027-04-19T05:00:00Z");
        let to = utc("2027-04-19T14:00:00Z");
        assert_eq!(working_hours(&calendar, &[], from, to), Decimal::from(8));
        let morning = Interval {
            from: utc("2027-04-19T05:00:00Z"),
            to: utc("2027-04-19T09:00:00Z"),
        };
        assert_eq!(
            working_hours(&calendar, &[morning], from, to),
            Decimal::from(4),
            "08:00–12:00 is leave; the afternoon remains"
        );
        assert_eq!(
            working_hours(&calendar, &[], to, from),
            Decimal::ZERO,
            "a range that ends first is no time"
        );
    }

    #[test]
    fn flexible_hours_count_the_day_and_a_full_days_leave_removes_it() {
        let calendar = Hours {
            flexible: true,
            hours_per_day: Decimal::new(75, 1),
            ..office()
        };
        let zone: Tz = "Europe/Istanbul".parse().expect("a zone");
        let start = zone
            .with_ymd_and_hms(2027, 4, 19, 0, 0, 0)
            .unwrap()
            .with_timezone(&Utc);
        let end = zone
            .with_ymd_and_hms(2027, 4, 24, 0, 0, 0)
            .unwrap()
            .with_timezone(&Utc);
        assert_eq!(
            working_hours(&calendar, &[], start, end),
            Decimal::new(375, 1),
            "Monday to Friday at 7.5 hours"
        );
        let tuesday = Interval {
            from: zone
                .with_ymd_and_hms(2027, 4, 20, 0, 0, 0)
                .unwrap()
                .with_timezone(&Utc),
            to: zone
                .with_ymd_and_hms(2027, 4, 21, 0, 0, 0)
                .unwrap()
                .with_timezone(&Utc),
        };
        assert_eq!(
            working_hours(&calendar, &[tuesday], start, end),
            Decimal::from(30)
        );
    }

    #[test]
    fn a_weekend_and_another_zone_add_nothing_outside_the_spans() {
        let calendar = office();
        // Saturday 2027-04-17, a full Istanbul day.
        let from = utc("2027-04-16T21:00:00Z");
        let to = utc("2027-04-17T21:00:00Z");
        assert_eq!(working_hours(&calendar, &[], from, to), Decimal::ZERO);
        let mut utc_calendar = office();
        utc_calendar.tz = "UTC".into();
        utc_calendar.lunch_from = None;
        utc_calendar.lunch_to = None;
        utc_calendar.spans = vec![Span {
            weekday: 1,
            from_min: 9 * 60,
            to_min: 10 * 60,
        }];
        assert_eq!(
            working_hours(
                &utc_calendar,
                &[],
                utc("2027-04-19T09:00:00Z"),
                utc("2027-04-19T10:00:00Z")
            ),
            Decimal::ONE
        );
    }
}
