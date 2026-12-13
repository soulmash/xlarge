//! Quality objectives (spec 102, decision 1).
//!
//! An objective is active when it is created, with a target and a measure.
//! A result is written for one period, once, and the objective's screen reads
//! those results by period. Nothing of that is stored as a score.

use serde::{Deserialize, Serialize};
use surrealdb::types::SurrealValue;
use xlarge_platform::context::Ctx;
use xlarge_platform::db::Handle;
use xlarge_platform::error::{AppError, Result};
use xlarge_platform::ids;

#[derive(Debug, Clone, Serialize, Deserialize, SurrealValue)]
#[serde(rename_all = "camelCase")]
pub struct ObjectiveRow {
    pub id: String,
    pub title: String,
    pub target: String,
    pub measure: String,
    /// Always `active`: that is how it is created.
    pub state: String,
    pub created_by: String,
    pub version: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, SurrealValue)]
#[serde(rename_all = "camelCase")]
pub struct ResultRow {
    pub id: String,
    pub objective: String,
    /// `2026-09`.
    pub period: String,
    pub value: String,
    pub note: Option<String>,
    pub recorded_by: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Objective {
    #[serde(flatten)]
    pub row: ObjectiveRow,
    /// Oldest period first.
    pub results: Vec<ResultRow>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NewObjective {
    pub title: String,
    pub target: String,
    pub measure: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NewResult {
    pub id: String,
    pub period: String,
    pub value: String,
    #[serde(default)]
    pub note: Option<String>,
}

const FIELDS: &str = "record::id(id) AS id, title, target, measure, state, \
     created_by.email AS created_by, version";

const RESULT_FIELDS: &str = "record::id(id) AS id, record::id(objective) AS objective, \
     period, value, note, recorded_by.email AS recorded_by";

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

fn period_of(text: &str) -> Result<String> {
    let text = text.trim();
    let mut parts = text.split('-');
    let year = parts.next().unwrap_or("");
    let month = parts.next().unwrap_or("");
    let month_ok = matches!(
        month,
        "01" | "02" | "03" | "04" | "05" | "06" | "07" | "08" | "09" | "10" | "11" | "12"
    );
    if parts.next().is_some()
        || year.len() != 4
        || !year.chars().all(|ch| ch.is_ascii_digit())
        || !month_ok
    {
        return Err(AppError::new("qms.bad_period").on_field("period"));
    }
    Ok(text.to_string())
}

async fn row(handle: &Handle, id: &str) -> Result<ObjectiveRow> {
    let mut response = handle
        .conn()
        .query(format!(
            "SELECT {FIELDS} FROM type::record('quality_objective', $id)"
        ))
        .bind(("id", id.trim().to_string()))
        .await
        .map_err(AppError::from)?;
    let found: Option<ObjectiveRow> = response.take(0).map_err(AppError::from)?;
    found.ok_or_else(|| AppError::not_found("qms.no_such_objective").on_field("id"))
}

async fn results_of(handle: &Handle, objective: &str) -> Result<Vec<ResultRow>> {
    let mut response = handle
        .conn()
        .query(format!(
            "SELECT {RESULT_FIELDS} FROM quality_objective_result \
             WHERE objective = type::record('quality_objective', $objective) \
             ORDER BY period ASC, id ASC"
        ))
        .bind(("objective", objective.to_string()))
        .await
        .map_err(AppError::from)?;
    response.take(0).map_err(AppError::from)
}

/// Every objective, newest first. Each is active from the day it was created.
pub async fn list(handle: &Handle) -> Result<Vec<ObjectiveRow>> {
    let mut response = handle
        .conn()
        .query(format!(
            "SELECT {FIELDS} FROM quality_objective ORDER BY id DESC"
        ))
        .await
        .map_err(AppError::from)?;
    response.take(0).map_err(AppError::from)
}

pub async fn get(ctx: &Ctx, id: &str) -> Result<Objective> {
    let row = row(ctx.handle(), id).await?;
    let results = results_of(ctx.handle(), &row.id).await?;
    Ok(Objective { row, results })
}

/// Created active, with the target and the measure the owner wrote.
pub async fn add(ctx: &Ctx, input: NewObjective) -> Result<Objective> {
    let title = text_of(&input.title, 200, "qms.say_title", "title")?;
    let target = text_of(&input.target, 200, "qms.say_target", "target")?;
    let measure = text_of(&input.measure, 200, "qms.say_measure", "measure")?;
    let id = ids::new_id();
    ctx.handle()
        .guarded(
            "CREATE type::record('quality_objective', $id) SET title = $title, target = $target,
                 measure = $measure, state = 'active',
                 created_by = type::record('app_user', $by)",
        )
        .bind("id", &id)
        .bind("title", &title)
        .bind("target", &target)
        .bind("measure", &measure)
        .bind("by", ctx.actor())
        .run()
        .await?;
    get(ctx, &id).await
}

/// One result for one period. A second for the same period is refused, and
/// the row is never edited.
pub async fn record(ctx: &Ctx, input: NewResult) -> Result<Objective> {
    let found = row(ctx.handle(), &input.id).await?;
    let period = period_of(&input.period)?;
    let value = text_of(&input.value, 200, "qms.say_value", "value")?;
    let note = match tidy(input.note) {
        Some(note) if note.chars().count() > 2000 => {
            return Err(AppError::new("qms.say_what").on_field("note"));
        }
        other => other,
    };
    let id = ids::new_id();
    ctx.handle()
        .guarded(
            "CREATE type::record('quality_objective_result', $id) SET
                 objective = type::record('quality_objective', $objective),
                 period = $period, value = $value, note = $note ?? NONE,
                 recorded_by = type::record('app_user', $by)",
        )
        .bind("id", &id)
        .bind("objective", &found.id)
        .bind("period", &period)
        .bind("value", &value)
        .bind("note", note)
        .bind("by", ctx.actor())
        .run()
        .await
        .map_err(|err| match err.params.get("index").map(String::as_str) {
            Some("quality_objective_result_period") => {
                AppError::conflict("qms.period_recorded").on_field("period")
            }
            _ => err,
        })?;
    get(ctx, &found.id).await
}
