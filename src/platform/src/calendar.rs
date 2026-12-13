//! One month of every dated thing a person may see (spec 111), read rather
//! than kept.
//!
//! A module declares in its manifest `[[calendar]]` entries: an action that
//! answers its dated items for a range of days, and the word for what they
//! are. `calendar.month` asks every entry of a module the workspace has, whose
//! action this person may call, all at once, and merges what comes back, so a
//! person is shown exactly what their permissions read, from every module the
//! workspace uses, on one month. A module that fails or does not answer in
//! time leaves a line saying so; the rest of the month is shown whole.
//!
//! An entry's action is given `{from, to}`, two days where the workspace is,
//! and answers a list (`rows`, or the list itself) of items: an id, a day or
//! a start and an end, a title, the screen it opens on and, where it has one,
//! a tone.

use std::sync::OnceLock;
use std::time::Duration;

use chrono::{DateTime, Datelike, NaiveDate, Utc};
use serde::{Deserialize, Serialize};

use crate::clock::LocalDay;
use crate::context::Ctx;
use crate::error::{AppError, Result};
use crate::registry::{ActionDef, ActionKind, Registry};

/// How long one module is waited for before its line says it did not answer.
pub const WAIT: Duration = Duration::from_secs(4);

/// The most items one module may put on one month: more is a list, not a
/// calendar, and its line says how many were left off.
pub const MOST_A_MODULE: usize = 500;

/// One entry of a module's manifest, as the build hands it.
#[derive(Debug, Clone)]
pub struct Entry {
    pub module: String,
    pub action: String,
    /// The word for what its items are, as a dictionary code.
    pub label: String,
}

/// What the build hands the calendar: the whole registry, and every entry of
/// every module in it.
#[derive(Clone, Copy)]
pub struct Build {
    pub registry: fn() -> Result<Registry>,
    pub entries: fn() -> Vec<Entry>,
}

static BUILD: OnceLock<Build> = OnceLock::new();
static REGISTRY: OnceLock<Registry> = OnceLock::new();

fn registry() -> Result<&'static Registry> {
    if let Some(built) = REGISTRY.get() {
        return Ok(built);
    }
    let build = BUILD
        .get()
        .copied()
        .ok_or_else(|| AppError::internal("calendar.not_built"))?;
    let built = (build.registry)()?;
    Ok(REGISTRY.get_or_init(|| built))
}

/// One dated item, as a module answers it.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Item {
    pub id: String,
    #[serde(default)]
    pub day: Option<String>,
    #[serde(default)]
    pub start: Option<DateTime<Utc>>,
    #[serde(default)]
    pub end: Option<DateTime<Utc>>,
    pub title: String,
    /// The screen it opens on, about its id: `screen:work_orders.order`.
    pub screen: String,
    #[serde(default)]
    pub tone: Option<String>,
}

/// One item on the month: its day where the workspace is, its module and
/// what it is.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Shown {
    pub id: String,
    pub day: String,
    pub start: Option<DateTime<Utc>>,
    pub end: Option<DateTime<Utc>>,
    /// The time it starts, where the workspace is, for the grid: `09:30`.
    pub time: Option<String>,
    pub title: String,
    pub screen: String,
    pub tone: Option<String>,
    pub module: String,
    pub label: String,
}

/// A module that could not be read for this month, and why.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Missing {
    pub module: String,
    pub label: String,
    pub code: String,
}

/// What a module put on the month, for the screen's filter.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Source {
    pub module: String,
    pub label: String,
    pub count: usize,
}

/// One month.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Month {
    /// `2026-10`.
    pub month: String,
    pub first: String,
    pub last: String,
    pub previous: String,
    pub next: String,
    pub items: Vec<Shown>,
    pub sources: Vec<Source>,
    pub missing: Vec<Missing>,
    /// Whether something could not be read, for the screen's line.
    pub incomplete: bool,
}

fn first_of(day: NaiveDate) -> NaiveDate {
    NaiveDate::from_ymd_opt(day.year(), day.month(), 1).expect("the first of a month exists")
}

fn last_of(first: NaiveDate) -> NaiveDate {
    let next = if first.month() == 12 {
        NaiveDate::from_ymd_opt(first.year() + 1, 1, 1)
    } else {
        NaiveDate::from_ymd_opt(first.year(), first.month() + 1, 1)
    };
    next.expect("a month follows")
        .pred_opt()
        .expect("a day before the first")
}

fn month_of(first: NaiveDate) -> String {
    first.format("%Y-%m").to_string()
}

/// The month a person asked for: `month = "2026-11"`, or the month the
/// screen's period starts in, or this month.
pub fn asked_month(input: &serde_json::Value, today: NaiveDate) -> Result<NaiveDate> {
    if let Some(month) = input.get("month").and_then(serde_json::Value::as_str) {
        return NaiveDate::parse_from_str(&format!("{}-01", month.trim()), "%Y-%m-%d")
            .map_err(|_| AppError::new("calendar.bad_month").on_field("month"));
    }
    let period = crate::clock::Period::handed(input, "this_month", today)?;
    Ok(first_of(period.from))
}

/// One month of what this person may see, from these entries.
pub async fn month(
    registry: &Registry,
    ctx: &Ctx,
    entries: &[Entry],
    first: NaiveDate,
) -> Result<Month> {
    let first = first_of(first);
    let last = last_of(first);
    let from = first.format("%Y-%m-%d").to_string();
    let to = last.format("%Y-%m-%d").to_string();
    // Only what this person may call, of the modules this workspace has: an
    // entry they may not read is not on their month at all, and is no line.
    let asked: Vec<&Entry> = entries
        .iter()
        .filter(|entry| registry.authorize(ctx, &entry.action).is_ok())
        .collect();
    let wait = registry.read_budget(WAIT);
    let calls = asked.iter().map(|entry| {
        let input = serde_json::json!({ "from": from, "to": to });
        async move {
            let answer = tokio::time::timeout(wait, registry.call(ctx, &entry.action, input)).await;
            (*entry, answer)
        }
    });
    let answers = futures::future::join_all(calls).await;
    let timezone = ctx.timezone().to_string();
    let mut items = Vec::new();
    let mut sources = Vec::new();
    let mut missing = Vec::new();
    for (entry, answer) in answers {
        let value = match answer {
            Ok(Ok(value)) => value,
            Ok(Err(err)) => {
                tracing::warn!(module = %entry.module, code = %err.code, "a calendar could not be read");
                missing.push(Missing {
                    module: entry.module.clone(),
                    label: entry.label.clone(),
                    code: err.code,
                });
                continue;
            }
            Err(_) => {
                tracing::warn!(module = %entry.module, "a calendar did not answer in time");
                missing.push(Missing {
                    module: entry.module.clone(),
                    label: entry.label.clone(),
                    code: "calendar.too_slow".into(),
                });
                continue;
            }
        };
        let rows = value.get("rows").cloned().unwrap_or(value);
        let found: Vec<Item> = match serde_json::from_value(rows) {
            Ok(found) => found,
            Err(err) => {
                tracing::warn!(module = %entry.module, error = %err, "a calendar answered something else");
                missing.push(Missing {
                    module: entry.module.clone(),
                    label: entry.label.clone(),
                    code: "calendar.unreadable".into(),
                });
                continue;
            }
        };
        let mut count = 0;
        for item in found.into_iter().take(MOST_A_MODULE) {
            let day = match (&item.day, item.start) {
                (Some(day), _) => day.clone(),
                (None, Some(start)) => LocalDay::of(start, &timezone).to_string(),
                (None, None) => continue,
            };
            if day < from || day > to {
                continue;
            }
            let time = item
                .start
                .map(|start| crate::clock::stamp(start, &timezone))
                .and_then(|stamp| stamp.split(' ').nth(1).map(str::to_string));
            count += 1;
            items.push(Shown {
                id: item.id,
                day,
                start: item.start,
                end: item.end,
                time,
                title: item.title,
                screen: item.screen,
                tone: item.tone,
                module: entry.module.clone(),
                label: entry.label.clone(),
            });
        }
        sources.push(Source {
            module: entry.module.clone(),
            label: entry.label.clone(),
            count,
        });
    }
    items.sort_by(|a, b| {
        (a.day.as_str(), a.start, a.title.as_str()).cmp(&(
            b.day.as_str(),
            b.start,
            b.title.as_str(),
        ))
    });
    let previous = first_of(first.pred_opt().expect("a day before the first"));
    let next = last.succ_opt().expect("a day after the last");
    Ok(Month {
        month: month_of(first),
        first: from,
        last: to,
        previous: month_of(previous),
        next: month_of(next),
        incomplete: !missing.is_empty(),
        items,
        sources,
        missing,
    })
}

/// The one action, with what the build hands it.
pub fn definitions(given: Build) -> Vec<ActionDef> {
    let _ = BUILD.set(given);
    vec![ActionDef {
        name: "calendar.month",
        permission: "calendar.own",
        kind: ActionKind::Read,
        confirm: false,
        script_safe: false,
        summary: "One month of every dated thing this person may see, from every module the workspace has",
        personal: &[],
        handler: |ctx, input| {
            Box::pin(async move {
                let first = asked_month(&input, ctx.today().date)?;
                let build = BUILD
                    .get()
                    .copied()
                    .ok_or_else(|| AppError::internal("calendar.not_built"))?;
                let shown = month(registry()?, &ctx, &(build.entries)(), first).await?;
                serde_json::to_value(shown).map_err(|_| AppError::internal("action.bad_output"))
            })
        },
    }]
}

/// The days an entry's action is asked for: `{from, to}`, both days, from
/// before to, a little over a month at most.
#[derive(Debug, Clone, Deserialize)]
pub struct Range {
    pub from: String,
    pub to: String,
}

/// The range an entry's action was given, checked.
pub fn range(input: serde_json::Value) -> Result<Range> {
    let asked: Range = crate::wire::read(input)?;
    let day = |text: &str, field: &str| {
        NaiveDate::parse_from_str(text.trim(), "%Y-%m-%d")
            .map_err(|_| AppError::new("calendar.bad_day").on_field(field))
    };
    let (from, to) = (day(&asked.from, "from")?, day(&asked.to, "to")?);
    if to < from || (to - from).num_days() > 62 {
        return Err(AppError::new("calendar.bad_range").on_field("to"));
    }
    Ok(Range {
        from: from.format("%Y-%m-%d").to_string(),
        to: to.format("%Y-%m-%d").to_string(),
    })
}
