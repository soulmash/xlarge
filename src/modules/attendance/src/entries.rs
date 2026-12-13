//! Work rows (spec 178, C43): a shift, approved leave and hours logged on a
//! project, as one row a day of a type and its hours. An overlap is marked.
//! Nothing here is pay, and payroll does not read these rows.

use std::str::FromStr;

use chrono::{NaiveDate, NaiveTime, Timelike};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use surrealdb::types::SurrealValue;
use xlarge_platform::context::Ctx;
use xlarge_platform::db::{Guarded, Handle};
use xlarge_platform::error::{AppError, Result};

use crate::model::Settings;

/// The days to rebuild or to read. There is no amount: this is not pay.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Span {
    pub person: String,
    pub from: String,
    pub to: String,
}

/// One row: the day, the type and the hours, and whether it overlaps another
/// row of that person on that day.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkRow {
    pub id: String,
    pub day: String,
    pub kind: String,
    pub hours: Decimal,
    pub starts: Option<String>,
    pub ends: Option<String>,
    pub source: String,
    pub overlap: bool,
}

/// The rows, and whether any of them overlaps.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkList {
    pub items: Vec<WorkRow>,
    pub overlap: bool,
}

#[derive(Debug, Deserialize, SurrealValue)]
struct KeptEntry {
    id: String,
    day: String,
    kind: String,
    hours: Decimal,
    starts: Option<String>,
    ends: Option<String>,
    source: String,
}

#[derive(Debug, Deserialize, SurrealValue)]
struct KeptShift {
    day: String,
    starts: String,
    ends: String,
}

#[derive(Debug, Deserialize, SurrealValue)]
struct KeptLeave {
    id: String,
    unit: String,
    from_day: String,
    to_day: String,
    half_first: bool,
    half_last: bool,
    from_time: Option<String>,
    to_time: Option<String>,
    hours: Option<Decimal>,
}

const ENTRY_FIELDS: &str = "record::id(id) AS id, day, kind, hours, starts, ends, source";

fn span_of(from: &str, to: &str) -> Result<(NaiveDate, NaiveDate, String, String)> {
    let from = crate::leave::a_day(from, "from")?;
    let to = crate::leave::a_day(to, "to")?;
    if to < from || (to - from).num_days() > 366 {
        return Err(AppError::new("attendance.bad_range").on_field("to"));
    }
    Ok((
        from,
        to,
        from.format("%Y-%m-%d").to_string(),
        to.format("%Y-%m-%d").to_string(),
    ))
}

/// A manager reads anybody. Anybody else reads only their own rows.
async fn named_person(ctx: &Ctx, named: &str) -> Result<String> {
    let person = crate::people::person(ctx.handle(), named).await?;
    if !crate::leave::is_admin(ctx) && person != ctx.actor() {
        return Err(AppError::forbidden("attendance.not_that_person").on_field("person"));
    }
    Ok(person)
}

fn clock_minutes(text: &str) -> Option<i64> {
    let time = NaiveTime::parse_from_str(text, "%H:%M").ok()?;
    Some(i64::from(time.hour()) * 60 + i64::from(time.minute()))
}

/// The hours a shift covers. Ending at or before it starts, it runs into the
/// next day, the same way the roster counts a night shift.
fn shift_hours(starts: &str, ends: &str) -> Option<Decimal> {
    let start = clock_minutes(starts)?;
    let end = clock_minutes(ends)?;
    let minutes = if end <= start {
        end + 24 * 60 - start
    } else {
        end - start
    };
    if minutes <= 0 {
        return None;
    }
    let hours = Decimal::from(minutes) / Decimal::from(60);
    (hours > Decimal::ZERO && hours <= Decimal::from(24)).then_some(hours)
}

fn clock_span(starts: &Option<String>, ends: &Option<String>) -> Option<(i64, i64)> {
    let (Some(starts), Some(ends)) = (starts, ends) else {
        return None;
    };
    let start = clock_minutes(starts)?;
    let end = clock_minutes(ends)?;
    if end <= start {
        Some((start, end + 24 * 60))
    } else {
        Some((start, end))
    }
}

fn clashes(left: &WorkRow, right: &WorkRow) -> bool {
    let left_all_day = left.kind == "leave" && left.starts.is_none();
    let right_all_day = right.kind == "leave" && right.starts.is_none();
    if left_all_day || right_all_day {
        return true;
    }
    match (
        clock_span(&left.starts, &left.ends),
        clock_span(&right.starts, &right.ends),
    ) {
        (Some((a0, a1)), Some((b0, b1))) => a0 < b1 && b0 < a1,
        _ => false,
    }
}

fn mark(rows: &mut [WorkRow]) {
    let mut start = 0;
    while start < rows.len() {
        let mut end = start + 1;
        while end < rows.len() && rows[end].day == rows[start].day {
            end += 1;
        }
        let hours: Decimal = rows[start..end].iter().map(|row| row.hours).sum();
        let over = hours > Decimal::from(24);
        let mut flags = vec![over; end - start];
        if !over {
            for left in 0..flags.len() {
                for right in 0..flags.len() {
                    if left != right && clashes(&rows[start + left], &rows[start + right]) {
                        flags[left] = true;
                        break;
                    }
                }
            }
        }
        for (offset, flag) in flags.into_iter().enumerate() {
            rows[start + offset].overlap = flag;
        }
        start = end;
    }
}

fn push_row(
    rows: &mut Vec<serde_json::Value>,
    day: &str,
    kind: &str,
    hours: Decimal,
    source: String,
    starts: Option<String>,
    ends: Option<String>,
) {
    if hours <= Decimal::ZERO || hours > Decimal::from(24) || source.len() > 120 {
        return;
    }
    rows.push(serde_json::json!({
        "day": day,
        "kind": kind,
        "hours": hours.normalize().to_string(),
        "source": source,
        "starts": starts,
        "ends": ends,
    }));
}

fn leave_rows(
    rows: &mut Vec<serde_json::Value>,
    leave: &KeptLeave,
    from: NaiveDate,
    to: NaiveDate,
    settings: &Settings,
    bound: Option<&crate::calendar::Bound>,
) {
    let Ok(first) = NaiveDate::parse_from_str(&leave.from_day, "%Y-%m-%d") else {
        return;
    };
    let Ok(last) = NaiveDate::parse_from_str(&leave.to_day, "%Y-%m-%d") else {
        return;
    };
    if leave.unit == "hour" {
        if first < from || first > to {
            return;
        }
        let Some(hours) = leave.hours else {
            return;
        };
        push_row(
            rows,
            &leave.from_day,
            "leave",
            hours,
            format!("leave:{}:{}", leave.id, leave.from_day),
            leave.from_time.clone(),
            leave.to_time.clone(),
        );
        return;
    }
    let mut day = first;
    while day <= last {
        let works =
            crate::calendar::counted_days(settings, bound, day, day, false, false) > Decimal::ZERO;
        if day >= from && day <= to && works {
            let half = (day == first && leave.half_first) || (day == last && leave.half_last);
            let hours = if half {
                Decimal::from(4)
            } else {
                Decimal::from(8)
            };
            let (starts, ends) = if day == first && leave.half_first {
                (Some("12:00".to_string()), Some("16:00".to_string()))
            } else if day == last && leave.half_last {
                (Some("08:00".to_string()), Some("12:00".to_string()))
            } else {
                (None, None)
            };
            let text = day.format("%Y-%m-%d").to_string();
            push_row(
                rows,
                &text,
                "leave",
                hours,
                format!("leave:{}:{text}", leave.id),
                starts,
                ends,
            );
        }
        day = match day.succ_opt() {
            Some(next) => next,
            None => break,
        };
    }
}

async fn listed(handle: &Handle, person: &str, from: &str, to: &str) -> Result<WorkList> {
    let mut found = handle
        .conn()
        .query(format!(
            "SELECT {ENTRY_FIELDS} FROM work_entry
                 WHERE person = type::record('app_user', $person)
                   AND day >= $from AND day <= $to
                 ORDER BY day, kind, source"
        ))
        .bind(("person", person.to_string()))
        .bind(("from", from.to_string()))
        .bind(("to", to.to_string()))
        .await
        .map_err(AppError::from)?;
    let kept: Vec<KeptEntry> = found.take(0).map_err(AppError::from)?;
    let mut items: Vec<WorkRow> = kept
        .into_iter()
        .map(|row| WorkRow {
            id: row.id,
            day: row.day,
            kind: row.kind,
            hours: row.hours,
            starts: row.starts,
            ends: row.ends,
            source: row.source,
            overlap: false,
        })
        .collect();
    mark(&mut items);
    let overlap = items.iter().any(|row| row.overlap);
    Ok(WorkList { items, overlap })
}

/// Replace this person's shift and leave rows across the span. Hours logged
/// on a project stay: those rows follow the line, not this rebuild.
pub async fn refresh(ctx: &Ctx, input: Span) -> Result<WorkList> {
    let person = named_person(ctx, &input.person).await?;
    let (from, to, from_text, to_text) = span_of(&input.from, &input.to)?;
    write_rows(ctx.handle(), &person, from, to, &from_text, &to_text).await?;
    listed(ctx.handle(), &person, &from_text, &to_text).await
}

/// Write the shift and leave rows of a span, without a caller's permission:
/// an approval has its own, and a leave's days belong on the timesheet the
/// moment it is approved (gap list C, task 56).
pub(crate) async fn sync_leave(
    handle: &Handle,
    person: &str,
    from_day: &str,
    to_day: &str,
) -> Result<()> {
    let from = crate::leave::a_day(from_day, "from")?;
    let to = crate::leave::a_day(to_day, "to")?;
    let from_text = from.format("%Y-%m-%d").to_string();
    let to_text = to.format("%Y-%m-%d").to_string();
    write_rows(handle, person, from, to, &from_text, &to_text).await
}

async fn write_rows(
    handle: &Handle,
    person: &str,
    from: NaiveDate,
    to: NaiveDate,
    from_text: &str,
    to_text: &str,
) -> Result<()> {
    let settings = crate::leave::settings(handle).await?;
    let bound = crate::calendar::for_person(handle, person).await?;
    let mut shifts = handle
        .conn()
        .query(
            "SELECT day, shift.starts AS starts, shift.ends AS ends FROM roster
                 WHERE person = type::record('app_user', $person)
                   AND day >= $from AND day <= $to",
        )
        .bind(("person", person.to_string()))
        .bind(("from", from_text.to_string()))
        .bind(("to", to_text.to_string()))
        .await
        .map_err(AppError::from)?;
    let shifts: Vec<KeptShift> = shifts.take(0).map_err(AppError::from)?;
    let mut leaves = handle
        .conn()
        .query(
            "SELECT record::id(id) AS id, unit, from_day, to_day, half_first, half_last,
                    from_time, to_time, hours FROM leave_request
                 WHERE person = type::record('app_user', $person) AND state = 'approved'
                   AND from_day <= $to AND to_day >= $from",
        )
        .bind(("person", person.to_string()))
        .bind(("from", from_text.to_string()))
        .bind(("to", to_text.to_string()))
        .await
        .map_err(AppError::from)?;
    let leaves: Vec<KeptLeave> = leaves.take(0).map_err(AppError::from)?;
    let mut rows = Vec::new();
    for shift in &shifts {
        let Some(hours) = shift_hours(&shift.starts, &shift.ends) else {
            continue;
        };
        push_row(
            &mut rows,
            &shift.day,
            "shift",
            hours,
            format!("roster:{person}:{}", shift.day),
            Some(shift.starts.clone()),
            Some(shift.ends.clone()),
        );
    }
    for leave in &leaves {
        leave_rows(&mut rows, leave, from, to, &settings, bound.as_ref());
    }
    handle
        .guarded(
            "DELETE work_entry WHERE person = type::record('app_user', $person)
                 AND day >= $from AND day <= $to AND kind IN ['shift', 'leave'];
             FOR $row IN $rows {
                 CREATE work_entry SET person = type::record('app_user', $person),
                     day = $row.day, kind = $row.kind, hours = <decimal>$row.hours,
                     source = $row.source,
                     starts = $row.starts ?? NONE,
                     ends = $row.ends ?? NONE;
             };",
        )
        .bind("person", person.to_string())
        .bind("from", from_text.to_string())
        .bind("to", to_text.to_string())
        .bind("rows", rows)
        .run()
        .await?;
    Ok(())
}

/// The rows already stored, with the overlap mark. This does not rebuild them.
pub async fn list(ctx: &Ctx, input: Span) -> Result<WorkList> {
    let person = named_person(ctx, &input.person).await?;
    let (_, _, from_text, to_text) = span_of(&input.from, &input.to)?;
    listed(ctx.handle(), &person, &from_text, &to_text).await
}

fn hours_text(value: &serde_json::Value) -> Option<String> {
    let text = match value {
        serde_json::Value::String(text) => text.clone(),
        serde_json::Value::Number(number) => number.to_string(),
        _ => return None,
    };
    let hours = Decimal::from_str(text.trim()).ok()?;
    if hours <= Decimal::ZERO || hours > Decimal::from(24) {
        return None;
    }
    Some(hours.normalize().to_string())
}

async fn write_timesheet(
    handle: &Handle,
    person: &str,
    day: &str,
    hours: &str,
    source: &str,
) -> Result<()> {
    handle
        .guarded(
            "DELETE work_entry WHERE source = $source;
             CREATE work_entry SET person = type::record('app_user', $person),
                 day = $day, kind = 'timesheet', hours = <decimal>$hours, source = $source,
                 starts = NONE, ends = NONE;",
        )
        .bind("person", person)
        .bind("day", day)
        .bind("hours", hours)
        .bind("source", source)
        .run()
        .await?;
    Ok(())
}

pub(crate) fn note_hours_in<'a>(
    transaction: Guarded<'a>,
    id: &str,
    person: &str,
    day: &str,
    hours: &str,
) -> Guarded<'a> {
    transaction
        .and(
            "DELETE work_entry WHERE source = $attendance_source;
             CREATE work_entry SET person = type::record('app_user', $attendance_person),
                 day = $attendance_day, kind = 'timesheet', hours = <decimal>$attendance_hours,
                 source = $attendance_source, starts = NONE, ends = NONE;",
        )
        .bind("attendance_person", person)
        .bind("attendance_day", day)
        .bind("attendance_hours", hours)
        .bind("attendance_source", format!("hours:{id}"))
}

pub(crate) fn forget_hours_in<'a>(transaction: Guarded<'a>, id: &str) -> Guarded<'a> {
    transaction
        .and("DELETE work_entry WHERE source = $attendance_source;")
        .bind("attendance_source", format!("hours:{id}"))
}

/// The hours a project line answered with, kept as a timesheet row. A line
/// the answer does not name is left alone: the line is already written.
pub async fn note_hours(handle: &Handle, answer: Option<&serde_json::Value>) -> Result<()> {
    let Some(answer) = answer else {
        return Ok(());
    };
    let id = answer
        .get("id")
        .and_then(|value| value.as_str())
        .unwrap_or("");
    let email = answer
        .get("person")
        .and_then(|value| value.as_str())
        .unwrap_or("");
    let day = answer
        .get("day")
        .and_then(|value| value.as_str())
        .unwrap_or("");
    if id.is_empty() || email.is_empty() || day.is_empty() {
        return Ok(());
    }
    let Ok(day) = NaiveDate::parse_from_str(day.trim(), "%Y-%m-%d") else {
        return Ok(());
    };
    let Some(hours) = answer.get("hours").and_then(hours_text) else {
        return Ok(());
    };
    let source = format!("hours:{id}");
    if source.len() > 120 {
        return Ok(());
    }
    let person = match crate::people::person(handle, email).await {
        Ok(person) => person,
        Err(err) if err.code == "attendance.no_such_person" => return Ok(()),
        Err(err) => return Err(err),
    };
    write_timesheet(
        handle,
        &person,
        &day.format("%Y-%m-%d").to_string(),
        &hours,
        &source,
    )
    .await
}

/// The work row of a project line that was removed. The line's id is the
/// action's input; the answer does not repeat it.
pub async fn forget_hours(handle: &Handle, input: &serde_json::Value) -> Result<()> {
    let id = input
        .get("id")
        .and_then(|value| value.as_str())
        .unwrap_or("");
    if id.is_empty() {
        return Ok(());
    }
    let source = format!("hours:{id}");
    handle
        .guarded("DELETE work_entry WHERE source = $source;")
        .bind("source", source)
        .run()
        .await?;
    Ok(())
}
