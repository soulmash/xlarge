//! Recruitment (spec 119): job openings numbered ILN-2026-0001; applicants
//! for them moved through the company's stages one at a time, rejected with
//! a reason or hired once into a staff card; and an applicant kept 30 days at
//! most once rejected or once their opening closed, then erased by the
//! nightly sweep, longer only by their own consent to the pool.

use surrealdb::types::SurrealValue;
use xlarge_platform::company::{self, READ_AND, READ_IN};
use xlarge_platform::context::Ctx;
use xlarge_platform::db::Handle;
use xlarge_platform::error::{AppError, Result};
use xlarge_platform::page::{Cursor, Listing, Page};
use xlarge_platform::series;
use xlarge_platform::wire::tidy;

use crate::model::{
    ApplicantRow, ApplicantShown, At, Move, NewApplicant, NewOpening, NewStage, Opening,
    OpeningFilter, OpeningShown, Pooling, Rejecting, Settings, SettingsChange, Stage, StageChange,
};

/// The series an opening is numbered from: ILN-2026-0001.
pub const SERIES: &str = "recruitment.opening";

/// How many applicants one opening screen shows. The platform page stops at
/// 200. This screen already shows 500, and a smaller page would hide people
/// it shows today. The next page is the same size, asked with the cursor.
const APPLICANT_PAGE: usize = 500;

const OPENING_FIELDS: &str = "record::id(id) AS id, \
     record::id(company ?? type::record('company', 'the')) AS company, code, title, department, position, \
     sought, hired, description, alias, state, closed_on, created_at, version";

const STAGE_FIELDS: &str = "record::id(id) AS id, record::id(company ?? type::record('company', 'the')) AS company, kind, name, '' AS label, position, archived, version";

pub(crate) const APPLICANT_FIELDS: &str = "record::id(id) AS id, \
     record::id(company ?? type::record('company', 'the')) AS company, record::id(opening) AS opening, \
     opening.code AS opening_code, opening.title AS opening_title, name, email, phone, notes, \
     cv, record::id(stage) AS stage, stage.kind AS stage_kind, stage.name AS stage_name, \
     '' AS stage_label, reason, card, erased, rejected_on, pool_consent_on, pool_consent_how, \
     pool_withdrawn_on, created_at, version, \
     IF source = NONE THEN NONE ELSE record::id(source) END AS source, \
     IF degree = NONE THEN NONE ELSE record::id(degree) END AS degree, \
     expected_kurus, offered_kurus, survey_score, survey_passed, survey_answered_at, \
     { LET $who = id; (SELECT VALUE IF stage = NONE THEN NONE ELSE record::id(stage) END FROM applicant_survey WHERE applicant = $who ORDER BY sent_at DESC LIMIT 1)[0] } AS survey_stage, \
     { LET $who = id; (SELECT VALUE IF stage = NONE THEN NONE ELSE stage.name END FROM applicant_survey WHERE applicant = $who ORDER BY sent_at DESC LIMIT 1)[0] } AS survey_stage_name, \
     '' AS survey_stage_label, \
     { LET $who = id; (SELECT VALUE record::id(tag) FROM applicant_tag_link WHERE applicant = $who) } AS tags";

/// A sown stage is named by the dictionary's word for its key until the owner
/// renames it; a stage of the owner's by the name it was given.
pub fn label(key: &str, name: Option<&str>) -> String {
    let key = key.rsplit(':').next().unwrap_or(key);
    name.map_or_else(|| format!("recruitment.stage.{key}"), str::to_string)
}

pub(crate) fn stage_id(company: &str, key: &str) -> String {
    if company == "the" {
        key.to_string()
    } else {
        format!("{company}:{key}")
    }
}

const STALE: &str = "{\"code\":\"recruitment.stale\",\"field\":\"version\"}";
const FILLED: &str = "{\"code\":\"recruitment.filled\",\"field\":\"sought\"}";

/// The stages a company is given: four open ones in their order, hired and
/// rejected; the owner renames, reorders and adds open ones.
const SOWN: [(&str, &str, i64); 6] = [
    ("applied", "open", 10),
    ("screening", "open", 20),
    ("interview", "open", 30),
    ("offer", "open", 40),
    ("hired", "hired", 900),
    ("rejected", "rejected", 990),
];

fn today(ctx: &Ctx) -> String {
    ctx.today().date.format("%Y-%m-%d").to_string()
}

fn stale(id: &str) -> AppError {
    AppError::new("recruitment.stale")
        .with("id", id)
        .on_field("version")
}

fn is_admin(ctx: &Ctx) -> bool {
    xlarge_platform::permission::allows_for(ctx.principal(), "recruitment.admin")
}

// ─────────────────────────────── stages ───────────────────────────────

/// The sown stages, each once: what the module's seed writes.
pub async fn sow(handle: &Handle) -> Result<usize> {
    let company = company::write_company(handle, None)?;
    let mut sown = 0;
    for (key, kind, position) in SOWN {
        let id = stage_id(&company, key);
        let made: Vec<String> = handle
            .company_read()
            .conn()
            .query(
                "IF !record::exists(type::record('recruitment_stage', $key)) {
                     CREATE type::record('recruitment_stage', $key)
                         SET company = type::record('company', $company),
                             kind = $kind, position = $position RETURN VALUE record::id(id);
                 };",
            )
            .bind(("key", id))
            .bind(("company", company.clone()))
            .bind(("kind", kind.to_string()))
            .bind(("position", position))
            .await
            .map_err(AppError::from)?
            .take(0)
            .unwrap_or_default();
        sown += made.len();
    }
    Ok(sown)
}

pub async fn stages(handle: &Handle) -> Result<Vec<Stage>> {
    let (open, companies) = company::bound(handle);
    let mut found = handle
        .company_read()
        .conn()
        .query(format!(
            "SELECT {STAGE_FIELDS} FROM recruitment_stage WHERE {READ_IN} ORDER BY position, id"
        ))
        .bind(("xl_open", open))
        .bind(("xl_companies", companies))
        .await
        .map_err(AppError::from)?;
    let mut rows: Vec<Stage> = found.take(0).map_err(AppError::from)?;
    for row in &mut rows {
        row.label = label(&row.id, row.name.as_deref());
    }
    Ok(rows)
}

/// The first open stage an applicant starts in.
pub(crate) async fn first_open_stage(handle: &Handle, company_id: &str) -> Result<String> {
    open_stages_in(handle, company_id)
        .await?
        .into_iter()
        .next()
        .map(|stage| stage.id)
        .ok_or_else(|| AppError::new("recruitment.no_open_stage"))
}

async fn open_stages(handle: &Handle) -> Result<Vec<Stage>> {
    Ok(stages(handle)
        .await?
        .into_iter()
        .filter(|stage| stage.kind == "open" && !stage.archived)
        .collect())
}

async fn open_stages_in(handle: &Handle, company_id: &str) -> Result<Vec<Stage>> {
    company::write_company(handle, Some(company_id))?;
    Ok(open_stages(handle)
        .await?
        .into_iter()
        .filter(|stage| stage.company == company_id)
        .collect())
}

/// An open stage of the owner's, after the last one.
pub async fn add_stage(ctx: &Ctx, input: NewStage) -> Result<Vec<Stage>> {
    if !is_admin(ctx) {
        return Err(AppError::forbidden("recruitment.admin_only"));
    }
    let name = input.name.trim();
    if name.is_empty() || name.chars().count() > 60 {
        return Err(AppError::new("recruitment.say_the_stage").on_field("name"));
    }
    let last = open_stages(ctx.handle())
        .await?
        .iter()
        .map(|stage| stage.position)
        .max()
        .unwrap_or(0);
    let company_id = company::write_company(ctx.handle(), None)?;
    ctx.handle()
        .guarded(
            "CREATE type::record('recruitment_stage', $key)
                 SET company = type::record('company', $company),
                     kind = 'open', name = $name, position = $position;",
        )
        .bind("company", company_id)
        .bind("key", xlarge_platform::ids::new_id().to_lowercase())
        .bind("name", name)
        .bind("position", (last + 10).min(899))
        .run()
        .await?;
    stages(ctx.handle()).await
}

/// A stage renamed or moved, at the version read; an open one stays among the
/// open ones.
pub async fn update_stage(ctx: &Ctx, change: StageChange) -> Result<Vec<Stage>> {
    if !is_admin(ctx) {
        return Err(AppError::forbidden("recruitment.admin_only"));
    }
    let name = tidy(change.name);
    if name
        .as_deref()
        .is_some_and(|name| name.chars().count() > 60)
    {
        return Err(AppError::new("recruitment.say_the_stage").on_field("name"));
    }
    if change
        .position
        .is_some_and(|position| !(1..=899).contains(&position))
    {
        return Err(AppError::new("recruitment.bad_position").on_field("position"));
    }
    let version = match change.version {
        Some(version) => version,
        None => stages(ctx.handle())
            .await?
            .into_iter()
            .find(|stage| stage.id == change.id.trim())
            .map(|stage| stage.version)
            .ok_or_else(|| AppError::not_found("recruitment.no_such_stage").on_field("id"))?,
    };
    let company_id = company::write_company(ctx.handle(), None)?;
    ctx.handle()
        .guarded(format!(
            "LET $done = (UPDATE type::record('recruitment_stage', $id)
                 SET name = $name ?? name,
                     position = IF kind = 'open' AND ($position ?? NONE) != NONE
                         THEN $position ELSE position END,
                     version = version + 1
                 WHERE version = $version AND company = type::record('company', $company)
                 RETURN VALUE id);
             IF array::len($done) = 0 {{ THROW '{STALE}' }};"
        ))
        .bind("company", company_id)
        .bind("id", change.id.trim())
        .bind("version", version)
        .bind("name", name)
        .bind("position", change.position)
        .run()
        .await?;
    stages(ctx.handle()).await
}

/// An open stage put away or brought back; hired and rejected stay.
pub async fn archive_stage(ctx: &Ctx, at: At, archived: bool) -> Result<Vec<Stage>> {
    if !is_admin(ctx) {
        return Err(AppError::forbidden("recruitment.admin_only"));
    }
    let company_id = company::write_company(ctx.handle(), None)?;
    ctx.handle()
        .guarded(format!(
            "LET $done = (UPDATE type::record('recruitment_stage', $id)
                 SET archived = $archived, version = version + 1
                 WHERE version = $version AND kind = 'open'
                   AND company = type::record('company', $company) RETURN VALUE id);
             IF array::len($done) = 0 {{ THROW '{STALE}' }};"
        ))
        .bind("company", company_id)
        .bind("id", at.id.trim())
        .bind("version", at.version)
        .bind("archived", archived)
        .run()
        .await?;
    stages(ctx.handle()).await
}

// ────────────────────────────── openings ──────────────────────────────

async fn the_series(handle: &Handle, company_id: &str) -> Result<()> {
    series::ensure(
        handle,
        series::NewSeries {
            key: company::series_key(SERIES, company_id),
            prefix: "ILN-".into(),
            padding: 4,
            reset: series::Reset::Yearly,
            show_period: true,
        },
    )
    .await
    .map(|_| ())
}

pub async fn opening_row(handle: &Handle, id: &str) -> Result<Opening> {
    let (open, companies) = company::bound(handle);
    let mut found = handle
        .company_read()
        .conn()
        .query(format!(
            "SELECT {OPENING_FIELDS} FROM type::record('job_opening', $id) WHERE {READ_IN}"
        ))
        .bind(("id", id.trim().to_string()))
        .bind(("xl_open", open))
        .bind(("xl_companies", companies))
        .await
        .map_err(AppError::from)?;
    let row: Option<Opening> = found.take(0).map_err(AppError::from)?;
    row.ok_or_else(|| AppError::not_found("recruitment.no_such_opening").with("id", id))
}

/// A new opening, open and numbered, for a department and a position of the
/// workspace's where they are named.
pub async fn create_opening(ctx: &Ctx, input: NewOpening) -> Result<OpeningShown> {
    let handle = ctx.handle();
    let title = input.title.trim();
    if title.is_empty() || title.chars().count() > 200 {
        return Err(AppError::new("recruitment.say_the_title").on_field("title"));
    }
    if !(1..=1000).contains(&input.sought) {
        return Err(AppError::new("recruitment.bad_sought").on_field("sought"));
    }
    let department = match tidy(input.department) {
        Some(code) => Some(
            xlarge_module_departments::published::by_code(handle, &code)
                .await?
                .ok_or_else(|| {
                    AppError::not_found("recruitment.no_such_department").on_field("department")
                })?
                .code,
        ),
        None => None,
    };
    let position = match tidy(input.position) {
        Some(code) => Some(
            xlarge_module_employees::published::position(handle, &code)
                .await?
                .ok_or_else(|| {
                    AppError::not_found("recruitment.no_such_position").on_field("position")
                })?
                .code,
        ),
        None => None,
    };
    let company_id = company::write_company(handle, None)?;
    let series_key = company::series_key(SERIES, &company_id);
    the_series(handle, &company_id).await?;
    let period = series::period_now(handle, &series_key, ctx.timezone()).await?;
    let take = series::taking(&series_key, &period, "code")?;
    let id = xlarge_platform::ids::new_id();
    let _one_at_a_time = series::hold(handle).await;
    handle
        .guarded(format!(
            "{take}
             CREATE type::record('job_opening', $id) SET
                 company = type::record('company', $company), code = $code, title = $title,
                 department = $department ?? NONE, position = $position ?? NONE,
                 sought = $sought, description = $description ?? NONE,
                 alias = string::lowercase(IF $company = 'the' THEN $code
                         ELSE $company + '-' + $code END),
                 created_by = type::record('app_user', $me);"
        ))
        .bind("id", &id)
        .bind("company", company_id)
        .bind("title", title)
        .bind("department", department)
        .bind("position", position)
        .bind("sought", input.sought)
        .bind("description", tidy(input.description))
        .bind("me", ctx.actor())
        .run()
        .await?;
    drop(_one_at_a_time);
    crate::mail::publish_alias(ctx, &id).await?;
    opening(ctx, &id, None).await
}

pub async fn opening(ctx: &Ctx, id: &str, cursor: Option<&str>) -> Result<OpeningShown> {
    let handle = ctx.handle();
    let row = opening_row(handle, id).await?;
    let department_name = match &row.department {
        Some(code) => xlarge_module_departments::published::by_code(handle, code)
            .await?
            .map(|department| department.name),
        None => None,
    };
    let alias_address = match row.alias.clone() {
        Some(local) if row.state == "open" => Some(crate::mail::address_for(handle, &local).await?),
        _ => None,
    };
    let (applicants, applicants_cursor) = if may_read_applicants(ctx) {
        page_applicants(handle, &row.id, cursor).await?
    } else {
        (Vec::new(), None)
    };
    Ok(OpeningShown {
        open: row.state == "open",
        closed: row.state == "closed",
        department_name,
        alias_address,
        applicants,
        applicants_cursor,
        row,
    })
}

/// One page of an opening's applicants, oldest first, 500 at a time.
///
/// The cursor is `created_at` and the id together. A send of many applicants
/// in one statement stamps the same `created_at` on each of them, so the id
/// is what makes the order total and lets the next page start after the last
/// one shown.
async fn page_applicants(
    handle: &Handle,
    opening: &str,
    cursor: Option<&str>,
) -> Result<(Vec<ApplicantRow>, Option<String>)> {
    let at = match cursor {
        Some(text) => Some(applicant_cursor(text)?),
        None => None,
    };
    let after = if at.is_some() {
        "AND (created_at > type::datetime($after) OR (created_at = type::datetime($after) AND id > type::record('applicant', $after_id)))"
    } else {
        ""
    };
    let timeout = xlarge_platform::db::read_timeout_clause();
    let _permit = handle.list_rows((APPLICANT_PAGE as u32) + 1).await?;
    let (open, companies) = company::bound(handle);
    let reading = handle.company_read();
    let mut query = reading.conn().query(format!(
        "SELECT {APPLICANT_FIELDS} FROM applicant
             WHERE opening = type::record('job_opening', $id) {READ_AND} {after}
             ORDER BY created_at, id LIMIT $limit {timeout}"
    ));
    query = query
        .bind(("id", opening.to_string()))
        .bind(("xl_open", open))
        .bind(("xl_companies", companies))
        .bind(("limit", (APPLICANT_PAGE as i64) + 1));
    if let Some(at) = at {
        query = query
            .bind(("after", at.sort.unwrap_or_default()))
            .bind(("after_id", at.id));
    }
    let mut found = query.await.map_err(AppError::from)?;
    let mut rows: Vec<ApplicantRow> = found.take(0).map_err(AppError::from)?;
    let next = if rows.len() > APPLICANT_PAGE {
        rows.truncate(APPLICANT_PAGE);
        rows.last()
            .map(|row| Cursor::at(row.created_at.to_rfc3339(), row.id.clone()).encode())
    } else {
        None
    };
    Ok((rows.into_iter().map(labelled).collect(), next))
}

fn applicant_cursor(text: &str) -> Result<Cursor> {
    let at = Cursor::decode(text)?;
    let sortable = at.sort.as_deref().is_some_and(|sort| {
        !sort.is_empty() && sort.parse::<chrono::DateTime<chrono::Utc>>().is_ok()
    });
    if at.id.is_empty() || !sortable {
        return Err(AppError::new("page.bad_cursor").on_field("cursor"));
    }
    Ok(at)
}

/// The openings, newest first: by state, searched by number and title.
pub async fn openings(ctx: &Ctx, filter: OpeningFilter) -> Result<Listing<Opening>> {
    let page = Page {
        cursor: filter.cursor.clone(),
        limit: filter.limit.and_then(|limit| u32::try_from(limit).ok()),
        query: filter.query.clone(),
    };
    let mut conditions: Vec<&'static str> = Vec::new();
    let mut binds = page.query_binds();
    company::extend_binds(ctx.handle(), &mut binds);
    if let Some(state) = tidy(filter.state).filter(|state| state != "all") {
        conditions.push("state = $state");
        binds.push(("state", serde_json::json!(state)));
    }
    if page.searched().is_some() {
        conditions.push(
            "(fn::fold_key(code) CONTAINS fn::fold_key($query) OR fn::fold_key(title) CONTAINS fn::fold_key($query))",
        );
    }
    conditions.push(READ_IN);
    xlarge_platform::page::read(
        ctx.handle(),
        xlarge_platform::page::Source {
            table: "job_opening",
            fields: OPENING_FIELDS,
            order_by: "id",
            sort_key: xlarge_platform::page::SortKey::Id,
            newest_first: true,
            filter: &conditions,
        },
        &page,
        binds,
        |row: &Opening| Cursor::by_id(row.id.clone()),
    )
    .await
}

/// An opening closed by hand, at the version read, with today's day.
pub async fn close_opening(ctx: &Ctx, at: At) -> Result<OpeningShown> {
    if !is_admin(ctx) {
        return Err(AppError::forbidden("recruitment.admin_only"));
    }
    let row = opening_row(ctx.handle(), &at.id).await?;
    company::write_company(ctx.handle(), Some(&row.company))?;
    if row.state != "open" {
        return Err(AppError::new("recruitment.closed_already").on_field("state"));
    }
    ctx.handle()
        .guarded(format!(
            "LET $done = (UPDATE type::record('job_opening', $id)
                 SET state = 'closed', closed_on = $today, version = version + 1
                 WHERE version = $version AND state = 'open' RETURN VALUE id);
             IF array::len($done) = 0 {{ THROW '{STALE}' }};"
        ))
        .bind("id", &row.id)
        .bind("version", at.version)
        .bind("today", today(ctx))
        .run()
        .await?;
    crate::mail::withdraw_alias(ctx.handle(), &row.id).await?;
    opening(ctx, &row.id, None).await
}

// ───────────────────────────── applicants ─────────────────────────────

/// Whom an applicant is shown to: those who recruit, not everybody who may
/// read the openings.
pub fn may_read_applicants(ctx: &Ctx) -> bool {
    xlarge_platform::permission::allows_for(ctx.principal(), "recruitment.write")
}

fn labelled(mut row: ApplicantRow) -> ApplicantRow {
    row.stage_label = label(&row.stage, row.stage_name.as_deref());
    row.survey_stage_label = row
        .survey_stage
        .as_deref()
        .map(|stage| label(stage, row.survey_stage_name.as_deref()))
        .unwrap_or_default();
    row
}

pub async fn applicant_row(handle: &Handle, id: &str) -> Result<ApplicantRow> {
    let (open, companies) = company::bound(handle);
    let mut found = handle
        .company_read()
        .conn()
        .query(format!(
            "SELECT {APPLICANT_FIELDS} FROM type::record('applicant', $id) WHERE {READ_IN}"
        ))
        .bind(("id", id.trim().to_string()))
        .bind(("xl_open", open))
        .bind(("xl_companies", companies))
        .await
        .map_err(AppError::from)?;
    let row: Option<ApplicantRow> = found.take(0).map_err(AppError::from)?;
    row.map(labelled)
        .ok_or_else(|| AppError::not_found("recruitment.no_such_applicant").with("id", id))
}

/// Where an applicant may go from the stage they are in: the next open stage,
/// or none when it is the last.
async fn next_open(
    handle: &Handle,
    company_id: &str,
    stage: &str,
) -> Result<(bool, Option<String>)> {
    let open = open_stages_in(handle, company_id).await?;
    let Some(at) = open.iter().position(|one| one.id == stage) else {
        return Ok((false, None));
    };
    Ok((true, open.get(at + 1).map(|next| next.id.clone())))
}

#[derive(Debug, Clone, serde::Deserialize, SurrealValue)]
struct MoveRead {
    from_key: Option<String>,
    from_name: Option<String>,
    to_key: String,
    to_name: Option<String>,
    by: String,
    at: chrono::DateTime<chrono::Utc>,
}

pub async fn applicant(ctx: &Ctx, id: &str) -> Result<ApplicantShown> {
    let handle = ctx.handle();
    let row = applicant_row(handle, id).await?;
    let (open, companies) = company::bound(handle);
    // A public application is written by the machine, which is not an
    // app_user row, so the email is absent and the id is what remains.
    let mut found = handle
        .company_read()
        .conn()
        .query(format!(
            "SELECT IF from_stage = NONE THEN NONE ELSE record::id(from_stage) END AS from_key,
                    from_stage.name AS from_name, record::id(to_stage) AS to_key,
                    to_stage.name AS to_name, by.email ?? record::id(by) AS by, at
                 FROM applicant_move WHERE applicant = type::record('applicant', $id)
                 {READ_AND} ORDER BY at"
        ))
        .bind(("id", row.id.clone()))
        .bind(("xl_open", open))
        .bind(("xl_companies", companies.clone()))
        .await
        .map_err(AppError::from)?;
    let read: Vec<MoveRead> = found.take(0).map_err(AppError::from)?;
    let moves = read
        .into_iter()
        .map(|one| Move {
            from_stage: one
                .from_key
                .as_deref()
                .map(|key| label(key, one.from_name.as_deref())),
            to_stage: label(&one.to_key, one.to_name.as_deref()),
            by: one.by,
            at: one.at,
        })
        .collect();
    let mut replies = handle
        .company_read()
        .conn()
        .query(format!(
            "SELECT record::id(id) AS id, body, by.email ?? record::id(by) AS by, at
                 FROM applicant_reply WHERE applicant = type::record('applicant', $id)
                 {READ_AND} ORDER BY at"
        ))
        .bind(("id", row.id.clone()))
        .bind(("xl_open", open))
        .bind(("xl_companies", companies))
        .await
        .map_err(AppError::from)?;
    let replies: Vec<crate::model::Reply> = replies.take(0).map_err(AppError::from)?;
    let (in_open, next) = if row.erased || row.stage_kind != "open" {
        (false, None)
    } else {
        next_open(handle, &row.company, &row.stage).await?
    };
    // A link that failed after the card was made leaves `hiring` set and the
    // card stored. That hire is not finished, so the next one may finish it.
    let hiring = still_hiring(handle, &row.id).await?;
    Ok(ApplicantShown {
        may_advance: in_open && next.is_some(),
        may_hire: in_open && next.is_none() && (row.card.is_none() || hiring),
        may_reject: row.stage_kind == "open" && !row.erased,
        pooled: row.pool_consent_on.is_some() && row.pool_withdrawn_on.is_none(),
        may_pool: !row.erased && row.pool_consent_on.is_none(),
        may_reply: !row.erased && row.email.is_some(),
        moves,
        replies,
        row,
    })
}

/// A new applicant for an open opening, in its first open stage, their CV an
/// attachment about them.
pub async fn add_applicant(ctx: &Ctx, input: NewApplicant) -> Result<ApplicantShown> {
    let handle = ctx.handle();
    let named = tidy(input.opening.clone())
        .or_else(|| tidy(input.id.clone()))
        .ok_or_else(|| AppError::new("recruitment.say_which_opening").on_field("opening"))?;
    let opening = opening_row(handle, &named).await?;
    company::write_company(handle, Some(&opening.company))?;
    if opening.state != "open" {
        return Err(AppError::new("recruitment.opening_closed").on_field("opening"));
    }
    let name = input.name.trim();
    if name.is_empty() || name.chars().count() > 200 {
        return Err(AppError::new("recruitment.say_the_name").on_field("name"));
    }
    let email = tidy(input.email);
    if email.as_deref().is_some_and(|email| !email.contains('@')) {
        return Err(AppError::new("recruitment.not_an_email").on_field("email"));
    }
    let first = open_stages_in(handle, &opening.company)
        .await?
        .into_iter()
        .next()
        .ok_or_else(|| AppError::new("recruitment.no_open_stage"))?;
    let id = xlarge_platform::ids::new_id();
    let cv = match tidy(input.cv) {
        Some(file) => {
            let file = xlarge_platform::files::get(handle, &file).await?;
            Some(file.id)
        }
        None => None,
    };
    handle
        .guarded(
            "CREATE type::record('applicant', $id) SET
                 company = type::record('company', $company),
                 opening = type::record('job_opening', $opening), name = $name,
                 email = $email ?? NONE, phone = $phone ?? NONE, notes = $notes ?? NONE,
                 cv = $cv ?? NONE, stage = type::record('recruitment_stage', $stage),
                 created_by = type::record('app_user', $me);
             CREATE applicant_move SET company = type::record('company', $company),
                 applicant = type::record('applicant', $id),
                 to_stage = type::record('recruitment_stage', $stage),
                 by = type::record('app_user', $me);",
        )
        .bind("company", &opening.company)
        .bind("id", &id)
        .bind("opening", &opening.id)
        .bind("name", name)
        .bind("email", email)
        .bind("phone", tidy(input.phone))
        .bind("notes", tidy(input.notes))
        .bind("cv", cv.clone())
        .bind("stage", &first.id)
        .bind("me", ctx.actor())
        .run()
        .await?;
    if let Some(file) = cv {
        xlarge_platform::files::set_about(handle, &file, Some(&format!("applicant:{id}"))).await?;
    }
    applicant(ctx, &id).await
}

/// One applicant moved from the stage read to another, at the version read,
/// the move kept.
async fn move_to(
    ctx: &Ctx,
    row: &ApplicantRow,
    version: i64,
    to: &str,
    reason: Option<String>,
) -> Result<()> {
    company::write_company(ctx.handle(), Some(&row.company))?;
    ctx.handle()
        .guarded(format!(
            "LET $done = (UPDATE type::record('applicant', $id)
                 SET stage = type::record('recruitment_stage', $to), reason = $reason ?? reason,
                     rejected_on = IF $to = 'rejected' THEN $today ELSE rejected_on END,
                     version = version + 1
                 WHERE version = $version AND hiring = false AND erased = false
                   AND company = type::record('company', $company)
                   AND stage = type::record('recruitment_stage', $from) RETURN VALUE id);
             IF array::len($done) = 0 {{ THROW '{STALE}' }};
             CREATE applicant_move SET company = type::record('company', $company),
                 applicant = type::record('applicant', $id),
                 from_stage = type::record('recruitment_stage', $from),
                 to_stage = type::record('recruitment_stage', $to),
                 by = type::record('app_user', $me);"
        ))
        .bind("company", &row.company)
        .bind("id", &row.id)
        .bind("version", version)
        .bind("from", &row.stage)
        .bind("to", to)
        .bind("reason", reason)
        .bind("today", today(ctx))
        .bind("me", ctx.actor())
        .run()
        .await
        .map(|_| ())
}

/// To the next open stage, one at a time; from the last, hiring is next.
pub async fn advance(ctx: &Ctx, at: At) -> Result<ApplicantShown> {
    let row = applicant_row(ctx.handle(), &at.id).await?;
    if row.version != at.version {
        return Err(stale(&row.id));
    }
    let shown = applicant(ctx, &row.id).await?;
    if !shown.may_advance {
        return Err(AppError::new("recruitment.cannot_advance").on_field("stage"));
    }
    let (_, next) = next_open(ctx.handle(), &row.company, &row.stage).await?;
    let next = next.ok_or_else(|| AppError::new("recruitment.cannot_advance").on_field("stage"))?;
    move_to(ctx, &row, at.version, &next, None).await?;
    // The survey tied to this stage goes to the applicant as they enter it;
    // a mail that could not be queued does not undo the move.
    let _ = crate::survey::entered(ctx, &row.opening, &next, &row.id).await;
    applicant(ctx, &row.id).await
}

/// Out of the pipeline, with the reason, from any open stage.
pub async fn reject(ctx: &Ctx, input: Rejecting) -> Result<ApplicantShown> {
    let row = applicant_row(ctx.handle(), &input.id).await?;
    if row.version != input.version {
        return Err(stale(&row.id));
    }
    if row.stage_kind != "open" || row.erased {
        return Err(AppError::new("recruitment.cannot_reject").on_field("stage"));
    }
    let reason = input.reason.trim();
    if reason.is_empty() || reason.chars().count() > 2000 {
        return Err(AppError::new("recruitment.say_why").on_field("reason"));
    }
    move_to(
        ctx,
        &row,
        input.version,
        &stage_id(&row.company, "rejected"),
        Some(reason.to_string()),
    )
    .await?;
    applicant(ctx, &row.id).await
}

/// Whether a hire has taken the seat and not yet linked the card.
async fn still_hiring(handle: &Handle, id: &str) -> Result<bool> {
    let (open, companies) = company::bound(handle);
    let mut found = handle
        .company_read()
        .conn()
        .query(format!(
            "SELECT VALUE hiring FROM type::record('applicant', $id) WHERE {READ_IN}"
        ))
        .bind(("id", id.to_string()))
        .bind(("xl_open", open))
        .bind(("xl_companies", companies))
        .await
        .map_err(AppError::from)?;
    let hiring: Option<bool> = found.take(0).map_err(AppError::from)?;
    Ok(hiring.unwrap_or(false))
}

/// Link the card, keep the move and close the opening once it is filled.
/// One hire finishes this. A second call finds `hiring` already false.
async fn link_hired(
    ctx: &Ctx,
    id: &str,
    card: &str,
    from: &str,
    opening: &str,
    company_id: &str,
) -> Result<()> {
    company::write_company(ctx.handle(), Some(company_id))?;
    ctx.handle()
        .guarded(format!(
            "LET $done = (UPDATE type::record('applicant', $id) SET card = $card,
                 stage = type::record('recruitment_stage', $hired), hiring = false,
                 version = version + 1
                 WHERE hiring = true AND (card = NONE OR card = $card)
                   AND company = type::record('company', $company) RETURN VALUE id);
             IF array::len($done) = 0 {{ THROW '{STALE}' }};
             CREATE applicant_move SET company = type::record('company', $company),
                 applicant = type::record('applicant', $id),
                 from_stage = type::record('recruitment_stage', $from),
                 to_stage = type::record('recruitment_stage', $hired),
                 by = type::record('app_user', $me);
             UPDATE type::record('job_opening', $opening)
                 SET state = 'closed', closed_on = $today, version = version + 1
                 WHERE state = 'open' AND hired >= sought
                   AND company = type::record('company', $company);"
        ))
        .bind("company", company_id)
        .bind("hired", stage_id(company_id, "hired"))
        .bind("id", id.to_string())
        .bind("card", card.to_string())
        .bind("from", from.to_string())
        .bind("opening", opening.to_string())
        .bind("today", today(ctx))
        .bind("me", ctx.actor())
        .run()
        .await?;
    Ok(())
}

async fn after_hire(ctx: &Ctx, opening: &str, id: &str) -> Result<ApplicantShown> {
    let closed = opening_row(ctx.handle(), opening).await?;
    if closed.state == "closed" {
        crate::mail::withdraw_alias(ctx.handle(), opening).await?;
    }
    applicant(ctx, id).await
}

/// Hired, from the last open stage, once: the applicant marked hiring and a
/// seat of the opening taken at the version read before anything else, so
/// two hires at once leave one card and an opening is never more than
/// filled; the staff card made through employees' door; then the card
/// linked, the move kept and the opening closed once it is filled. A card
/// refused puts back the mark and the seat. A link that fails after the
/// card exists keeps that card on the applicant and the seat taken, and the
/// next hire finishes without a second card.
pub async fn hire(ctx: &Ctx, at: At) -> Result<ApplicantShown> {
    if !is_admin(ctx) {
        return Err(AppError::forbidden("recruitment.admin_only"));
    }
    let handle = ctx.handle();
    let row = applicant_row(handle, &at.id).await?;
    if row.version != at.version {
        return Err(stale(&row.id));
    }
    let shown = applicant(ctx, &row.id).await?;
    if !shown.may_hire {
        return Err(AppError::new("recruitment.cannot_hire").on_field("stage"));
    }
    let opening = opening_row(handle, &row.opening).await?;
    company::write_company(handle, Some(&row.company))?;
    if opening.state != "open" {
        return Err(AppError::new("recruitment.opening_closed").on_field("opening"));
    }
    if still_hiring(handle, &row.id).await?
        && let Some(card) = row.card.clone()
    {
        link_hired(ctx, &row.id, &card, &row.stage, &opening.id, &row.company).await?;
        return after_hire(ctx, &opening.id, &row.id).await;
    }
    handle
        .guarded(format!(
            "LET $marked = (UPDATE type::record('applicant', $id)
                 SET hiring = true, version = version + 1
                 WHERE version = $version AND hiring = false AND card = NONE AND erased = false
                   AND company = type::record('company', $company)
                   AND stage = type::record('recruitment_stage', $from) RETURN VALUE id);
             IF array::len($marked) = 0 {{ THROW '{STALE}' }};
             LET $seat = (UPDATE type::record('job_opening', $opening)
                 SET hired = hired + 1, version = version + 1
                 WHERE state = 'open' AND hired < sought
                   AND company = type::record('company', $company) RETURN VALUE id);
             IF array::len($seat) = 0 {{ THROW '{FILLED}' }};"
        ))
        .bind("company", &row.company)
        .bind("id", &row.id)
        .bind("version", at.version)
        .bind("from", &row.stage)
        .bind("opening", &opening.id)
        .run()
        .await?;
    let made = xlarge_module_employees::published::create_card(
        handle,
        ctx.actor(),
        xlarge_module_employees::published::NewCard {
            name: row.name.clone(),
            department: opening.department.clone(),
            position: opening.position.clone(),
            hired_at: Some(today(ctx)),
        },
    )
    .await;
    let card = match made {
        Ok(card) => card,
        Err(err) => {
            handle
                .guarded(
                    "UPDATE type::record('applicant', $id) SET hiring = false, version = version + 1;
                     UPDATE type::record('job_opening', $opening)
                         SET hired = hired - 1, version = version + 1;",
                )
                .bind("id", &row.id)
                .bind("opening", &opening.id)
                .run()
                .await?;
            return Err(err);
        }
    };
    if let Err(err) = link_hired(
        ctx,
        &row.id,
        &card.id,
        &row.stage,
        &opening.id,
        &row.company,
    )
    .await
    {
        // The card is another module's row and already exists. Name it here
        // so the next hire finishes this one instead of making a second.
        handle
            .guarded(
                "UPDATE type::record('applicant', $id) SET card = $card, version = version + 1
                 WHERE hiring = true AND card = NONE;",
            )
            .bind("id", &row.id)
            .bind("card", &card.id)
            .run()
            .await?;
        return Err(err);
    }
    after_hire(ctx, &opening.id, &row.id).await
}

// ────────────────────────────── keeping ──────────────────────────────

/// The most days an applicant is kept once the process is over without
/// their consent (decided 2026-10-14: the Board's
/// decision 2021/670 ends the purpose with the rejection).
pub const KEEP_AT_MOST: i64 = 30;

fn settings_id(company_id: &str) -> &str {
    company_id
}

pub async fn settings(handle: &Handle) -> Result<Settings> {
    let company_id = company::write_company(handle, None)?;
    settings_in(handle, &company_id).await
}

async fn settings_in(handle: &Handle, company_id: &str) -> Result<Settings> {
    company::write_company(handle, Some(company_id))?;
    let mut found = handle
        .company_read()
        .conn()
        .query(
            "SELECT keep_days, version FROM type::record('recruitment_settings', $id)
             WHERE company = type::record('company', $company)",
        )
        .bind(("id", settings_id(company_id)))
        .bind(("company", company_id))
        .await
        .map_err(AppError::from)?;
    let row: Option<Settings> = found.take(0).map_err(AppError::from)?;
    Ok(row
        .map(|kept| Settings {
            keep_days: kept.keep_days.clamp(1, KEEP_AT_MOST),
            ..kept
        })
        .unwrap_or(Settings {
            keep_days: KEEP_AT_MOST,
            version: 0,
        }))
}

/// How long an applicant is kept once rejected or once their opening
/// closed: 30 days unless the owner says fewer, never more; longer only by
/// the applicant's own consent to the pool.
pub async fn set_settings(ctx: &Ctx, change: SettingsChange) -> Result<Settings> {
    if ctx.role() != xlarge_platform::identity::Role::Owner {
        return Err(AppError::forbidden("recruitment.owner_sets_this"));
    }
    if !(1..=KEEP_AT_MOST).contains(&change.keep_days) {
        return Err(AppError::new("recruitment.bad_keep_days").on_field("keepDays"));
    }
    let company_id = company::write_company(ctx.handle(), None)?;
    let id = settings_id(&company_id);
    let guarded = if change.version == 0 {
        ctx.handle().guarded(format!(
            "IF record::exists(type::record('recruitment_settings', $id)) {{ THROW '{STALE}' }};
             CREATE type::record('recruitment_settings', $id)
                 SET company = type::record('company', $company), keep_days = $days;"
        ))
    } else {
        ctx.handle().guarded(format!(
            "LET $done = (UPDATE type::record('recruitment_settings', $id)
                 SET keep_days = $days, version = version + 1
                 WHERE version = $version AND company = type::record('company', $company)
                 RETURN VALUE id);
             IF array::len($done) = 0 {{ THROW '{STALE}' }};"
        ))
    };
    guarded
        .bind("id", id)
        .bind("company", company_id)
        .bind("days", change.keep_days)
        .bind("version", change.version)
        .run()
        .await?;
    settings(ctx.handle()).await
}

/// The nightly sweep: every applicant rejected, or whose opening closed,
/// more than the keeping period ago, and not in the pool by their own
/// consent (or one who withdrew it that long ago, the process over), erased
/// inside its company. Contact details, notes, survey responses, reply bodies,
/// the address and words of their mails in the outbox, and attachments go;
/// the applicant, survey and reply rows stay for anonymous counts. Replacing
/// the survey link digest retires the old link. A takeout
/// restored from before puts the data back, and the next night erases it again.
/// Answers how many applicants it erased.
pub async fn sweep(ctx: &Ctx) -> Result<usize> {
    let handle = ctx.handle();
    let days = settings(handle).await?.keep_days;
    let cutoff = (ctx.today().date - chrono::Duration::days(days))
        .format("%Y-%m-%d")
        .to_string();
    let (open, companies) = company::bound(handle);
    let mut found = handle
        .company_read()
        .conn()
        .query(format!(
            "SELECT record::id(id) AS id,
                    record::id(company ?? type::record('company', 'the')) AS company, cv
                 FROM applicant
                 WHERE erased = false
                   AND (pool_consent_on = NONE
                        OR (pool_withdrawn_on != NONE AND pool_withdrawn_on < $cutoff))
                   AND ((rejected_on != NONE AND rejected_on < $cutoff)
                        OR (opening.state = 'closed' AND opening.closed_on != NONE
                            AND opening.closed_on < $cutoff))
                   {READ_AND}"
        ))
        .bind(("cutoff", cutoff))
        .bind(("xl_open", open))
        .bind(("xl_companies", companies))
        .await
        .map_err(AppError::from)?;
    let rows: Vec<serde_json::Value> = found.take(0).map_err(AppError::from)?;
    let mut erased = 0;
    for row in rows {
        let (Some(id), Some(company)) = (row["id"].as_str(), row["company"].as_str()) else {
            continue;
        };
        if let Some(cv) = row["cv"].as_str()
            && let Err(err) = xlarge_platform::files::remove(handle, ctx.files(), cv).await
            && err.status != 404
        {
            return Err(err);
        }
        let about = format!("applicant:{id}");
        for file in xlarge_platform::files::about(handle, &about).await? {
            if let Err(err) = xlarge_platform::files::remove(handle, ctx.files(), &file.id).await
                && err.status != 404
            {
                return Err(err);
            }
        }
        xlarge_platform::outgoing::forget_person(handle, &about).await?;
        handle
            .guarded(
                "UPDATE type::record('applicant', $id) SET name = 'Erased', email = NONE,
                     phone = NONE, notes = NONE, reason = NONE, cv = NONE,
                     pool_consent_how = NONE, source = NONE, degree = NONE,
                     expected_kurus = NONE, offered_kurus = NONE,
                     survey_score = NONE, survey_passed = NONE, survey_answered_at = NONE,
                     erased = true, version = version + 1
                     WHERE company = type::record('company', $company);
                 DELETE applicant_tag_link
                     WHERE applicant = type::record('applicant', $id)
                       AND company = type::record('company', $company);
                 UPDATE applicant_survey SET sent_to = NONE,
                     link_hash = 'erased:' + record::id(id), answered_at = NONE,
                     score = NONE, passed = NONE, version = version + 1
                     WHERE applicant = type::record('applicant', $id)
                       AND company = type::record('company', $company);
                 UPDATE applicant_reply SET body = NONE
                     WHERE applicant = type::record('applicant', $id)
                       AND company = type::record('company', $company);
                 UPDATE applicant_skill SET note = NONE, version = version + 1
                     WHERE applicant = type::record('applicant', $id)
                       AND company = type::record('company', $company) AND note != NONE;
                 UPDATE interview SET note = NONE, version = version + 1
                     WHERE applicant = type::record('applicant', $id)
                       AND company = type::record('company', $company) AND note != NONE;
                 LET $talks = SELECT VALUE id FROM interview
                     WHERE applicant = type::record('applicant', $id)
                       AND company = type::record('company', $company);
                 UPDATE interview_rating SET note = NONE, version = version + 1
                     WHERE interview IN $talks AND note != NONE
                       AND company = type::record('company', $company);",
            )
            .bind("id", id)
            .bind("company", company)
            .run()
            .await?;
        erased += 1;
    }
    Ok(erased)
}

/// The applicant's own consent to be kept for later openings, past the
/// keeping: the day it was given, not one to come, and how, at the version
/// read. Without it nobody is in the pool.
pub async fn pool_consent(ctx: &Ctx, input: Pooling) -> Result<ApplicantShown> {
    let row = applicant_row(ctx.handle(), &input.id).await?;
    company::write_company(ctx.handle(), Some(&row.company))?;
    if row.version != input.version {
        return Err(stale(&row.id));
    }
    if row.erased || row.pool_consent_on.is_some() {
        return Err(AppError::new("recruitment.cannot_pool").on_field("givenOn"));
    }
    let given = chrono::NaiveDate::parse_from_str(input.given_on.trim(), "%Y-%m-%d")
        .map_err(|_| AppError::new("recruitment.bad_day").on_field("givenOn"))?;
    if given > ctx.today().date {
        return Err(AppError::new("recruitment.not_yet").on_field("givenOn"));
    }
    let how = input.how.trim();
    if how.is_empty() || how.chars().count() > 500 {
        return Err(AppError::new("recruitment.say_how").on_field("how"));
    }
    ctx.handle()
        .guarded(format!(
            "LET $done = (UPDATE type::record('applicant', $id)
                 SET pool_consent_on = $given, pool_consent_how = $how, version = version + 1
                 WHERE version = $version AND erased = false AND pool_consent_on = NONE
                 RETURN VALUE id);
             IF array::len($done) = 0 {{ THROW '{STALE}' }};"
        ))
        .bind("id", &row.id)
        .bind("version", input.version)
        .bind("given", given.format("%Y-%m-%d").to_string())
        .bind("how", how)
        .run()
        .await?;
    applicant(ctx, &row.id).await
}

/// The consent to the pool withdrawn, from today: the keeping counts again
/// from then, once the process is over.
pub async fn pool_withdraw(ctx: &Ctx, at: At) -> Result<ApplicantShown> {
    let row = applicant_row(ctx.handle(), &at.id).await?;
    company::write_company(ctx.handle(), Some(&row.company))?;
    if row.version != at.version {
        return Err(stale(&row.id));
    }
    ctx.handle()
        .guarded(format!(
            "LET $done = (UPDATE type::record('applicant', $id)
                 SET pool_withdrawn_on = $today, version = version + 1
                 WHERE version = $version AND pool_consent_on != NONE AND pool_withdrawn_on = NONE
                 RETURN VALUE id);
             IF array::len($done) = 0 {{ THROW '{STALE}' }};"
        ))
        .bind("id", &row.id)
        .bind("version", at.version)
        .bind("today", today(ctx))
        .run()
        .await?;
    applicant(ctx, &row.id).await
}
