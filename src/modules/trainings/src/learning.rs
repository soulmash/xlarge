//! Courses, the revision publishing freezes, and the lessons of a revision
//! (spec 168).
//!
//! A course has one draft. Publishing sets that revision's published time,
//! which freezes it and every lesson on it, and opens the next number. The
//! course's version is the turn: a save, a publish and an archive each move
//! it by one, so two people who read the same version cannot both write it.
//! A lesson is added to the open draft only.

use chrono::{DateTime, Months, NaiveDate, Utc};
use serde::Serialize;
use surrealdb::types::SurrealValue;
use xlarge_platform::context::Ctx;
use xlarge_platform::db::Handle;
use xlarge_platform::error::{AppError, Result};
use xlarge_platform::wire::tidy;

use crate::courses;
use crate::model::{
    Attempt, AttemptAt, AttemptStart, Course, CourseAt, CourseChange, Finish, Lesson, LessonAt,
    LessonSave, NewCourse, OfferedCourse, OpenLesson, OpenQuestion, Question, QuestionAt,
    QuestionSave,
};

mod catalogue;
mod lessons;
mod quiz;
mod sitting;

pub use catalogue::{offered, open_lessons, open_questions};
pub use lessons::{lessons, remove_lesson, save_lesson};
pub use quiz::{remove_question, save_question};
pub(crate) use sitting::mark;
pub use sitting::{attempt, finish, start};

use quiz::{QUIZ_AT_LEAST, QUIZ_AT_MOST, questions_of};

const LESSON_FIELDS: &str = "record::id(id) AS id, record::id(revision) AS revision, \
     position, title, kind, body, file";

const COURSE_FIELDS: &str = "record::id(id) AS id, code, title, summary, \
     IF training = NONE THEN NONE ELSE record::id(training) END AS training, \
     IF training = NONE THEN NONE ELSE training.code END AS training_code, \
     IF method = NONE THEN NONE ELSE record::id(method) END AS method, \
     iso, pass_mark, record::id(draft) AS draft, draft.number AS draft_number, \
     IF published = NONE THEN NONE ELSE record::id(published) END AS published, \
     IF published = NONE THEN NONE ELSE published.number END AS published_number, \
     archived, version";

const STALE: &str = "{\"code\":\"trainings.stale\",\"field\":\"version\"}";
const FROZEN: &str = "{\"code\":\"trainings.revision_frozen\"}";

const ISO: [&str; 2] = ["iso-iec-17025", "iso-15189"];

fn is_admin(ctx: &Ctx) -> bool {
    xlarge_platform::permission::allows_for(ctx.principal(), "trainings.admin")
}

fn bare(id: &str, table: &str) -> String {
    id.trim()
        .trim_start_matches(&format!("{table}:"))
        .to_string()
}

fn checked_pass(mark: Option<i64>) -> Result<Option<i64>> {
    match mark {
        Some(mark) if !(1..=100).contains(&mark) => {
            Err(AppError::new("trainings.bad_pass_mark").on_field("passMark"))
        }
        other => Ok(other),
    }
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

fn checked_summary(summary: Option<String>) -> Result<Option<String>> {
    let summary = tidy(summary);
    if summary
        .as_deref()
        .is_some_and(|text| text.chars().count() > 2000)
    {
        return Err(AppError::new("trainings.summary_too_long").on_field("summary"));
    }
    Ok(summary)
}

/// The training a course completes, by id or code, or nothing.
async fn training_id(handle: &Handle, training: Option<String>) -> Result<Option<String>> {
    let Some(named) = tidy(training) else {
        return Ok(None);
    };
    let named = named.trim_start_matches("training:");
    Ok(Some(courses::training(handle, named).await?.id))
}

/// A method, only where the workspace has the laboratory's module. The call
/// is what `uses = ["lab_methods"]` is for; without the module the table is
/// not there, so this refuses before asking.
async fn method_id(ctx: &Ctx, method: Option<String>) -> Result<Option<String>> {
    let Some(method) = tidy(method) else {
        return Ok(None);
    };
    if !ctx.workspace_has("lab_methods") {
        return Err(AppError::forbidden("trainings.no_methods_here").on_field("method"));
    }
    let method = method.trim_start_matches("test_method:");
    let found = crate::competence::method_named(ctx, method)
        .await?
        .ok_or_else(|| AppError::not_found("trainings.no_such_method").on_field("method"))?;
    Ok(Some(found))
}

/// The courses, archived last. The editor searches them itself.
pub async fn courses(ctx: &Ctx) -> Result<Vec<Course>> {
    if !is_admin(ctx) {
        return Err(AppError::forbidden("trainings.admin_only"));
    }
    let mut found = ctx
        .handle()
        .conn()
        .query(format!(
            "SELECT {COURSE_FIELDS} FROM course ORDER BY archived, code"
        ))
        .await
        .map_err(AppError::from)?;
    found.take(0).map_err(AppError::from)
}

async fn course(handle: &Handle, id: &str) -> Result<Course> {
    let mut found = handle
        .conn()
        .query(format!(
            "SELECT {COURSE_FIELDS} FROM type::record('course', $id)"
        ))
        .bind(("id", id.to_string()))
        .await
        .map_err(AppError::from)?;
    let rows: Vec<Course> = found.take(0).map_err(AppError::from)?;
    rows.into_iter()
        .next()
        .ok_or_else(|| AppError::not_found("trainings.no_such_course").on_field("id"))
}

#[derive(Debug, Serialize, serde::Deserialize, SurrealValue)]
struct Revision {
    id: String,
    course: String,
    number: i64,
    published_at: Option<DateTime<Utc>>,
    published_by: Option<String>,
}

async fn revision(handle: &Handle, id: &str) -> Result<Revision> {
    let mut found = handle
        .conn()
        .query(
            "SELECT record::id(id) AS id, record::id(course) AS course, number, published_at,
                    IF published_by = NONE THEN NONE ELSE record::id(published_by) END AS published_by
             FROM type::record('course_revision', $id)",
        )
        .bind(("id", bare(id, "course_revision")))
        .await
        .map_err(AppError::from)?;
    let rows: Vec<Revision> = found.take(0).map_err(AppError::from)?;
    rows.into_iter()
        .next()
        .ok_or_else(|| AppError::new("trainings.no_draft").on_field("id"))
}

/// The version the caller read, or the one the course has now.
fn version_read(asked: Option<i64>, found: i64) -> Result<i64> {
    match asked {
        Some(version) if version != found => {
            Err(AppError::new("trainings.stale").on_field("version"))
        }
        Some(version) => Ok(version),
        None => Ok(found),
    }
}

/// Draft a course and its first revision, in one write. The version stays 1:
/// nothing was there to take a turn against.
pub async fn draft(ctx: &Ctx, input: NewCourse) -> Result<Vec<Course>> {
    if !is_admin(ctx) {
        return Err(AppError::forbidden("trainings.admin_only"));
    }
    let code = input.code.trim().to_uppercase();
    if code.is_empty() || code.chars().count() > 24 {
        return Err(AppError::new("trainings.say_the_code").on_field("code"));
    }
    let title = input.title.trim();
    if title.is_empty() || title.chars().count() > 200 {
        return Err(AppError::new("trainings.say_the_title").on_field("title"));
    }
    let summary = checked_summary(input.summary)?.unwrap_or_default();
    let pass_mark = checked_pass(input.pass_mark)?.unwrap_or(80);
    let training = training_id(ctx.handle(), input.training).await?;
    let method = method_id(ctx, input.method).await?;
    let iso = checked_iso(input.iso)?;
    let taken: Vec<String> = ctx
        .handle()
        .conn()
        .query("SELECT VALUE code FROM course WHERE code = $code")
        .bind(("code", code.clone()))
        .await
        .map_err(AppError::from)?
        .take(0)
        .map_err(AppError::from)?;
    if !taken.is_empty() {
        return Err(AppError::conflict("trainings.code_taken").on_field("code"));
    }
    let id = xlarge_platform::ids::new_id();
    let draft_id = xlarge_platform::ids::new_id();
    ctx.handle()
        .guarded(
            "CREATE type::record('course', $id) SET
                 code = $code, title = $title, summary = $summary,
                 training = IF ($training ?? NONE) = NONE THEN NONE
                     ELSE type::record('training', $training) END,
                 method = IF ($method ?? NONE) = NONE THEN NONE
                     ELSE type::record('test_method', $method) END,
                 iso = $iso ?? NONE, pass_mark = <int> $pass_mark,
                 draft = type::record('course_revision', $draft);
             CREATE type::record('course_revision', $draft) SET
                 course = type::record('course', $id), number = 1;",
        )
        .bind("id", &id)
        .bind("draft", &draft_id)
        .bind("code", &code)
        .bind("title", title)
        .bind("summary", &summary)
        .bind("training", training)
        .bind("method", method)
        .bind("iso", iso)
        .bind("pass_mark", pass_mark)
        .run()
        .await?;
    courses(ctx).await
}

/// Change what the course says. The published revision is not this row, so a
/// title saved after publishing does not move the revision a completion will
/// name. An archived course is refused before the version, so a put-away
/// course is not told it is merely stale.
pub async fn save(ctx: &Ctx, change: CourseChange) -> Result<Vec<Course>> {
    if !is_admin(ctx) {
        return Err(AppError::forbidden("trainings.admin_only"));
    }
    let id = bare(&change.id, "course");
    let found = course(ctx.handle(), &id).await?;
    if found.archived {
        return Err(AppError::new("trainings.course_archived").on_field("id"));
    }
    let title = tidy(change.title);
    if title
        .as_deref()
        .is_some_and(|title| title.chars().count() > 200)
    {
        return Err(AppError::new("trainings.say_the_title").on_field("title"));
    }
    let summary = checked_summary(change.summary)?;
    let pass_mark = checked_pass(change.pass_mark)?;
    let training = training_id(ctx.handle(), change.training).await?;
    let method = method_id(ctx, change.method).await?;
    let iso = checked_iso(change.iso)?;
    let version = version_read(change.version, found.version)?;
    ctx.handle()
        .guarded(format!(
            "LET $done = (UPDATE type::record('course', $id) SET
                 title = $title ?? title, summary = $summary ?? summary,
                 training = IF ($training ?? NONE) = NONE THEN training
                     ELSE type::record('training', $training) END,
                 method = IF ($method ?? NONE) = NONE THEN method
                     ELSE type::record('test_method', $method) END,
                 iso = $iso ?? iso,
                 pass_mark = IF ($pass_mark ?? NONE) = NONE THEN pass_mark
                     ELSE <int> $pass_mark END,
                 version = version + 1
                 WHERE version = $version AND archived = false RETURN VALUE id);
             IF array::len($done) = 0 {{ THROW '{STALE}' }};"
        ))
        .bind("id", &id)
        .bind("version", version)
        .bind("title", title)
        .bind("summary", summary)
        .bind("training", training)
        .bind("method", method)
        .bind("iso", iso)
        .bind("pass_mark", pass_mark)
        .run()
        .await?;
    courses(ctx).await
}

/// What was published, for the chain. The answer is the course list, so the
/// revision's id is this, not the list.
#[derive(Serialize)]
struct Published {
    id: String,
    course: String,
    number: i64,
}

/// Freeze the draft and open the next number. The revision is marked published
/// first, which clears the one-draft key, and the next revision is then created.
pub async fn publish(ctx: &Ctx, at: CourseAt) -> Result<Vec<Course>> {
    if !is_admin(ctx) {
        return Err(AppError::forbidden("trainings.admin_only"));
    }
    let id = bare(&at.id, "course");
    let found = course(ctx.handle(), &id).await?;
    if found.archived {
        return Err(AppError::new("trainings.course_archived").on_field("id"));
    }
    let version = version_read(at.version, found.version)?;
    let open = revision(ctx.handle(), &found.draft).await?;
    if open.published_at.is_some() {
        return Err(AppError::new("trainings.revision_frozen").on_field("id"));
    }
    // Five to ten, before the chain is told. The database checks again when
    // the revision is marked published. No override: the owner set the size.
    let questions = questions_of(ctx.handle(), &open.id).await?.len();
    if !(QUIZ_AT_LEAST..=QUIZ_AT_MOST).contains(&questions) {
        return Err(AppError::new("trainings.quiz_size").on_field("id"));
    }
    ctx.remember(&Published {
        id: open.id.clone(),
        course: open.course.clone(),
        number: open.number,
    });
    let next = xlarge_platform::ids::new_id();
    ctx.handle()
        .guarded(format!(
            "LET $frozen = (UPDATE type::record('course_revision', $draft)
                 SET published_at = time::now(),
                     published_by = type::record('app_user', $me)
                 WHERE published_at = NONE RETURN VALUE id);
             IF array::len($frozen) = 0 {{ THROW '{FROZEN}' }};
             CREATE type::record('course_revision', $next) SET
                 course = type::record('course', $id), number = $number + 1;
             LET $done = (UPDATE type::record('course', $id) SET
                 published = type::record('course_revision', $draft),
                 draft = type::record('course_revision', $next),
                 version = version + 1
                 WHERE version = $version RETURN VALUE id);
             IF array::len($done) = 0 {{ THROW '{STALE}' }};"
        ))
        .bind("id", &id)
        .bind("draft", &open.id)
        .bind("next", &next)
        .bind("number", open.number)
        .bind("version", version)
        .bind("me", ctx.actor())
        .run()
        .await?;
    courses(ctx).await
}

/// Put a course away. The row stays, and so does every revision. Putting one
/// away again moves the version, as a training's archive does.
pub async fn archive(ctx: &Ctx, at: CourseAt) -> Result<Vec<Course>> {
    if !is_admin(ctx) {
        return Err(AppError::forbidden("trainings.admin_only"));
    }
    let id = bare(&at.id, "course");
    let found = course(ctx.handle(), &id).await?;
    let version = version_read(at.version, found.version)?;
    ctx.handle()
        .guarded(format!(
            "LET $done = (UPDATE type::record('course', $id)
                 SET archived = true, version = version + 1
                 WHERE version = $version RETURN VALUE id);
             IF array::len($done) = 0 {{ THROW '{STALE}' }};"
        ))
        .bind("id", &id)
        .bind("version", version)
        .run()
        .await?;
    courses(ctx).await
}
