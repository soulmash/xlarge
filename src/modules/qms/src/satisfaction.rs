//! Customer satisfaction (spec 102, decisions 1 and 2).
//!
//! A survey is asked on a day, and its answers carry a score from 1 to 5.
//! The twelve-month trend is read from those answers, by the survey's month,
//! and never written down. A customer rates one report once, from the portal,
//! and only a report that is theirs.
//!
//! Whose report it is, is the vertical's that writes reports for customers to
//! say. This module asks the lookup `qms.owner_of_report` by name (spec 207
//! step 1.4's seam), which such a vertical answers when its build mounts it,
//! so it names no vertical's crate or lookup. A build that answers no such
//! lookup, as the community server does, has no report a customer could rate.

use chrono::Datelike;
use serde::{Deserialize, Serialize};
use surrealdb::types::SurrealValue;
use xlarge_platform::context::Ctx;
use xlarge_platform::db::Handle;
use xlarge_platform::error::{AppError, Result};
use xlarge_platform::ids;

#[derive(Debug, Clone, Serialize, Deserialize, SurrealValue)]
#[serde(rename_all = "camelCase")]
pub struct SurveyRow {
    pub id: String,
    pub title: String,
    /// `2026-09-15`. The trend reads the month of this day.
    pub asked_on: String,
    pub created_by: String,
    pub version: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, SurrealValue)]
#[serde(rename_all = "camelCase")]
pub struct AnswerRow {
    pub id: String,
    pub survey: String,
    pub score: i64,
    pub note: Option<String>,
    pub recorded_by: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Survey {
    #[serde(flatten)]
    pub row: SurveyRow,
    pub answers: Vec<AnswerRow>,
}

/// One month of the trend. `average` is absent when nobody answered.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Month {
    pub period: String,
    pub count: i64,
    pub average: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Trend {
    /// Oldest month first, twelve of them, ending with the workspace's month.
    pub months: Vec<Month>,
}

#[derive(Debug, Clone, Serialize, Deserialize, SurrealValue)]
#[serde(rename_all = "camelCase")]
pub struct Rating {
    pub id: String,
    pub report: String,
    pub customer: String,
    pub score: i64,
    pub note: Option<String>,
    pub rated_on: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NewSurvey {
    pub title: String,
    pub asked_on: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NewAnswer {
    pub id: String,
    /// A number box sends its digits as text (the same as `wire::whole`).
    #[serde(deserialize_with = "xlarge_platform::wire::whole")]
    pub score: i64,
    #[serde(default)]
    pub note: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NewRating {
    pub id: String,
    pub score: i64,
    #[serde(default)]
    pub note: Option<String>,
}

const FIELDS: &str = "record::id(id) AS id, title, asked_on, \
     created_by.email AS created_by, version";

const ANSWER_FIELDS: &str = "record::id(id) AS id, record::id(survey) AS survey, \
     score, note, recorded_by.email AS recorded_by";

const RATING_FIELDS: &str = "record::id(id) AS id, report, customer, score, note, rated_on";

fn text_of(text: &str, max: usize, code: &'static str, field: &'static str) -> Result<String> {
    let text = text.trim();
    if text.is_empty() || text.chars().count() > max {
        return Err(AppError::new(code).on_field(field));
    }
    Ok(text.to_string())
}

fn tidy(text: Option<String>) -> Option<String> {
    text.map(|text| text.trim().to_string())
        .filter(|text| !text.is_empty())
}

fn day(text: &str) -> Result<String> {
    chrono::NaiveDate::parse_from_str(text.trim(), "%Y-%m-%d")
        .map(|date| date.format("%Y-%m-%d").to_string())
        .map_err(|_| AppError::new("qms.bad_day").on_field("askedOn"))
}

fn score_of(score: i64) -> Result<i64> {
    if !(1..=5).contains(&score) {
        return Err(AppError::new("qms.bad_mark").on_field("score"));
    }
    Ok(score)
}

fn note_of(note: Option<String>) -> Result<Option<String>> {
    match tidy(note) {
        Some(note) if note.chars().count() > 2000 => {
            Err(AppError::new("qms.say_what").on_field("note"))
        }
        other => Ok(other),
    }
}

/// The twelve months ending with `today`, oldest first.
fn months_ending(today: chrono::NaiveDate) -> Vec<String> {
    let mut year = today.year();
    let mut month = today.month() as i32 - 11;
    while month <= 0 {
        month += 12;
        year -= 1;
    }
    let mut months = Vec::with_capacity(12);
    for _ in 0..12 {
        months.push(format!("{year:04}-{month:02}"));
        month += 1;
        if month == 13 {
            month = 1;
            year += 1;
        }
    }
    months
}

fn average(total: i64, count: i64) -> Option<String> {
    if count == 0 {
        return None;
    }
    let tenths = (total * 10 + count / 2) / count;
    Some(format!("{}.{}", tenths / 10, tenths.abs() % 10))
}

async fn row(handle: &Handle, id: &str) -> Result<SurveyRow> {
    let mut response = handle
        .conn()
        .query(format!(
            "SELECT {FIELDS} FROM type::record('satisfaction_survey', $id)"
        ))
        .bind(("id", id.trim().to_string()))
        .await
        .map_err(AppError::from)?;
    let found: Option<SurveyRow> = response.take(0).map_err(AppError::from)?;
    found.ok_or_else(|| AppError::not_found("qms.no_such_survey").on_field("id"))
}

async fn answers_of(handle: &Handle, survey: &str) -> Result<Vec<AnswerRow>> {
    let mut response = handle
        .conn()
        .query(format!(
            "SELECT {ANSWER_FIELDS} FROM satisfaction_answer \
             WHERE survey = type::record('satisfaction_survey', $survey) \
             ORDER BY id ASC"
        ))
        .bind(("survey", survey.to_string()))
        .await
        .map_err(AppError::from)?;
    response.take(0).map_err(AppError::from)
}

pub async fn list(handle: &Handle) -> Result<Vec<SurveyRow>> {
    let mut response = handle
        .conn()
        .query(format!(
            "SELECT {FIELDS} FROM satisfaction_survey ORDER BY asked_on DESC, id DESC"
        ))
        .await
        .map_err(AppError::from)?;
    response.take(0).map_err(AppError::from)
}

pub async fn get(ctx: &Ctx, id: &str) -> Result<Survey> {
    let row = row(ctx.handle(), id).await?;
    let answers = answers_of(ctx.handle(), &row.id).await?;
    Ok(Survey { row, answers })
}

pub async fn add(ctx: &Ctx, input: NewSurvey) -> Result<Survey> {
    let title = text_of(&input.title, 200, "qms.say_title", "title")?;
    let asked_on = day(&input.asked_on)?;
    let id = ids::new_id();
    ctx.handle()
        .guarded(
            "CREATE type::record('satisfaction_survey', $id) SET title = $title,
                 asked_on = $asked, created_by = type::record('app_user', $by)",
        )
        .bind("id", &id)
        .bind("title", &title)
        .bind("asked", &asked_on)
        .bind("by", ctx.actor())
        .run()
        .await?;
    get(ctx, &id).await
}

pub async fn answer(ctx: &Ctx, input: NewAnswer) -> Result<Survey> {
    let found = row(ctx.handle(), &input.id).await?;
    let score = score_of(input.score)?;
    let note = note_of(input.note)?;
    let id = ids::new_id();
    ctx.handle()
        .guarded(
            "CREATE type::record('satisfaction_answer', $id) SET
                 survey = type::record('satisfaction_survey', $survey),
                 score = $score, note = $note ?? NONE,
                 recorded_by = type::record('app_user', $by)",
        )
        .bind("id", &id)
        .bind("survey", &found.id)
        .bind("score", score)
        .bind("note", note)
        .bind("by", ctx.actor())
        .run()
        .await?;
    get(ctx, &found.id).await
}

async fn totals(handle: &Handle) -> Result<std::collections::BTreeMap<String, (i64, i64)>> {
    let mut response = handle
        .conn()
        .query("SELECT score, survey.asked_on AS asked_on FROM satisfaction_answer")
        .await
        .map_err(AppError::from)?;
    let rows: Vec<serde_json::Value> = response.take(0).map_err(AppError::from)?;
    let mut totals = std::collections::BTreeMap::new();
    for row in rows {
        let Some(period) = row
            .get("asked_on")
            .and_then(serde_json::Value::as_str)
            .filter(|day| day.len() >= 7)
            .map(|day| day[..7].to_string())
        else {
            continue;
        };
        let Some(score) = row.get("score").and_then(serde_json::Value::as_i64) else {
            continue;
        };
        let entry = totals.entry(period).or_insert((0, 0));
        entry.0 += score;
        entry.1 += 1;
    }
    Ok(totals)
}

fn trend_of(
    periods: Vec<String>,
    totals: &std::collections::BTreeMap<String, (i64, i64)>,
) -> Trend {
    Trend {
        months: periods
            .into_iter()
            .map(|period| {
                let (total, count) = totals.get(&period).copied().unwrap_or((0, 0));
                Month {
                    period,
                    count,
                    average: average(total, count),
                }
            })
            .collect(),
    }
}

/// Twelve months, oldest first. A month with no answer has no average.
/// Nothing here is stored.
pub async fn trend(ctx: &Ctx) -> Result<Trend> {
    let totals = totals(ctx.handle()).await?;
    Ok(trend_of(months_ending(ctx.today().date), &totals))
}

/// January to December of one year, read the same way and still not stored.
pub async fn of_year(handle: &Handle, year: i32) -> Result<Trend> {
    let totals = totals(handle).await?;
    let periods = (1..=12)
        .map(|month| format!("{year:04}-{month:02}"))
        .collect();
    Ok(trend_of(periods, &totals))
}

/// The lookup a vertical that writes reports for customers answers:
/// `{ id }` → the customer's partner id, or null.
pub const OWNER_OF_REPORT: &str = "qms.owner_of_report";

/// The customer a report is for, as the vertical answers it. None when the
/// build answers no such lookup or the report is nobody's.
async fn owner_of(ctx: &Ctx, report: &str) -> Result<Option<String>> {
    let owner: Option<Option<String>> = xlarge_platform::lookup::ask(
        ctx.handle(),
        OWNER_OF_REPORT,
        serde_json::json!({ "id": report }),
    )
    .await?;
    Ok(owner.flatten().filter(|id| !id.is_empty()))
}

/// The customer following their portal link rates one report, once.
/// A report that is not theirs is refused, and so is a second rating.
pub async fn rate(ctx: &Ctx, input: NewRating) -> Result<Rating> {
    let customer = ctx
        .principal()
        .portal
        .clone()
        .filter(|id| !id.is_empty())
        .ok_or_else(|| AppError::forbidden("qms.not_your_report").on_field("id"))?;
    let report = input.id.trim();
    if report.is_empty() {
        return Err(AppError::forbidden("qms.not_your_report").on_field("id"));
    }
    let owner = owner_of(ctx, report)
        .await?
        .filter(|id| id == &customer)
        .ok_or_else(|| AppError::forbidden("qms.not_your_report").on_field("id"))?;
    let score = score_of(input.score)?;
    let note = note_of(input.note)?;
    let rated_on = ctx.today().date.format("%Y-%m-%d").to_string();
    let id = ids::new_id();
    ctx.handle()
        .guarded(
            "CREATE type::record('portal_rating', $id) SET
                 report = $report, customer = $customer, score = $score,
                 note = $note ?? NONE, rated_on = $rated",
        )
        .bind("id", &id)
        .bind("report", report)
        .bind("customer", &owner)
        .bind("score", score)
        .bind("note", note)
        .bind("rated", &rated_on)
        .run()
        .await
        .map_err(|err| match err.params.get("index").map(String::as_str) {
            Some("portal_rating_once") => AppError::conflict("qms.already_rated").on_field("id"),
            _ => err,
        })?;
    let mut response = ctx
        .handle()
        .conn()
        .query(format!(
            "SELECT {RATING_FIELDS} FROM type::record('portal_rating', $id)"
        ))
        .bind(("id", id))
        .await
        .map_err(AppError::from)?;
    let found: Option<Rating> = response.take(0).map_err(AppError::from)?;
    found.ok_or_else(|| AppError::internal("qms.not_your_report"))
}
