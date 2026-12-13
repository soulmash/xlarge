//! The maintenance calendar (spec 178): preventive work on the days it is
//! due, for one month. Read from the requests themselves, never kept: a plan
//! that moved its next day moves it here too.
//!
//! The shape is the platform's month (`xlarge_platform::calendar::Month`), so
//! the client draws it with the same calendar it draws every other module on.

use chrono::{Datelike, NaiveDate};
use surrealdb::types::SurrealValue;
use xlarge_platform::calendar::{Month, Shown, Source};
use xlarge_platform::company::{self, READ_AND};
use xlarge_platform::context::Ctx;
use xlarge_platform::error::{AppError, Result};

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

fn month_of(day: NaiveDate) -> String {
    day.format("%Y-%m").to_string()
}

/// One month of preventive maintenance, on the days the work is due.
pub async fn month(ctx: &Ctx, input: serde_json::Value) -> Result<Month> {
    let first = xlarge_platform::calendar::asked_month(&input, ctx.today().date)?;
    let first = first_of(first);
    let last = last_of(first);
    let from = first.format("%Y-%m-%d").to_string();
    let to = last.format("%Y-%m-%d").to_string();
    let (open, companies) = company::bound(ctx.handle());
    let mut found = ctx
        .handle()
        .company_read()
        .conn()
        .query(format!(
            "SELECT record::id(id) AS id, due_on AS day, title, state FROM maintenance_request
             WHERE kind = 'preventive' AND due_on != NONE AND due_on >= $from AND due_on <= $to
                   AND state != 'cancelled' {}
             ORDER BY due_on, title",
            READ_AND
        ))
        .bind(("from", from.clone()))
        .bind(("to", to.clone()))
        .bind(("xl_open", open))
        .bind(("xl_companies", companies))
        .await
        .map_err(AppError::from)?;
    #[derive(serde::Deserialize, SurrealValue)]
    struct Row {
        id: String,
        day: String,
        title: String,
        state: String,
    }
    let rows: Vec<Row> = found.take(0).map_err(AppError::from)?;
    let today = ctx.today().date.format("%Y-%m-%d").to_string();
    let items: Vec<Shown> = rows
        .into_iter()
        .map(|row| {
            let tone = if row.state == "done" {
                "success"
            } else if row.day.as_str() < today.as_str() {
                "danger"
            } else {
                "info"
            };
            Shown {
                id: row.id,
                day: row.day,
                start: None,
                end: None,
                time: None,
                title: row.title,
                screen: "screen:equipment.requests".into(),
                tone: Some(tone.into()),
                module: "equipment".into(),
                label: "equipment.calendar.request".into(),
            }
        })
        .collect();
    let count = items.len();
    let previous = first_of(first.pred_opt().expect("a day before the first"));
    let next = last.succ_opt().expect("a day after the last");
    Ok(Month {
        month: month_of(first),
        first: from,
        last: to,
        previous: month_of(previous),
        next: month_of(next),
        items,
        sources: vec![Source {
            module: "equipment".into(),
            label: "equipment.calendar.request".into(),
            count,
        }],
        missing: Vec::new(),
        incomplete: false,
    })
}

/// The calendar's own screen action.
pub fn definitions() -> Vec<xlarge_platform::registry::ActionDef> {
    vec![xlarge_platform::registry::ActionDef {
        name: "equipment.calendar",
        permission: "equipment.read",
        kind: xlarge_platform::registry::ActionKind::Read,
        confirm: false,
        script_safe: true,
        summary: "One month of preventive maintenance work, on the days it is due",
        personal: &[],
        handler: |ctx, input| {
            Box::pin(async move {
                let shown = month(&ctx, input).await?;
                serde_json::to_value(shown).map_err(|_| AppError::internal("action.bad_output"))
            })
        },
    }]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_month_runs_from_its_first_day_to_its_last() {
        let first = first_of(NaiveDate::from_ymd_opt(2026, 11, 20).expect("a day"));
        assert_eq!(month_of(first), "2026-11");
        assert_eq!(last_of(first).to_string(), "2026-11-30");
        let month = first_of(NaiveDate::from_ymd_opt(2026, 2, 3).expect("a day"));
        assert_eq!(last_of(month).to_string(), "2026-02-28");
    }
}
