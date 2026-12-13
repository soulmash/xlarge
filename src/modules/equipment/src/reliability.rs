//! What the work on an instrument cost and how reliable it has been (spec
//! 034), worked out when asked and never kept (ADR 0007).
//!
//! Cost: a request carries what its work cost, in the workspace's base
//! currency; an instrument's line counts its requests and totals their costs,
//! a request with no cost counted and adding nothing (invariant 756), and
//! again with every part below it in the tree.
//!
//! Reliability, over the last 30, 90 or 365 of the workspace's days: a
//! failure is an open stretch of a fault that stops the instrument, from when
//! it was reported to when it was resolved, or to now while it is open; one
//! begun before the window counts its part inside it, and two at once are one
//! stretch. MTTR is the down hours per failure, MTBF the up hours per failure,
//! availability the up share of the window. Hours to two places and the share
//! to two, rounded half away from nought (contract rules 13, 14).

use chrono::{DateTime, Utc};
use rust_decimal::{Decimal, RoundingStrategy};
use serde::Deserialize;
use std::collections::BTreeMap;
use surrealdb::types::SurrealValue;
use xlarge_platform::company::{self, READ_AND};
use xlarge_platform::db::Handle;
use xlarge_platform::error::{AppError, Result};
use xlarge_platform::registry::{ActionDef, ActionKind};

use crate::model::{ById, Costing, Line, Request, Window};

/// What a piece of work cost, said while it is in progress or once it is
/// done; the value it replaced goes to the chain with the action.
pub async fn set_cost(handle: &Handle, costing: Costing) -> Result<Request> {
    let held = crate::actions::request(handle, &costing.id).await?;
    company::write_company(handle, Some(&held.company))?;
    let cost = match costing.cost.flatten() {
        Some(n) if n < Decimal::ZERO => {
            return Err(AppError::new("equipment.cost_negative").on_field("cost"));
        }
        other => other.map(|n| n.to_string()),
    };
    let mut committed = handle
        .guarded(
            "UPDATE type::record('maintenance_request', $id) SET
                 cost = IF ($cost ?? NONE) = NONE THEN NONE ELSE type::decimal($cost) END,
                 version = version + 1
             WHERE version = $version
             RETURN VALUE record::id(id)",
        )
        .bind("id", &costing.id)
        .bind("version", costing.version)
        .bind("cost", cost)
        .run()
        .await?;
    let ids: Vec<String> = committed.answer()?;
    if ids.is_empty() {
        return Err(match crate::actions::request(handle, &costing.id).await {
            Ok(_) => AppError::new("equipment.stale")
                .with("id", &costing.id)
                .on_field("version"),
            Err(err) => err,
        });
    }
    crate::actions::request(handle, &costing.id).await
}

/// A stretch of time.
pub type Stretch = (DateTime<Utc>, DateTime<Utc>);

/// The stretches inside `[start, end)`, clipped to it, two that touch or
/// overlap made one, in order.
pub fn merged(
    mut stretches: Vec<Stretch>,
    start: DateTime<Utc>,
    end: DateTime<Utc>,
) -> Vec<Stretch> {
    stretches.retain(|(from, to)| from < &end && to > &start);
    let mut clipped: Vec<Stretch> = stretches
        .into_iter()
        .map(|(from, to)| (from.max(start), to.min(end)))
        .collect();
    clipped.sort();
    let mut out: Vec<Stretch> = Vec::new();
    for (from, to) in clipped {
        match out.last_mut() {
            Some(last) if from <= last.1 => last.1 = last.1.max(to),
            _ => out.push((from, to)),
        }
    }
    out
}

fn hours(seconds: i64) -> Decimal {
    Decimal::from(seconds) / Decimal::from(3600)
}

fn two_places(n: Decimal) -> Decimal {
    n.round_dp_with_strategy(2, RoundingStrategy::MidpointAwayFromZero)
}

/// The failures, MTTR, MTBF and availability of stretches of down time in a
/// window.
pub fn figures(
    down: &[Stretch],
    start: DateTime<Utc>,
    end: DateTime<Utc>,
) -> (i64, Decimal, Option<Decimal>, Option<Decimal>, Decimal) {
    let window = (end - start).num_seconds().max(0);
    let down_seconds: i64 = down
        .iter()
        .map(|(from, to)| (*to - *from).num_seconds())
        .sum();
    let failures = down.len() as i64;
    let up = hours(window - down_seconds);
    let (mttr, mtbf) = if failures == 0 {
        (None, None)
    } else {
        let n = Decimal::from(failures);
        (
            Some(two_places(hours(down_seconds) / n)),
            Some(two_places(up / n)),
        )
    };
    let availability = if window == 0 {
        Decimal::from(100)
    } else {
        two_places(
            Decimal::from(window - down_seconds) * Decimal::from(100) / Decimal::from(window),
        )
    };
    (
        failures,
        two_places(hours(down_seconds)),
        mttr,
        mtbf,
        availability,
    )
}

#[derive(Debug, Deserialize, SurrealValue)]
struct Instrument {
    id: String,
    code: String,
    name: String,
    parent: Option<String>,
}

#[derive(Debug, Deserialize, SurrealValue)]
struct Costed {
    equipment: String,
    cost: Option<Decimal>,
}

#[derive(Debug, Deserialize, SurrealValue)]
struct Stopped {
    equipment: String,
    created_at: DateTime<Utc>,
    resolved_at: Option<DateTime<Utc>>,
}

/// Every instrument's line, or one's: its cost over all time or between two
/// days the work was done, and its reliability over `[start, end)`.
pub async fn lines(
    handle: &Handle,
    start: DateTime<Utc>,
    end: DateTime<Utc>,
    from: Option<String>,
    to: Option<String>,
    only: Option<&str>,
) -> Result<Vec<Line>> {
    let (open, companies) = company::bound(handle);
    let mut response = handle
        .company_read()
        .conn()
        .query(format!(
            "SELECT record::id(id) AS id, code, name,
                    IF parent = NONE THEN NONE ELSE record::id(parent) END AS parent
             FROM equipment WHERE (archived = false OR record::id(id) = ($only ?? '')) {}
             ORDER BY code_key;
             SELECT record::id(equipment) AS equipment, cost FROM maintenance_request
             WHERE (($from ?? NONE) = NONE OR done_on >= $from)
               AND (($to ?? NONE) = NONE OR done_on <= $to) {};
             SELECT record::id(equipment) AS equipment, created_at, resolved_at
             FROM equipment_fault
             WHERE stops_use = true AND equipment != NONE
               AND created_at < <datetime> $end
               AND (resolved_at = NONE OR resolved_at > <datetime> $start) {};",
            READ_AND, READ_AND, READ_AND
        ))
        .bind(("only", only.map(str::to_string)))
        .bind(("from", from))
        .bind(("to", to))
        .bind(("start", start.to_rfc3339()))
        .bind(("end", end.to_rfc3339()))
        .bind(("xl_open", open))
        .bind(("xl_companies", companies))
        .await
        .map_err(AppError::from)?;
    let instruments: Vec<Instrument> = response.take(0).map_err(AppError::from)?;
    let costed: Vec<Costed> = response.take(1).map_err(AppError::from)?;
    let stopped: Vec<Stopped> = response.take(2).map_err(AppError::from)?;

    let mut own: BTreeMap<&str, (i64, Decimal)> = BTreeMap::new();
    for row in &costed {
        let entry = own.entry(row.equipment.as_str()).or_default();
        entry.0 += 1;
        entry.1 += row.cost.unwrap_or_default();
    }
    let mut children: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for i in &instruments {
        if let Some(parent) = i.parent.as_deref() {
            children.entry(parent).or_default().push(i.id.as_str());
        }
    }
    let mut stretches: BTreeMap<&str, Vec<Stretch>> = BTreeMap::new();
    for row in &stopped {
        stretches
            .entry(row.equipment.as_str())
            .or_default()
            .push((row.created_at, row.resolved_at.unwrap_or(end)));
    }

    let mut out = Vec::new();
    for i in instruments
        .iter()
        .filter(|i| only.is_none_or(|id| i.id == id))
    {
        let (requests, cost) = own.get(i.id.as_str()).copied().unwrap_or_default();
        // The tree below it, walked to the depth the schema allows.
        let (mut all_requests, mut all_cost) = (0, Decimal::ZERO);
        let mut to_walk = vec![(i.id.as_str(), 0)];
        while let Some((at, depth)) = to_walk.pop() {
            let (n, c) = own.get(at).copied().unwrap_or_default();
            all_requests += n;
            all_cost += c;
            if depth < 64 {
                for child in children.get(at).into_iter().flatten() {
                    to_walk.push((child, depth + 1));
                }
            }
        }
        let down = merged(
            stretches.get(i.id.as_str()).cloned().unwrap_or_default(),
            start,
            end,
        );
        let (failures, down_hours, mttr, mtbf, availability) = figures(&down, start, end);
        out.push(Line {
            id: i.id.clone(),
            code: i.code.clone(),
            name: i.name.clone(),
            requests,
            cost,
            requests_with_parts: all_requests,
            cost_with_parts: all_cost,
            failures,
            down_hours,
            mttr_hours: mttr,
            mtbf_hours: mtbf,
            availability,
        });
    }
    Ok(out)
}

/// The window's first instant: the start of the workspace's day that many
/// days back, today counted. 90 unless said; only 30, 90 or 365.
fn window(ctx: &xlarge_platform::context::Ctx, days: Option<&str>) -> Result<DateTime<Utc>> {
    let days: i64 = match days.map(str::trim).filter(|d| !d.is_empty()) {
        None => 90,
        Some(d) => match d.parse() {
            Ok(n @ (30 | 90 | 365)) => n,
            _ => {
                return Err(AppError::new("equipment.unknown_window")
                    .with("days", d)
                    .on_field("days"));
            }
        },
    };
    let today = ctx.today();
    let first = xlarge_platform::clock::LocalDay {
        date: today.date - chrono::Days::new((days - 1) as u64),
        timezone: today.timezone.clone(),
    };
    Ok(first.starts_at())
}

fn day_or_none(text: Option<String>, field: &'static str) -> Result<Option<String>> {
    match xlarge_platform::wire::tidy(text) {
        None => Ok(None),
        Some(d) => chrono::NaiveDate::parse_from_str(&d, "%Y-%m-%d")
            .map(|day| Some(day.format("%Y-%m-%d").to_string()))
            .map_err(|_| AppError::new("equipment.not_a_day").on_field(field)),
    }
}

fn answer<T: serde::Serialize>(value: T) -> Result<serde_json::Value> {
    serde_json::to_value(value).map_err(|_| AppError::internal("action.bad_output"))
}

pub fn definitions() -> Vec<ActionDef> {
    vec![
        ActionDef {
            name: "equipment.set_cost",
            permission: "equipment.write",
            kind: ActionKind::Write,
            confirm: false,
            script_safe: false,
            summary: "Say what a piece of maintenance work cost, while it is in progress or once it is done",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let costing: Costing = xlarge_platform::wire::read(input)?;
                    ctx.remember(&crate::actions::request(ctx.handle(), &costing.id).await?);
                    answer(set_cost(ctx.handle(), costing).await?)
                })
            },
        },
        ActionDef {
            name: "equipment.reliability",
            permission: "equipment.read",
            kind: ActionKind::Read,
            confirm: false,
            script_safe: true,
            summary: "Every instrument's maintenance cost and its failures, MTTR, MTBF and availability over the last 30, 90 or 365 days",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let asked: Window = xlarge_platform::wire::read(input)?;
                    let start = window(&ctx, asked.days.as_deref())?;
                    let rows = lines(
                        ctx.handle(),
                        start,
                        ctx.now(),
                        day_or_none(asked.from, "from")?,
                        day_or_none(asked.to, "to")?,
                        None,
                    )
                    .await?;
                    answer(serde_json::json!({ "rows": rows }))
                })
            },
        },
        ActionDef {
            name: "equipment.reliability_of",
            permission: "equipment.read",
            kind: ActionKind::Read,
            confirm: false,
            script_safe: true,
            summary: "One instrument's maintenance cost and reliability over the last 90 days",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let of: ById = xlarge_platform::wire::read(input)?;
                    let start = window(&ctx, None)?;
                    let line = lines(ctx.handle(), start, ctx.now(), None, None, Some(&of.id))
                        .await?
                        .into_iter()
                        .next()
                        .ok_or_else(|| {
                            AppError::not_found("equipment.not_found").with("id", &of.id)
                        })?;
                    answer(line)
                })
            },
        },
    ]
}
