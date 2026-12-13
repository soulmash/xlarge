//! The workspace's own figures (spec 079): a KPI is a name, the unit it is
//! counted in and whether more or less is better; month by month, a target
//! and the value reached, entered by the owner or a manager and shown against
//! each other on the management overview. Not a formula over the books: the
//! money figures there are the ledger's own.

use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use surrealdb::types::SurrealValue;
use xlarge_platform::context::Ctx;
use xlarge_platform::db::Handle;
use xlarge_platform::error::{AppError, Result};
use xlarge_platform::ids;
use xlarge_platform::wire::tidy;

/// One figure and its month.
#[derive(Debug, Clone, Serialize, Deserialize, SurrealValue, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Kpi {
    pub id: String,
    pub name: String,
    pub unit: String,
    /// `up` when more is better, `down` when less is.
    pub direction: String,
    pub month: String,
    pub target: Option<Decimal>,
    pub value: Option<Decimal>,
    /// The value met its target; none until both are there.
    pub reached: Option<bool>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NewKpi {
    pub name: String,
    pub unit: String,
    pub direction: String,
}

/// A month's target or value for one figure; a box left empty clears it, one
/// not sent leaves it as it was.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct KpiMonth {
    /// The figure, by id.
    pub kpi: String,
    /// `2026-10`; this month when left out.
    #[serde(default)]
    pub month: Option<String>,
    #[serde(default, deserialize_with = "xlarge_platform::wire::mentioned_decimal")]
    pub target: Option<Option<Decimal>>,
    #[serde(default, deserialize_with = "xlarge_platform::wire::mentioned_decimal")]
    pub value: Option<Option<Decimal>>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OfMonth {
    #[serde(default)]
    pub month: Option<String>,
    /// Part of a name, however it is cased: a picker's search.
    #[serde(default)]
    pub query: Option<String>,
}

fn a_month(text: &str) -> Result<String> {
    let text = text.trim();
    chrono::NaiveDate::parse_from_str(&format!("{text}-01"), "%Y-%m-%d")
        .map(|_| text.to_string())
        .map_err(|_| AppError::new("accounting.bad_month").on_field("month"))
}

fn this_month(ctx: &Ctx) -> String {
    ctx.today().date.format("%Y-%m").to_string()
}

/// Every figure, with its target and value for a month.
pub async fn of_month(handle: &Handle, month: &str) -> Result<Vec<Kpi>> {
    named(handle, month, None).await
}

/// The figures whose name holds a piece of text, or all of them.
async fn named(handle: &Handle, month: &str, query: Option<&str>) -> Result<Vec<Kpi>> {
    let mut response = handle
        .conn()
        .query(
            "SELECT record::id(id) AS id, name, unit, direction, $month AS month,
                    { LET $kpi = $this.id;
                        (SELECT VALUE target FROM kpi_month
                         WHERE kpi = $kpi AND month = $month)[0] } AS target,
                    { LET $kpi = $this.id;
                        (SELECT VALUE value FROM kpi_month
                         WHERE kpi = $kpi AND month = $month)[0] } AS value,
                    NONE AS reached
             FROM kpi
             WHERE ($query ?? NONE) = NONE OR name_key CONTAINS fn::fold_key($query)
             ORDER BY name_key",
        )
        .bind(("month", month.to_string()))
        .bind(("query", query.map(str::to_string)))
        .await
        .map_err(AppError::from)?;
    let mut rows: Vec<Kpi> = response.take(0).map_err(AppError::from)?;
    for row in &mut rows {
        row.reached = match (row.target, row.value) {
            (Some(target), Some(value)) => Some(if row.direction == "down" {
                value <= target
            } else {
                value >= target
            }),
            _ => None,
        };
    }
    Ok(rows)
}

/// The figures for the month asked, this month by default.
pub async fn list(ctx: &Ctx, input: OfMonth) -> Result<serde_json::Value> {
    let month = match tidy(input.month) {
        Some(month) => a_month(&month)?,
        None => this_month(ctx),
    };
    let query = tidy(input.query);
    let rows = named(ctx.handle(), &month, query.as_deref()).await?;
    Ok(serde_json::json!({ "month": month, "rows": rows }))
}

/// A new figure.
pub async fn add(ctx: &Ctx, input: NewKpi) -> Result<Kpi> {
    let name =
        tidy(Some(input.name)).ok_or_else(|| AppError::new("field.required").on_field("name"))?;
    let unit =
        tidy(Some(input.unit)).ok_or_else(|| AppError::new("field.required").on_field("unit"))?;
    let direction = input.direction.trim().to_string();
    if direction != "up" && direction != "down" {
        return Err(AppError::new("accounting.bad_direction").on_field("direction"));
    }
    let id = ids::new_id();
    ctx.handle()
        .guarded(
            "CREATE type::record('kpi', $id) SET name = $name, unit = $unit,
                 direction = $direction;",
        )
        .bind("id", id.clone())
        .bind("name", name)
        .bind("unit", unit)
        .bind("direction", direction)
        .run()
        .await
        .map_err(|err| match err.params.get("index").map(String::as_str) {
            Some("kpi_name") => AppError::conflict("accounting.kpi_exists").on_field("name"),
            _ => err,
        })?;
    one(ctx, &id, &this_month(ctx)).await
}

async fn one(ctx: &Ctx, id: &str, month: &str) -> Result<Kpi> {
    of_month(ctx.handle(), month)
        .await?
        .into_iter()
        .find(|kpi| kpi.id == id)
        .ok_or_else(|| AppError::not_found("accounting.no_such_kpi").on_field("kpi"))
}

/// A month's target or value set, or cleared.
pub async fn set(ctx: &Ctx, input: KpiMonth) -> Result<Kpi> {
    let month = match tidy(input.month) {
        Some(month) => a_month(&month)?,
        None => this_month(ctx),
    };
    let kpi = one(ctx, input.kpi.trim(), &month).await?;
    ctx.handle()
        .guarded(
            "UPSERT type::record('kpi_month', $kpi + '_' + $month) SET
                 kpi = type::record('kpi', $kpi), month = $month,
                 target = IF $set_target THEN
                     (IF ($target ?? NONE) = NONE THEN NONE ELSE type::decimal($target) END)
                 ELSE target END,
                 value = IF $set_value THEN
                     (IF ($value ?? NONE) = NONE THEN NONE ELSE type::decimal($value) END)
                 ELSE value END,
                 by = type::record('app_user', $by);",
        )
        .bind("kpi", kpi.id.clone())
        .bind("month", month.clone())
        .bind("set_target", input.target.is_some())
        .bind(
            "target",
            input.target.flatten().map(|target| target.to_string()),
        )
        .bind("set_value", input.value.is_some())
        .bind(
            "value",
            input.value.flatten().map(|value| value.to_string()),
        )
        .bind("by", ctx.principal().user.clone())
        .run()
        .await?;
    one(ctx, &kpi.id, &month).await
}
