//! Competence evidence (spec 168). A pass that names a method writes one row
//! from the attempt. A person may also record a method or a free title by
//! hand, and correct it once by a new row. Nothing here writes
//! `method_authorisation`: the laboratory still decides who may run a method.

use chrono::NaiveDate;
use serde::Deserialize;
use surrealdb::types::SurrealValue;
use xlarge_platform::context::Ctx;
use xlarge_platform::db::Handle;
use xlarge_platform::error::{AppError, Result};
use xlarge_platform::page::{Cursor, Listing, Page, SortKey};
use xlarge_platform::wire::tidy;

use crate::courses;
use crate::model::{Evidence, EvidenceFilter, NewCompetence};

const NOTE_MOST: usize = 500;
const TITLE_MOST: usize = 200;
const ISO: [&str; 2] = ["iso-iec-17025", "iso-15189"];

const FIELDS: &str = "record::id(id) AS id, record::id(employee) AS employee, \
     employee.name AS employee_name, \
     IF method = NONE THEN NONE ELSE record::id(method) END AS method, \
     IF method = NONE THEN NONE ELSE method.code END AS method_code, \
     title, \
     IF course_revision = NONE THEN NONE ELSE record::id(course_revision) END AS course_revision, \
     IF attempt = NONE THEN NONE ELSE record::id(attempt) END AS attempt, \
     record::id(assessor) AS assessor, assessed_on, expires_on, iso, note, \
     IF corrects = NONE THEN NONE ELSE record::id(corrects) END AS corrects, \
     IF replaced_by = NONE THEN NONE ELSE record::id(replaced_by) END AS replaced_by";

#[derive(Debug, Deserialize, SurrealValue)]
struct Stored {
    id: String,
    employee: String,
    employee_name: String,
    method: Option<String>,
    method_code: Option<String>,
    title: Option<String>,
    course_revision: Option<String>,
    attempt: Option<String>,
    assessor: String,
    assessed_on: String,
    expires_on: Option<String>,
    iso: Option<String>,
    note: Option<String>,
    corrects: Option<String>,
    replaced_by: Option<String>,
}

fn may_write(ctx: &Ctx) -> bool {
    xlarge_platform::permission::allows_for(ctx.principal(), "trainings.write")
}

fn day(text: &str, field: &str) -> Result<NaiveDate> {
    NaiveDate::parse_from_str(text.trim(), "%Y-%m-%d")
        .map_err(|_| AppError::new("trainings.not_a_day").on_field(field))
}

fn shown(row: Stored, today: NaiveDate) -> Evidence {
    let label = row
        .title
        .clone()
        .filter(|text| !text.is_empty())
        .or_else(|| row.method_code.clone())
        .unwrap_or_default();
    Evidence {
        standing: courses::standing(row.expires_on.as_deref(), today).to_string(),
        label,
        id: row.id,
        employee: row.employee,
        employee_name: row.employee_name,
        method: row.method,
        method_code: row.method_code,
        title: row.title,
        course_revision: row.course_revision,
        attempt: row.attempt,
        assessor: row.assessor,
        assessed_on: row.assessed_on,
        expires_on: row.expires_on,
        iso: row.iso,
        note: row.note,
        corrects: row.corrects,
        replaced_by: row.replaced_by,
    }
}

async fn staff_card(handle: &Handle, card: &str) -> Result<String> {
    let card = card.trim().trim_start_matches("employees:");
    xlarge_module_employees::published::card(handle, card)
        .await?
        .filter(|staff| !staff.archived)
        .map(|staff| staff.id)
        .ok_or_else(|| AppError::not_found("trainings.no_such_card").on_field("employee"))
}

async fn method_id(ctx: &Ctx, method: &str) -> Result<String> {
    if !ctx.workspace_has("lab_methods") {
        return Err(AppError::forbidden("trainings.no_methods_here").on_field("method"));
    }
    let method = method.trim().trim_start_matches("test_method:");
    method_named(ctx, method)
        .await?
        .ok_or_else(|| AppError::not_found("trainings.no_such_method").on_field("method"))
}

/// The laboratory's method by its id, asked through the platform's lookups
/// by name (spec 207 step 1.4): its id, or `None` when there is no such
/// method or no module in this build answers.
pub(crate) async fn method_named(ctx: &Ctx, method: &str) -> Result<Option<String>> {
    #[derive(serde::Deserialize)]
    struct Method {
        id: String,
    }
    let found = xlarge_platform::lookup::ask::<Option<Method>>(
        ctx.handle(),
        "lab_methods.by_id",
        serde_json::json!({ "id": method }),
    )
    .await?
    .flatten();
    Ok(found.map(|found| found.id))
}

fn checked_iso(iso: Option<String>) -> Result<Option<String>> {
    let Some(iso) = tidy(iso) else {
        return Ok(None);
    };
    if ISO.contains(&iso.as_str()) {
        Ok(Some(iso))
    } else {
        Err(AppError::new("trainings.no_such_iso").on_field("iso"))
    }
}

async fn one(handle: &Handle, id: &str) -> Result<Stored> {
    let mut found = handle
        .conn()
        .query(format!(
            "SELECT {FIELDS} FROM type::record('competence_record', $id)"
        ))
        .bind((
            "id",
            id.trim()
                .trim_start_matches("competence_record:")
                .to_string(),
        ))
        .await
        .map_err(AppError::from)?;
    let row: Option<Stored> = found.take(0).map_err(AppError::from)?;
    row.ok_or_else(|| AppError::not_found("trainings.no_such_competence").with("id", id))
}

struct Saving {
    card: String,
    method: Option<String>,
    title: Option<String>,
    day: String,
    expires: Option<String>,
    iso: Option<String>,
    note: Option<String>,
    file: Option<String>,
    corrects: Option<String>,
    by: String,
}

/// Record evidence, or correct an earlier row by writing the next one.
/// The earlier row is marked replaced in the same transaction. A pass is
/// not this function: that write lives with the attempt, and neither writes
/// an authorisation.
pub async fn record(ctx: &Ctx, input: NewCompetence) -> Result<Evidence> {
    if !may_write(ctx) {
        return Err(AppError::forbidden("trainings.write_only"));
    }
    let card = staff_card(ctx.handle(), &input.employee).await?;
    let method = tidy(input.method);
    let title = tidy(input.title);
    if method.is_some() == title.is_some() {
        return Err(AppError::new("trainings.competence_names_what").on_field("title"));
    }
    let method = match method {
        Some(named) => Some(method_id(ctx, &named).await?),
        None => None,
    };
    let title = match title {
        Some(title) if title.len() <= TITLE_MOST && !title.is_empty() => Some(title),
        Some(_) => return Err(AppError::new("trainings.title_too_long").on_field("title")),
        None => None,
    };
    let assessed = day(&input.assessed_on, "assessedOn")?;
    if assessed > ctx.today().date {
        return Err(AppError::new("trainings.assessed_later").on_field("assessedOn"));
    }
    let expires = match tidy(input.expires_on) {
        Some(typed) => Some(day(&typed, "expiresOn")?),
        None => None,
    };
    if expires.is_some_and(|expires| expires < assessed) {
        return Err(AppError::new("trainings.expires_before").on_field("expiresOn"));
    }
    let iso = checked_iso(input.iso)?;
    let note = tidy(input.note);
    if note
        .as_deref()
        .is_some_and(|text| text.chars().count() > NOTE_MOST)
    {
        return Err(AppError::new("trainings.note_too_long").on_field("note"));
    }
    let file = match tidy(input.file) {
        Some(file) => Some(xlarge_platform::files::get(ctx.handle(), &file).await?.id),
        None => None,
    };
    let corrects = match tidy(input.corrects) {
        Some(old) => {
            let old = one(ctx.handle(), &old).await?;
            if old.employee != card {
                return Err(AppError::new("trainings.not_their_record").on_field("corrects"));
            }
            if old.replaced_by.is_some() {
                return Err(AppError::new("trainings.replaced_already").on_field("corrects"));
            }
            Some(old.id)
        }
        None => None,
    };
    let id = xlarge_platform::ids::new_id();
    let saving = Saving {
        card,
        method,
        title,
        day: assessed.format("%Y-%m-%d").to_string(),
        expires: expires.map(|day| day.format("%Y-%m-%d").to_string()),
        iso,
        note,
        file,
        corrects,
        by: ctx.actor().to_string(),
    };
    write(ctx.handle(), &id, &saving).await?;
    if let Some(file) = saving.file.clone() {
        xlarge_platform::files::set_about(
            ctx.handle(),
            &file,
            Some(&format!("employees:{}", saving.card)),
        )
        .await?;
    }
    Ok(shown(one(ctx.handle(), &id).await?, ctx.today().date))
}

/// One statement for a method and one for a title. An `IF` that still builds
/// the other record refuses the empty side. Every caller value stays bound.
async fn write(handle: &Handle, id: &str, saving: &Saving) -> Result<()> {
    let saved = match (saving.method.is_some(), saving.corrects.is_some()) {
        (true, false) => handle.guarded(
            "CREATE type::record('competence_record', $id) SET
                 employee = type::record('employees', $card),
                 method = type::record('test_method', $method),
                 title = NONE,
                 course_revision = NONE, attempt = NONE,
                 file = $file ?? NONE,
                 assessor = type::record('app_user', $by),
                 assessed_on = $day, expires_on = $expires ?? NONE,
                 iso = $iso ?? NONE, note = $note ?? NONE,
                 corrects = NONE,
                 created_by = type::record('app_user', $by);",
        ),
        (true, true) => handle.guarded(
            "CREATE type::record('competence_record', $id) SET
                 employee = type::record('employees', $card),
                 method = type::record('test_method', $method),
                 title = NONE,
                 course_revision = NONE, attempt = NONE,
                 file = $file ?? NONE,
                 assessor = type::record('app_user', $by),
                 assessed_on = $day, expires_on = $expires ?? NONE,
                 iso = $iso ?? NONE, note = $note ?? NONE,
                 corrects = type::record('competence_record', $corrects),
                 created_by = type::record('app_user', $by);
             LET $replaced = (UPDATE type::record('competence_record', $corrects)
                 SET replaced_by = type::record('competence_record', $id)
                 WHERE replaced_by = NONE RETURN VALUE id);
             IF array::len($replaced) = 0 {
                 THROW '{\"code\":\"trainings.replaced_already\",\"field\":\"corrects\"}';
             };",
        ),
        (false, false) => handle.guarded(
            "CREATE type::record('competence_record', $id) SET
                 employee = type::record('employees', $card),
                 title = $title,
                 course_revision = NONE, attempt = NONE,
                 file = $file ?? NONE,
                 assessor = type::record('app_user', $by),
                 assessed_on = $day, expires_on = $expires ?? NONE,
                 iso = $iso ?? NONE, note = $note ?? NONE,
                 corrects = NONE,
                 created_by = type::record('app_user', $by);",
        ),
        (false, true) => handle.guarded(
            "CREATE type::record('competence_record', $id) SET
                 employee = type::record('employees', $card),
                 title = $title,
                 course_revision = NONE, attempt = NONE,
                 file = $file ?? NONE,
                 assessor = type::record('app_user', $by),
                 assessed_on = $day, expires_on = $expires ?? NONE,
                 iso = $iso ?? NONE, note = $note ?? NONE,
                 corrects = type::record('competence_record', $corrects),
                 created_by = type::record('app_user', $by);
             LET $replaced = (UPDATE type::record('competence_record', $corrects)
                 SET replaced_by = type::record('competence_record', $id)
                 WHERE replaced_by = NONE RETURN VALUE id);
             IF array::len($replaced) = 0 {
                 THROW '{\"code\":\"trainings.replaced_already\",\"field\":\"corrects\"}';
             };",
        ),
    };
    saved
        .bind("id", id)
        .bind("card", &saving.card)
        .bind("method", saving.method.clone())
        .bind("title", saving.title.clone())
        .bind("day", &saving.day)
        .bind("expires", saving.expires.clone())
        .bind("iso", saving.iso.clone())
        .bind("note", saving.note.clone())
        .bind("file", saving.file.clone())
        .bind("corrects", saving.corrects.clone())
        .bind("by", &saving.by)
        .run()
        .await
        .map_err(|err| {
            if err.code == "db.duplicate" {
                AppError::conflict("trainings.competence_held").on_field("method")
            } else {
                err
            }
        })?;
    Ok(())
}

/// Evidence still standing, newest assessment first, by where it stands today.
pub async fn list(ctx: &Ctx, filter: EvidenceFilter) -> Result<Listing<Evidence>> {
    let page = Page {
        cursor: filter.cursor.clone(),
        limit: filter.limit.and_then(|limit| u32::try_from(limit).ok()),
        query: filter.query.clone(),
    };
    let today = ctx.today().date;
    let soon = today + chrono::Duration::days(courses::DUE_DAYS);
    let mut conditions: Vec<&'static str> = vec!["replaced_by = NONE"];
    match tidy(filter.standing).as_deref() {
        Some("expired") => conditions.push("expires_on != NONE AND expires_on < $today"),
        Some("due") => {
            conditions.push("expires_on != NONE AND expires_on >= $today AND expires_on <= $soon");
        }
        Some("valid") => conditions.push("expires_on != NONE AND expires_on > $soon"),
        Some("lasting") => conditions.push("expires_on = NONE"),
        _ => {}
    }
    if page.searched().is_some() {
        conditions.push(
            "(fn::fold_key(employee.name) CONTAINS fn::fold_key($query)
              OR fn::fold_key(title ?? '') CONTAINS fn::fold_key($query)
              OR (method != NONE AND fn::fold_key(method.code) CONTAINS fn::fold_key($query)))",
        );
    }
    let mut binds = page.query_binds();
    binds.push((
        "today",
        serde_json::json!(today.format("%Y-%m-%d").to_string()),
    ));
    binds.push((
        "soon",
        serde_json::json!(soon.format("%Y-%m-%d").to_string()),
    ));
    let listing = xlarge_platform::page::read(
        ctx.handle(),
        xlarge_platform::page::Source {
            table: "competence_record",
            fields: FIELDS,
            order_by: "assessed_on",
            sort_key: SortKey::Text,
            newest_first: true,
            filter: &conditions,
        },
        &page,
        binds,
        |row: &Stored| Cursor::at(row.assessed_on.clone(), row.id.clone()),
    )
    .await?;
    Ok(Listing {
        rows: listing
            .rows
            .into_iter()
            .map(|row| shown(row, today))
            .collect(),
        next_cursor: listing.next_cursor,
    })
}

/// One card's evidence still standing. The staff-card slot reads this.
pub async fn on_card(ctx: &Ctx, card: &str) -> Result<Vec<Evidence>> {
    let mut found = ctx
        .handle()
        .conn()
        .query(format!(
            "SELECT {FIELDS} FROM competence_record
             WHERE employee = type::record('employees', $card) AND replaced_by = NONE
             ORDER BY assessed_on DESC LIMIT 200"
        ))
        .bind(("card", card.to_string()))
        .await
        .map_err(AppError::from)?;
    let rows: Vec<Stored> = found.take(0).map_err(AppError::from)?;
    let today = ctx.today().date;
    Ok(rows.into_iter().map(|row| shown(row, today)).collect())
}
