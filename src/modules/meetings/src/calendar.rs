//! A person's own calendar events (spec 178, B43): a start, an end, an
//! optional repeat, an invitation that is accepted or declined, and the
//! reminders that go before it (spec 178, task 1). The repeat is a small
//! RRULE, and the event is read and written as iCalendar. There is no outside
//! calendar.

use std::collections::BTreeMap;

use chrono::{DateTime, Datelike, Duration, Months, NaiveDate, NaiveDateTime, Utc};
use serde::{Deserialize, Serialize};
use surrealdb::types::SurrealValue;
use xlarge_platform::clock::{LocalDay, instant, stamp};
use xlarge_platform::context::Ctx;
use xlarge_platform::error::{AppError, Result};
use xlarge_platform::ids;
use xlarge_platform::notify::{self, Message, To};
use xlarge_platform::outgoing::{self, Outgoing};

const EVENT_FIELDS: &str = "record::id(id) AS id, title, starts_at, ends_at, day, rrule, version, \
     record::id(organiser) AS organiser";

/// The most reminders one event may carry.
pub const MOST_REMINDERS: usize = 5;
/// How far before an event a reminder may be: one week.
pub const MOST_REMINDER_MINUTES: i64 = 7 * 24 * 60;

/// A reminder before an event, and how it is delivered: by the bell, by mail,
/// or both. The same reminders go before every repeat.
#[derive(Debug, Clone, Deserialize, Serialize, PartialEq, Eq, SurrealValue)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Reminder {
    /// Minutes before it starts. `0` is when it starts.
    pub minutes: i64,
    /// Ring the person's bell.
    #[serde(default)]
    pub notification: bool,
    /// Mail the person.
    #[serde(default)]
    pub mail: bool,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NewEvent {
    pub title: String,
    pub starts_at: String,
    pub ends_at: String,
    #[serde(default)]
    pub rrule: Option<String>,
    #[serde(default)]
    pub people: Vec<String>,
    #[serde(default)]
    pub reminders: Vec<Reminder>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct EventChange {
    pub id: String,
    /// The version the caller read. A write at another version is stale.
    pub version: i64,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub starts_at: Option<String>,
    #[serde(default)]
    pub ends_at: Option<String>,
    /// An empty text takes the repeat away.
    #[serde(default)]
    pub rrule: Option<String>,
    #[serde(default)]
    pub reminders: Option<Vec<Reminder>>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Window {
    pub from: String,
    pub to: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct OfEvent {
    pub id: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Answering {
    pub event: String,
    pub answer: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct IcsFile {
    pub text: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Occurrence {
    pub id: String,
    pub title: String,
    pub day: String,
    pub starts_at: String,
    pub ends_at: String,
    pub rrule: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EventMade {
    pub id: String,
    pub title: String,
    pub rrule: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Invitation {
    pub id: String,
    pub event: String,
    pub answer: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct IcsText {
    pub text: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Imported {
    pub items: Vec<EventMade>,
}

#[derive(Debug, Deserialize, SurrealValue)]
struct KeptEvent {
    id: String,
    title: String,
    starts_at: DateTime<Utc>,
    ends_at: DateTime<Utc>,
    day: String,
    rrule: Option<String>,
    version: i64,
    organiser: String,
}

#[derive(Debug, Deserialize, SurrealValue)]
struct KeptInvite {
    id: String,
    email: String,
    answer: String,
}

#[derive(Clone, Copy)]
enum Freq {
    Daily,
    Weekly,
    Monthly,
}

struct Rule {
    freq: Freq,
    interval: i64,
    count: Option<i64>,
    until: Option<NaiveDate>,
}

fn title_of(text: &str) -> Result<String> {
    let title = text.trim();
    if title.is_empty() || title.chars().count() > 200 {
        return Err(AppError::new("meetings.bad_title").on_field("title"));
    }
    Ok(title.to_string())
}

fn moment(ctx: &Ctx, typed: &str, field: &str) -> Result<DateTime<Utc>> {
    instant(typed, ctx.timezone())
        .ok_or_else(|| AppError::new("meetings.bad_moment").on_field(field))
}

fn a_day(text: &str, field: &str) -> Result<NaiveDate> {
    NaiveDate::parse_from_str(text.trim(), "%Y-%m-%d")
        .map_err(|_| AppError::new("meetings.bad_day").on_field(field))
}

fn window_of(from: &str, to: &str) -> Result<(NaiveDate, NaiveDate)> {
    let from = a_day(from, "from")?;
    let to = a_day(to, "to")?;
    if to < from || (to - from).num_days() > 366 {
        return Err(AppError::new("meetings.bad_range").on_field("to"));
    }
    Ok((from, to))
}

fn parse_rule(text: &str) -> Result<Rule> {
    let mut freq = None;
    let mut interval = 1i64;
    let mut count = None;
    let mut until = None;
    let mut seen = BTreeMap::<String, ()>::new();
    for part in text.split(';') {
        let part = part.trim();
        if part.is_empty() {
            continue;
        }
        let Some((key, value)) = part.split_once('=') else {
            return Err(AppError::new("meetings.bad_rrule").on_field("rrule"));
        };
        let key = key.trim().to_ascii_uppercase();
        if seen.insert(key.clone(), ()).is_some() {
            return Err(AppError::new("meetings.bad_rrule").on_field("rrule"));
        }
        match key.as_str() {
            "FREQ" => {
                freq = Some(match value.trim().to_ascii_uppercase().as_str() {
                    "DAILY" => Freq::Daily,
                    "WEEKLY" => Freq::Weekly,
                    "MONTHLY" => Freq::Monthly,
                    _ => return Err(AppError::new("meetings.bad_rrule").on_field("rrule")),
                });
            }
            "INTERVAL" => {
                interval = value
                    .trim()
                    .parse()
                    .map_err(|_| AppError::new("meetings.bad_rrule").on_field("rrule"))?;
                if !(1..=366).contains(&interval) {
                    return Err(AppError::new("meetings.bad_rrule").on_field("rrule"));
                }
            }
            "COUNT" => {
                let parsed: i64 = value
                    .trim()
                    .parse()
                    .map_err(|_| AppError::new("meetings.bad_rrule").on_field("rrule"))?;
                if !(1..=366).contains(&parsed) {
                    return Err(AppError::new("meetings.bad_rrule").on_field("rrule"));
                }
                count = Some(parsed);
            }
            "UNTIL" => {
                let day = value.trim().trim_end_matches('Z');
                let day = day.split('T').next().unwrap_or(day);
                until = Some(
                    NaiveDate::parse_from_str(day, "%Y%m%d")
                        .or_else(|_| NaiveDate::parse_from_str(day, "%Y-%m-%d"))
                        .map_err(|_| AppError::new("meetings.bad_rrule").on_field("rrule"))?,
                );
            }
            _ => return Err(AppError::new("meetings.bad_rrule").on_field("rrule")),
        }
    }
    let Some(freq) = freq else {
        return Err(AppError::new("meetings.bad_rrule").on_field("rrule"));
    };
    if count.is_some() && until.is_some() {
        return Err(AppError::new("meetings.bad_rrule").on_field("rrule"));
    }
    Ok(Rule {
        freq,
        interval,
        count,
        until,
    })
}

fn rule_text(rule: &Rule) -> String {
    let freq = match rule.freq {
        Freq::Daily => "DAILY",
        Freq::Weekly => "WEEKLY",
        Freq::Monthly => "MONTHLY",
    };
    let mut text = format!("FREQ={freq};INTERVAL={}", rule.interval);
    if let Some(count) = rule.count {
        text.push_str(&format!(";COUNT={count}"));
    }
    if let Some(until) = rule.until {
        text.push_str(&format!(";UNTIL={}", until.format("%Y%m%d")));
    }
    text
}

fn stored_rule(text: Option<&str>) -> Result<Option<String>> {
    let Some(text) = text.map(str::trim).filter(|text| !text.is_empty()) else {
        return Ok(None);
    };
    if text.len() > 200 {
        return Err(AppError::new("meetings.bad_rrule").on_field("rrule"));
    }
    Ok(Some(rule_text(&parse_rule(text)?)))
}

fn occurrence_date(anchor: NaiveDate, rule: &Rule, index: i64) -> Option<NaiveDate> {
    let step = index * rule.interval;
    match rule.freq {
        Freq::Daily => anchor.checked_add_signed(Duration::days(step)),
        Freq::Weekly => anchor.checked_add_signed(Duration::days(step * 7)),
        Freq::Monthly => {
            let months = u32::try_from(step).ok()?;
            anchor.checked_add_months(Months::new(months))
        }
    }
}

/// Dates the rule produces inside the window. At most 366 steps are walked,
/// so a window far from the start can come back empty.
fn dates_in(anchor: NaiveDate, rule: &Rule, from: NaiveDate, to: NaiveDate) -> Vec<NaiveDate> {
    let gap = (from - anchor).num_days().max(0);
    let mut index = match rule.freq {
        Freq::Daily => gap / rule.interval,
        Freq::Weekly => gap / (7 * rule.interval),
        // A month is not four weeks: counting it as 28 days put the first
        // step a month too far once a year had gone by, and the event vanished
        // from its own month. Count calendar months from the anchor instead.
        Freq::Monthly => {
            let months = (i64::from(from.year()) - i64::from(anchor.year())) * 12
                + i64::from(from.month())
                - i64::from(anchor.month());
            months.max(0) / rule.interval
        }
    };
    if let Some(count) = rule.count {
        index = index.min(count);
    }
    let mut dates = Vec::new();
    for _ in 0..366 {
        if rule.count.is_some_and(|count| index >= count) {
            break;
        }
        let Some(day) = occurrence_date(anchor, rule, index) else {
            break;
        };
        if rule.until.is_some_and(|until| day > until) {
            break;
        }
        if day > to {
            break;
        }
        if day >= from {
            dates.push(day);
        }
        index += 1;
    }
    dates
}

fn clock_of(at: DateTime<Utc>, timezone: &str) -> String {
    stamp(at, timezone)
        .split_whitespace()
        .nth(1)
        .unwrap_or("00:00")
        .to_string()
}

fn at_clock(day: NaiveDate, clock: &str, timezone: &str) -> Option<DateTime<Utc>> {
    instant(&format!("{day}T{clock}"), timezone)
}

async fn person(ctx: &Ctx, email: &str) -> Result<String> {
    let user = xlarge_platform::identity::get_user(ctx.handle(), email.trim())
        .await
        .map_err(|_| AppError::not_found("meetings.no_such_person").on_field("person"))?;
    if matches!(user.state.as_str(), "disabled" | "deleted") {
        return Err(AppError::new("meetings.no_such_person").on_field("person"));
    }
    Ok(user.id)
}

/// Reminders as they are kept: a week at most before, at most five, each one
/// delivered somewhere, and never two the same minute.
fn reminded(reminders: Vec<Reminder>) -> Result<Vec<Reminder>> {
    if reminders.len() > MOST_REMINDERS {
        return Err(AppError::new("meetings.bad_reminder")
            .on_field("reminders")
            .with("most", MOST_REMINDERS));
    }
    let mut kept = Vec::with_capacity(reminders.len());
    for reminder in reminders {
        if !(0..=MOST_REMINDER_MINUTES).contains(&reminder.minutes)
            || (!reminder.notification && !reminder.mail)
        {
            return Err(AppError::new("meetings.bad_reminder").on_field("reminders"));
        }
        if kept
            .iter()
            .any(|kept: &Reminder| kept.minutes == reminder.minutes)
        {
            return Err(AppError::new("meetings.bad_reminder").on_field("reminders"));
        }
        kept.push(Reminder {
            minutes: reminder.minutes,
            notification: reminder.notification,
            mail: reminder.mail,
        });
    }
    kept.sort_by_key(|reminder| reminder.minutes);
    Ok(kept)
}

async fn write_event(
    ctx: &Ctx,
    title: &str,
    start: DateTime<Utc>,
    end: DateTime<Utc>,
    rrule: Option<&str>,
    reminders: Vec<Reminder>,
    people: &[String],
) -> Result<EventMade> {
    if end < start {
        return Err(AppError::new("meetings.ends_before_it_starts").on_field("endsAt"));
    }
    let rrule = stored_rule(rrule)?;
    let reminders = reminded(reminders)?;
    let mut invited = Vec::new();
    for email in people {
        let email = email.trim();
        if email.is_empty() {
            continue;
        }
        let id = person(ctx, email).await?;
        if id != ctx.actor() && !invited.contains(&id) {
            invited.push(id);
        }
    }
    let id = ids::new_id();
    let day = LocalDay::of(start, ctx.timezone()).to_string();
    ctx.handle()
        .guarded(
            "CREATE type::record('calendar_event', $id) SET title = $title,
                 starts_at = <datetime> $start, ends_at = <datetime> $end, day = $day,
                 rrule = $rrule ?? NONE, reminders = $reminders,
                 organiser = type::record('app_user', $me);
             FOR $person IN $people {
                 CREATE calendar_invite SET event = type::record('calendar_event', $id),
                     person = type::record('app_user', $person), answer = 'asked';
             };",
        )
        .bind("id", &id)
        .bind("title", title)
        .bind("start", start)
        .bind("end", end)
        .bind("day", day)
        .bind("rrule", rrule.clone())
        .bind(
            "reminders",
            serde_json::to_value(&reminders)
                .map_err(|_| AppError::internal("meetings.bad_reminder"))?,
        )
        .bind("me", ctx.actor())
        .bind("people", invited)
        .run()
        .await?;
    Ok(EventMade {
        id,
        title: title.to_string(),
        rrule,
    })
}

pub async fn add(ctx: &Ctx, input: NewEvent) -> Result<EventMade> {
    let title = title_of(&input.title)?;
    let start = moment(ctx, &input.starts_at, "startsAt")?;
    let end = moment(ctx, &input.ends_at, "endsAt")?;
    write_event(
        ctx,
        &title,
        start,
        end,
        input.rrule.as_deref(),
        input.reminders,
        &input.people,
    )
    .await
}

/// Move or change one event. Its reminders follow it: a reminder is read from
/// the event's start each time the job runs, so a moved event is reminded at
/// its new time and its old one sends nothing.
pub async fn update(ctx: &Ctx, change: EventChange) -> Result<EventMade> {
    let id = change.id.trim().trim_start_matches("calendar_event:");
    let mut found = ctx
        .handle()
        .conn()
        .query(format!(
            "SELECT {EVENT_FIELDS} FROM type::record('calendar_event', $id)"
        ))
        .bind(("id", id.to_string()))
        .await
        .map_err(AppError::from)?;
    let event: Option<KeptEvent> = found.take(0).map_err(AppError::from)?;
    let Some(event) = event else {
        return Err(AppError::not_found("meetings.no_such_event").with("id", id));
    };
    if event.organiser != ctx.actor() {
        return Err(AppError::forbidden("meetings.not_yours"));
    }
    let title = match change.title {
        Some(title) => title_of(&title)?,
        None => event.title.clone(),
    };
    let start = match change.starts_at.as_deref() {
        Some(typed) => moment(ctx, typed, "startsAt")?,
        None => event.starts_at,
    };
    let end = match change.ends_at.as_deref() {
        Some(typed) => moment(ctx, typed, "endsAt")?,
        None => event.ends_at,
    };
    if end < start {
        return Err(AppError::new("meetings.ends_before_it_starts").on_field("endsAt"));
    }
    let rrule = match change.rrule.as_deref() {
        Some(text) if text.trim().is_empty() => None,
        Some(text) => stored_rule(Some(text))?,
        None => event.rrule,
    };
    let keep_reminders = change.reminders.is_none();
    let reminders = match change.reminders {
        Some(reminders) => reminded(reminders)?,
        None => Vec::new(),
    };
    let day = LocalDay::of(start, ctx.timezone()).to_string();
    ctx.handle()
        .guarded(
            "LET $moved = (UPDATE type::record('calendar_event', $id) SET title = $title,
                 starts_at = <datetime> $start, ends_at = <datetime> $end, day = $day,
                 rrule = $rrule ?? NONE, reminders = IF $keep THEN reminders ELSE $reminders END,
                 version = version + 1
                 WHERE version = $version RETURN VALUE id);
             IF array::len($moved) = 0 { THROW '{\"code\":\"meetings.stale\",\"field\":\"version\"}' };",
        )
        .bind("id", id.to_string())
        .bind("version", change.version)
        .bind("title", title.clone())
        .bind("start", start)
        .bind("end", end)
        .bind("day", day)
        .bind("rrule", rrule.clone())
        .bind(
            "reminders",
            serde_json::to_value(&reminders)
                .map_err(|_| AppError::internal("meetings.bad_reminder"))?,
        )
        .bind("keep", keep_reminders)
        .run()
        .await?;
    Ok(EventMade {
        id: id.to_string(),
        title,
        rrule,
    })
}

pub async fn events(ctx: &Ctx, window: Window) -> Result<Vec<Occurrence>> {
    let (from, to) = window_of(&window.from, &window.to)?;
    let mut found = ctx
        .handle()
        .conn()
        .query(format!(
            "SELECT {EVENT_FIELDS} FROM calendar_event
                 WHERE day <= $to AND (rrule != NONE OR day >= $from)
                 ORDER BY day, starts_at"
        ))
        .bind(("from", from.format("%Y-%m-%d").to_string()))
        .bind(("to", to.format("%Y-%m-%d").to_string()))
        .await
        .map_err(AppError::from)?;
    let kept: Vec<KeptEvent> = found.take(0).map_err(AppError::from)?;
    let mut rows = Vec::new();
    for event in kept {
        let anchor = LocalDay::of(event.starts_at, ctx.timezone()).date;
        let clock = clock_of(event.starts_at, ctx.timezone());
        let length = event.ends_at - event.starts_at;
        let days = match event.rrule.as_deref().map(parse_rule) {
            Some(Ok(rule)) => dates_in(anchor, &rule, from, to),
            Some(Err(_)) => Vec::new(),
            None if anchor >= from && anchor <= to => vec![anchor],
            None => Vec::new(),
        };
        for day in days {
            let Some(starts) = at_clock(day, &clock, ctx.timezone()) else {
                continue;
            };
            rows.push(Occurrence {
                id: event.id.clone(),
                title: event.title.clone(),
                day: day.format("%Y-%m-%d").to_string(),
                starts_at: starts.to_rfc3339(),
                ends_at: (starts + length).to_rfc3339(),
                rrule: event.rrule.clone(),
            });
        }
    }
    Ok(rows)
}

pub async fn answer(ctx: &Ctx, input: Answering) -> Result<Invitation> {
    let answer = match input.answer.trim().to_ascii_lowercase().as_str() {
        "accepted" => "accepted",
        "declined" => "declined",
        _ => return Err(AppError::new("meetings.bad_answer").on_field("answer")),
    };
    let event = input.event.trim().trim_start_matches("calendar_event:");
    let mut found = ctx
        .handle()
        .conn()
        .query(
            "SELECT record::id(id) AS id, person.email AS email, answer FROM calendar_invite
                 WHERE event = type::record('calendar_event', $event)
                   AND person = type::record('app_user', $me)",
        )
        .bind(("event", event.to_string()))
        .bind(("me", ctx.actor().to_string()))
        .await
        .map_err(AppError::from)?;
    let invite: Option<KeptInvite> = found.take(0).map_err(AppError::from)?;
    let Some(invite) = invite else {
        return Err(AppError::new("meetings.not_invited").on_field("event"));
    };
    ctx.handle()
        .guarded(
            "UPDATE type::record('calendar_invite', $id) SET answer = $answer, version = version + 1;",
        )
        .bind("id", &invite.id)
        .bind("answer", answer)
        .run()
        .await?;
    Ok(Invitation {
        id: invite.id,
        event: event.to_string(),
        answer: answer.to_string(),
    })
}

fn ics_time(at: DateTime<Utc>) -> String {
    at.format("%Y%m%dT%H%M%SZ").to_string()
}

fn ics_text(text: &str) -> String {
    text.replace('\\', "\\\\")
        .replace('\n', "\\n")
        .replace(',', "\\,")
        .replace(';', "\\;")
}

fn unescape(text: &str) -> String {
    let mut out = String::new();
    let mut chars = text.chars();
    while let Some(char) = chars.next() {
        if char == '\\' {
            match chars.next() {
                Some('n') => out.push('\n'),
                Some('N') => out.push('\n'),
                Some(other) => out.push(other),
                None => out.push('\\'),
            }
        } else {
            out.push(char);
        }
    }
    out
}

fn partstat(answer: &str) -> &'static str {
    match answer {
        "accepted" => "ACCEPTED",
        "declined" => "DECLINED",
        _ => "NEEDS-ACTION",
    }
}

pub async fn export_ics(ctx: &Ctx, id: &str) -> Result<IcsText> {
    let id = id.trim().trim_start_matches("calendar_event:");
    let mut found = ctx
        .handle()
        .conn()
        .query(format!(
            "SELECT {EVENT_FIELDS} FROM type::record('calendar_event', $id)"
        ))
        .bind(("id", id.to_string()))
        .await
        .map_err(AppError::from)?;
    let event: Option<KeptEvent> = found.take(0).map_err(AppError::from)?;
    let Some(event) = event else {
        return Err(AppError::not_found("meetings.no_such_event").with("id", id));
    };
    let mut invited = ctx
        .handle()
        .conn()
        .query(
            "SELECT record::id(id) AS id, person.email AS email, answer FROM calendar_invite
                 WHERE event = type::record('calendar_event', $id) ORDER BY email",
        )
        .bind(("id", event.id.clone()))
        .await
        .map_err(AppError::from)?;
    let invited: Vec<KeptInvite> = invited.take(0).map_err(AppError::from)?;
    let mut text = format!(
        "BEGIN:VCALENDAR\r\nVERSION:2.0\r\nPRODID:-//Yerly//Calendar//EN\r\nBEGIN:VEVENT\r\nUID:{}\r\nDTSTART:{}\r\nDTEND:{}\r\nSUMMARY:{}\r\n",
        event.id,
        ics_time(event.starts_at),
        ics_time(event.ends_at),
        ics_text(&event.title),
    );
    if let Some(rule) = event.rrule {
        text.push_str(&format!("RRULE:{rule}\r\n"));
    }
    for invite in invited {
        text.push_str(&format!(
            "ATTENDEE;PARTSTAT={}:mailto:{}\r\n",
            partstat(&invite.answer),
            invite.email
        ));
    }
    text.push_str("END:VEVENT\r\nEND:VCALENDAR\r\n");
    Ok(IcsText { text })
}

fn unfold(text: &str) -> String {
    let mut out = String::new();
    for line in text.split(['\n', '\r']).filter(|line| !line.is_empty()) {
        if line.starts_with(' ') || line.starts_with('\t') {
            out.push_str(line.trim_start());
        } else {
            if !out.is_empty() {
                out.push('\n');
            }
            out.push_str(line);
        }
    }
    out
}

struct ParsedEvent {
    summary: String,
    start: DateTime<Utc>,
    end: DateTime<Utc>,
    rrule: Option<String>,
    people: Vec<String>,
}

fn ics_instant(text: &str) -> Option<DateTime<Utc>> {
    let text = text.trim();
    if let Ok(at) = DateTime::parse_from_rfc3339(text) {
        return Some(at.with_timezone(&Utc));
    }
    let basic = text.strip_suffix('Z').unwrap_or(text);
    NaiveDateTime::parse_from_str(basic, "%Y%m%dT%H%M%S")
        .ok()
        .map(|at| at.and_utc())
}

fn mailto(line: &str) -> Option<String> {
    let lower = line.to_ascii_lowercase();
    let at = lower.find("mailto:")?;
    let email = line[at + "mailto:".len()..].trim();
    email.contains('@').then(|| email.to_string())
}

fn parse_ics(text: &str) -> Result<Vec<ParsedEvent>> {
    let unfolded = unfold(text);
    let mut events = Vec::new();
    let mut inside = false;
    let mut summary = None;
    let mut start = None;
    let mut end = None;
    let mut rrule = None;
    let mut people = Vec::new();
    for line in unfolded.lines() {
        let line = line.trim();
        if line.eq_ignore_ascii_case("BEGIN:VEVENT") {
            inside = true;
            summary = None;
            start = None;
            end = None;
            rrule = None;
            people.clear();
            continue;
        }
        if line.eq_ignore_ascii_case("END:VEVENT") {
            if !inside {
                return Err(AppError::new("meetings.bad_ics").on_field("text"));
            }
            let Some(summary) = summary.clone() else {
                return Err(AppError::new("meetings.bad_ics").on_field("text"));
            };
            let Some(start) = start else {
                return Err(AppError::new("meetings.bad_ics").on_field("text"));
            };
            let end = end.unwrap_or(start + Duration::hours(1));
            events.push(ParsedEvent {
                summary,
                start,
                end,
                rrule: rrule.clone(),
                people: people.clone(),
            });
            inside = false;
            if events.len() > 20 {
                return Err(AppError::new("meetings.bad_ics").on_field("text"));
            }
            continue;
        }
        if !inside {
            continue;
        }
        let Some((key, value)) = line.split_once(':') else {
            continue;
        };
        let name = key.split(';').next().unwrap_or(key).to_ascii_uppercase();
        match name.as_str() {
            "SUMMARY" => summary = Some(unescape(value)),
            "DTSTART" => {
                start = Some(
                    ics_instant(value)
                        .ok_or_else(|| AppError::new("meetings.bad_ics").on_field("text"))?,
                );
            }
            "DTEND" => {
                end = Some(
                    ics_instant(value)
                        .ok_or_else(|| AppError::new("meetings.bad_ics").on_field("text"))?,
                );
            }
            "RRULE" => rrule = Some(value.to_string()),
            "ATTENDEE" => {
                if let Some(email) = mailto(line) {
                    people.push(email);
                }
            }
            _ => {}
        }
    }
    if events.is_empty() {
        return Err(AppError::new("meetings.bad_ics").on_field("text"));
    }
    Ok(events)
}

pub async fn import_ics(ctx: &Ctx, file: IcsFile) -> Result<Imported> {
    let parsed = parse_ics(&file.text)?;
    let mut items = Vec::with_capacity(parsed.len());
    for event in parsed {
        items.push(
            write_event(
                ctx,
                &title_of(&event.summary)?,
                event.start,
                event.end,
                event.rrule.as_deref(),
                Vec::new(),
                &event.people,
            )
            .await?,
        );
    }
    Ok(Imported { items })
}

// ────────────────────────────── reminders ──────────────────────────────

#[derive(Debug, Deserialize, SurrealValue)]
struct ReminderEvent {
    reminders: Option<Vec<Reminder>>,
    organiser: String,
    organiser_email: Option<String>,
}

#[derive(Debug, Deserialize, SurrealValue)]
struct ReminderPerson {
    id: String,
    email: Option<String>,
    answer: String,
}

/// Whether an account may still be told: a closed one may not.
/// A deleted one is closed too, and an invite to an account the
/// workspace no longer has tells nobody.
async fn open_account(ctx: &Ctx, id: &str) -> Result<bool> {
    match xlarge_platform::identity::get_by_id(ctx.handle(), id).await {
        Ok(user) => Ok(!matches!(user.state.as_str(), "disabled" | "deleted")),
        Err(err) if err.code == "identity.user_not_found" => Ok(false),
        Err(err) => Err(err),
    }
}

/// Send what is due now: each reminder of each occurrence, to the organiser
/// and to everybody invited who has not declined. Once per person by the
/// bell's own unique rule and by the outbox's, and a moved event's reminders
/// follow its new start because they are read from it at every pass.
///
/// A job that was stopped across the start still sends. The reminder is due
/// from the start, not only while the event is still ahead, and the window
/// this pass reads (two days back) is how far that catch-up looks. The unique
/// rule sends it once.
pub async fn send_due(ctx: &Ctx) -> Result<usize> {
    let now = ctx.now();
    let today = ctx.today().date;
    let from = today
        .checked_sub_signed(Duration::days(2))
        .unwrap_or(today)
        .format("%Y-%m-%d")
        .to_string();
    let to = today
        .checked_add_signed(Duration::days(8))
        .unwrap_or(today)
        .format("%Y-%m-%d")
        .to_string();
    let occurrences = events(ctx, Window { from, to }).await?;
    let mut kept = BTreeMap::<String, ReminderEvent>::new();
    let mut sent = 0usize;
    for occurrence in occurrences {
        if !kept.contains_key(&occurrence.id) {
            let mut found = ctx
                .handle()
                .conn()
                .query(
                    "SELECT reminders, record::id(organiser) AS organiser,
                         organiser.email AS organiser_email
                     FROM type::record('calendar_event', $id)",
                )
                .bind(("id", occurrence.id.clone()))
                .await
                .map_err(AppError::from)?;
            let event: Option<ReminderEvent> = found.take(0).map_err(AppError::from)?;
            let Some(event) = event else {
                continue;
            };
            kept.insert(occurrence.id.clone(), event);
        }
        let event = &kept[&occurrence.id];
        let Some(reminders) = event.reminders.as_ref() else {
            continue;
        };
        let Ok(start) = DateTime::parse_from_rfc3339(&occurrence.starts_at) else {
            continue;
        };
        let start = start.with_timezone(&Utc);
        let key = format!("{}:{}", occurrence.id, occurrence.starts_at);
        for reminder in reminders {
            let at = start - Duration::minutes(reminder.minutes);
            if at > now {
                continue;
            }
            let mut people: Vec<ReminderPerson> = Vec::new();
            if let Some(email) = event.organiser_email.clone() {
                people.push(ReminderPerson {
                    id: event.organiser.clone(),
                    email: Some(email),
                    answer: "accepted".into(),
                });
            }
            let mut invites = ctx
                .handle()
                .conn()
                .query(
                    "SELECT record::id(person) AS id, person.email AS email, answer
                     FROM calendar_invite
                     WHERE event = type::record('calendar_event', $id)",
                )
                .bind(("id", occurrence.id.clone()))
                .await
                .map_err(AppError::from)?;
            let invited: Vec<ReminderPerson> = invites.take(0).map_err(AppError::from)?;
            for person in invited {
                if person.answer == "declined" || people.iter().any(|one| one.id == person.id) {
                    continue;
                }
                people.push(person);
            }
            let when = stamp(start, ctx.timezone());
            let minutes = reminder.minutes.to_string();
            let params = serde_json::json!({
                "title": occurrence.title,
                "when": when,
                "minutes": reminder.minutes,
            });
            let words = [
                ("title", occurrence.title.as_str()),
                ("when", when.as_str()),
                ("minutes", minutes.as_str()),
            ];
            let subject = xlarge_platform::i18n::in_every_language_from(
                crate::dictionary,
                "meetings.mail.reminder_subject",
                &words,
            )
            .replace("\n\n---\n\n", " / ");
            let body = xlarge_platform::i18n::in_every_language_from(
                crate::dictionary,
                "meetings.mail.reminder_body",
                &words,
            );
            for person in people {
                if !open_account(ctx, &person.id).await? {
                    continue;
                }
                let about = format!("{key}:{}:{}", person.id, reminder.minutes);
                if reminder.notification
                    && notify::raise(
                        ctx.handle(),
                        Message::to(To::Person(person.id.clone()), "meetings.alert.reminder")
                            .with(params.clone())
                            .pointing_at("screen:meetings.list")
                            .once_about(
                                "meetings.reminder",
                                format!("{key}:{}:{}", person.id, reminder.minutes),
                            ),
                    )
                    .await?
                    .is_some()
                {
                    sent += 1;
                }
                if reminder.mail
                    && let Some(email) = person.email.clone()
                    && outgoing::queue(
                        ctx,
                        Outgoing {
                            kind: "meetings.reminder".into(),
                            about: about.clone(),
                            address: email,
                            subject: subject.clone(),
                            body: body.clone(),
                            files: Vec::new(),
                            draft: false,
                            for_whom: Some(person.id.clone()),
                        },
                    )
                    .await?
                    .is_some()
                {
                    sent += 1;
                }
            }
        }
    }
    Ok(sent)
}
