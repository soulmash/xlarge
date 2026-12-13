//! The risk register (spec 101, decision 3).
//!
//! The score is likelihood times impact, from 1 to 5 each, and it is read,
//! never stored. The band is the owner's two thresholds. A review day that
//! has arrived rings once; the next day set on it can ring once of its own.

use serde::{Deserialize, Serialize};
use surrealdb::types::SurrealValue;
use xlarge_platform::context::Ctx;
use xlarge_platform::db::Handle;
use xlarge_platform::error::{AppError, Result};
use xlarge_platform::ids;
use xlarge_platform::page::{Cursor, Listing, Page};

use crate::model::{At, Filter};

pub const KINDS: [&str; 2] = ["risk", "opportunity"];
pub const MEDIUM_FROM: i64 = 5;
pub const HIGH_FROM: i64 = 10;
const SETTING: &str = "the";
const CHANGED: &str = "{\"code\":\"qms.changed\",\"field\":\"version\"}";

const FIELDS: &str = "record::id(id) AS id, title, kind, likelihood, impact, treatment, \
     review_on, state, opened_by.email AS opened_by, <string> opened_at AS opened_at, \
     IF closed_at = NONE THEN NONE ELSE <string> closed_at END AS closed_at, version";

const REVIEW_FIELDS: &str = "record::id(id) AS id, record::id(risk) AS risk, note, \
     reviewed_on, next_on, reviewed_by.email AS reviewed_by";

#[derive(Debug, Clone, Serialize, Deserialize, SurrealValue)]
#[serde(rename_all = "camelCase")]
struct Stored {
    id: String,
    title: String,
    kind: String,
    likelihood: i64,
    impact: i64,
    treatment: Option<String>,
    review_on: String,
    state: String,
    opened_by: String,
    opened_at: String,
    closed_at: Option<String>,
    version: i64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RiskRow {
    pub id: String,
    pub title: String,
    pub kind: String,
    pub likelihood: i64,
    pub impact: i64,
    /// likelihood × impact. Read, never stored.
    pub score: i64,
    /// `low`, `medium` or `high`, from the owner's thresholds.
    pub band: String,
    pub treatment: Option<String>,
    pub review_on: String,
    pub state: String,
    pub opened_by: String,
    pub opened_at: String,
    pub closed_at: Option<String>,
    pub version: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, SurrealValue)]
#[serde(rename_all = "camelCase")]
pub struct RiskReviewRow {
    pub id: String,
    pub risk: String,
    pub note: String,
    pub reviewed_on: String,
    pub next_on: String,
    pub reviewed_by: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Risk {
    #[serde(flatten)]
    pub row: RiskRow,
    pub reviews: Vec<RiskReviewRow>,
    pub open: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, SurrealValue)]
#[serde(rename_all = "camelCase")]
struct BandRow {
    medium_from: i64,
    high_from: i64,
}

/// The two thresholds. Five and ten when the owner has not set them.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Bands {
    pub medium_from: i64,
    pub high_from: i64,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NewRisk {
    pub title: String,
    pub kind: String,
    /// A number box sends its digits as text (the same as `wire::whole`).
    #[serde(deserialize_with = "xlarge_platform::wire::whole")]
    pub likelihood: i64,
    #[serde(deserialize_with = "xlarge_platform::wire::whole")]
    pub impact: i64,
    pub review_on: String,
    #[serde(default)]
    pub treatment: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Rescore {
    pub id: String,
    pub version: i64,
    #[serde(deserialize_with = "xlarge_platform::wire::whole")]
    pub likelihood: i64,
    #[serde(deserialize_with = "xlarge_platform::wire::whole")]
    pub impact: i64,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NewRiskReview {
    pub id: String,
    pub version: i64,
    pub note: String,
    pub next_on: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NewBands {
    #[serde(deserialize_with = "xlarge_platform::wire::whole")]
    pub medium_from: i64,
    #[serde(deserialize_with = "xlarge_platform::wire::whole")]
    pub high_from: i64,
}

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

fn day(text: &str, field: &'static str) -> Result<String> {
    chrono::NaiveDate::parse_from_str(text.trim(), "%Y-%m-%d")
        .map(|date| date.format("%Y-%m-%d").to_string())
        .map_err(|_| AppError::new("qms.bad_day").on_field(field))
}

fn mark(value: i64, field: &'static str) -> Result<i64> {
    if !(1..=5).contains(&value) {
        return Err(AppError::new("qms.bad_score").on_field(field));
    }
    Ok(value)
}

fn stale(version: i64, read: i64) -> Result<()> {
    if version != read {
        return Err(AppError::conflict("qms.changed").on_field("version"));
    }
    Ok(())
}

fn score_of(likelihood: i64, impact: i64) -> i64 {
    likelihood * impact
}

fn band_of(score: i64, bands: &Bands) -> String {
    if score < bands.medium_from {
        "low"
    } else if score < bands.high_from {
        "medium"
    } else {
        "high"
    }
    .to_string()
}

fn present(stored: Stored, bands: &Bands, reviews: Vec<RiskReviewRow>) -> Risk {
    let score = score_of(stored.likelihood, stored.impact);
    let open = stored.state == "open";
    Risk {
        row: RiskRow {
            score,
            band: band_of(score, bands),
            id: stored.id,
            title: stored.title,
            kind: stored.kind,
            likelihood: stored.likelihood,
            impact: stored.impact,
            treatment: stored.treatment,
            review_on: stored.review_on,
            state: stored.state,
            opened_by: stored.opened_by,
            opened_at: stored.opened_at,
            closed_at: stored.closed_at,
            version: stored.version,
        },
        reviews,
        open,
    }
}

pub async fn bands(handle: &Handle) -> Result<Bands> {
    let mut response = handle
        .conn()
        .query("SELECT medium_from, high_from FROM type::record('qms_setting', $id)")
        .bind(("id", SETTING.to_string()))
        .await
        .map_err(AppError::from)?;
    let found: Option<BandRow> = response.take(0).map_err(AppError::from)?;
    Ok(match found {
        Some(row) => Bands {
            medium_from: row.medium_from,
            high_from: row.high_from,
        },
        None => Bands {
            medium_from: MEDIUM_FROM,
            high_from: HIGH_FROM,
        },
    })
}

pub async fn set_bands(ctx: &Ctx, input: NewBands) -> Result<Bands> {
    if !(1..=25).contains(&input.medium_from)
        || !(2..=25).contains(&input.high_from)
        || input.medium_from >= input.high_from
    {
        return Err(AppError::new("qms.bad_bands").on_field("mediumFrom"));
    }
    ctx.handle()
        .conn()
        .query(
            "UPSERT type::record('qms_setting', $id) SET \
             medium_from = $medium, high_from = $high",
        )
        .bind(("id", SETTING.to_string()))
        .bind(("medium", input.medium_from))
        .bind(("high", input.high_from))
        .await
        .and_then(|response| response.check())
        .map_err(AppError::from)?;
    bands(ctx.handle()).await
}

async fn stored(handle: &Handle, id: &str) -> Result<Stored> {
    let mut response = handle
        .conn()
        .query(format!("SELECT {FIELDS} FROM type::record('risk', $id)"))
        .bind(("id", id.trim().to_string()))
        .await
        .map_err(AppError::from)?;
    let found: Option<Stored> = response.take(0).map_err(AppError::from)?;
    found.ok_or_else(|| AppError::not_found("qms.no_such_risk").on_field("id"))
}

async fn reviews_of(handle: &Handle, risk: &str) -> Result<Vec<RiskReviewRow>> {
    let mut response = handle
        .conn()
        .query(format!(
            "SELECT {REVIEW_FIELDS} FROM risk_review \
             WHERE risk = type::record('risk', $risk) ORDER BY id ASC"
        ))
        .bind(("risk", risk.to_string()))
        .await
        .map_err(AppError::from)?;
    response.take(0).map_err(AppError::from)
}

pub async fn get(ctx: &Ctx, id: &str) -> Result<Risk> {
    let stored = stored(ctx.handle(), id).await?;
    let bands = bands(ctx.handle()).await?;
    let reviews = reviews_of(ctx.handle(), &stored.id).await?;
    Ok(present(stored, &bands, reviews))
}

async fn open_at(ctx: &Ctx, id: &str, version: i64) -> Result<Risk> {
    let found = get(ctx, id).await?;
    if !found.open {
        return Err(AppError::new("qms.risk_closed").on_field("state"));
    }
    stale(found.row.version, version)?;
    Ok(found)
}

pub async fn list(ctx: &Ctx, filter: Filter) -> Result<Listing<RiskRow>> {
    let page = Page {
        cursor: filter.cursor,
        limit: filter.limit.and_then(|limit| u32::try_from(limit).ok()),
        query: filter.query,
    };
    let mut conditions: Vec<&str> = Vec::new();
    match tidy(filter.state).as_deref() {
        None => conditions.push("state != 'closed'"),
        Some("all") => {}
        Some("open") => conditions.push("state = 'open'"),
        Some("closed") => conditions.push("state = 'closed'"),
        Some(_) => return Err(AppError::new("qms.no_such_state").on_field("state")),
    }
    let binds = page.query_binds();
    if page.searched().is_some() {
        conditions.push("fn::fold_key(title) CONTAINS fn::fold_key($query)");
    }
    let bands = bands(ctx.handle()).await?;
    let rows = xlarge_platform::page::read(
        ctx.handle(),
        xlarge_platform::page::Source {
            table: "risk",
            fields: FIELDS,
            order_by: "id",
            sort_key: xlarge_platform::page::SortKey::Id,
            newest_first: true,
            filter: &conditions,
        },
        &page,
        binds,
        |row: &Stored| Cursor::by_id(row.id.clone()),
    )
    .await?;
    Ok(Listing {
        rows: rows
            .rows
            .into_iter()
            .map(|row| present(row, &bands, Vec::new()).row)
            .collect(),
        next_cursor: rows.next_cursor,
    })
}

pub async fn add(ctx: &Ctx, input: NewRisk) -> Result<Risk> {
    let title = text_of(&input.title, 200, "qms.say_title", "title")?;
    let kind = input.kind.trim();
    if !KINDS.contains(&kind) {
        return Err(AppError::new("qms.no_such_risk_kind").on_field("kind"));
    }
    let likelihood = mark(input.likelihood, "likelihood")?;
    let impact = mark(input.impact, "impact")?;
    let review_on = day(&input.review_on, "reviewOn")?;
    let treatment = match tidy(input.treatment) {
        Some(treatment) if treatment.chars().count() > 2000 => {
            return Err(AppError::new("qms.say_what").on_field("treatment"));
        }
        other => other,
    };
    let id = ids::new_id();
    ctx.handle()
        .guarded(
            "CREATE type::record('risk', $id) SET title = $title, kind = $kind,
                 likelihood = $likelihood, impact = $impact, review_on = $review_on,
                 treatment = $treatment ?? NONE, opened_by = type::record('app_user', $by)",
        )
        .bind("id", &id)
        .bind("title", &title)
        .bind("kind", kind.to_string())
        .bind("likelihood", likelihood)
        .bind("impact", impact)
        .bind("review_on", &review_on)
        .bind("treatment", treatment)
        .bind("by", ctx.actor())
        .run()
        .await?;
    get(ctx, &id).await
}

pub async fn rescore(ctx: &Ctx, input: Rescore) -> Result<Risk> {
    let found = open_at(ctx, &input.id, input.version).await?;
    let likelihood = mark(input.likelihood, "likelihood")?;
    let impact = mark(input.impact, "impact")?;
    ctx.handle()
        .guarded(format!(
            "LET $changed = (UPDATE type::record('risk', $id) SET
                 likelihood = $likelihood, impact = $impact, version = version + 1
             WHERE version = $version AND state = 'open' RETURN VALUE id);
             IF array::len($changed) = 0 {{ THROW '{CHANGED}' }};"
        ))
        .bind("id", &found.row.id)
        .bind("likelihood", likelihood)
        .bind("impact", impact)
        .bind("version", input.version)
        .run()
        .await?;
    get(ctx, &found.row.id).await
}

pub async fn review(ctx: &Ctx, input: NewRiskReview) -> Result<Risk> {
    let found = open_at(ctx, &input.id, input.version).await?;
    let note = text_of(&input.note, 2000, "qms.say_what", "note")?;
    let next_on = day(&input.next_on, "nextOn")?;
    let id = ids::new_id();
    let reviewed_on = ctx.today().to_string();
    ctx.handle()
        .guarded(format!(
            "CREATE type::record('risk_review', $review) SET
                 risk = type::record('risk', $id), note = $note,
                 reviewed_on = $reviewed_on, next_on = $next_on,
                 reviewed_by = type::record('app_user', $by);
             LET $changed = (UPDATE type::record('risk', $id) SET review_on = $next_on,
                 version = version + 1
             WHERE version = $version AND state = 'open' RETURN VALUE id);
             IF array::len($changed) = 0 {{ THROW '{CHANGED}' }};"
        ))
        .bind("review", &id)
        .bind("id", &found.row.id)
        .bind("note", &note)
        .bind("reviewed_on", &reviewed_on)
        .bind("next_on", &next_on)
        .bind("by", ctx.actor())
        .bind("version", input.version)
        .run()
        .await?;
    get(ctx, &found.row.id).await
}

pub async fn close(ctx: &Ctx, at: At) -> Result<Risk> {
    let found = open_at(ctx, &at.id, at.version).await?;
    ctx.handle()
        .guarded(format!(
            "LET $changed = (UPDATE type::record('risk', $id) SET state = 'closed',
                 closed_at = time::now(), version = version + 1
             WHERE version = $version AND state = 'open' RETURN VALUE id);
             IF array::len($changed) = 0 {{ THROW '{CHANGED}' }};"
        ))
        .bind("id", &found.row.id)
        .bind("version", at.version)
        .run()
        .await?;
    get(ctx, &found.row.id).await
}
