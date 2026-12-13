//! Who a course is assigned to, and whether it is late (spec 168).
//!
//! The target is one platform role or one staff card. Saving expands a role
//! to the active accounts holding it then, through each account's staff
//! card, and writes one enrolment each. An account with no card is skipped
//! and the assignment says how many. A person who joins the role later is
//! not enrolled until an admin assigns again; the unique key adds only the
//! people who were not there. A promotion does not create or erase a due
//! course, because the enrolment is a snapshot of that day.
//!
//! Overdue is read, never stored: the due day is before today and there is
//! no passed attempt for the revision published now. The bell's two rules
//! sit beside the certificate rules: due within seven days, and overdue.
//! The windows do not overlap. Seven days is when the bell speaks (spec
//! 168); it is not a cap with an override.

use std::collections::{HashMap, HashSet};

use chrono::NaiveDate;
use serde::Deserialize;
use surrealdb::types::SurrealValue;
use xlarge_platform::context::Ctx;
use xlarge_platform::db::Handle;
use xlarge_platform::error::{AppError, Result};
use xlarge_platform::identity::Role;
use xlarge_platform::wire::tidy;

use crate::model::{Assign, Assigned, Assignment, CourseResult, MyTraining};

/// A certificate's note is 500 characters. An assignment's note is the same
/// limit, with no separate override.
const NOTE_MOST: usize = 500;

fn is_admin(ctx: &Ctx) -> bool {
    xlarge_platform::permission::allows_for(ctx.principal(), "trainings.admin")
}

fn bare(id: &str, table: &str) -> String {
    id.trim()
        .trim_start_matches(&format!("{table}:"))
        .to_string()
}

fn day(text: &str) -> Result<NaiveDate> {
    NaiveDate::parse_from_str(text.trim(), "%Y-%m-%d")
        .map_err(|_| AppError::new("trainings.not_a_day").on_field("dueOn"))
}

fn counted(n: usize) -> Result<i64> {
    i64::try_from(n).map_err(|_| AppError::internal("trainings.score"))
}

/// `role:<one of the five>` or `person:<employees id>`. Anything else is
/// refused. The five are the platform's roles; there is no sixth and no
/// override.
enum Target {
    Role(String),
    Person(String),
}

fn target_of(raw: &str) -> Result<Target> {
    let raw = raw.trim();
    if let Some(role) = raw.strip_prefix("role:") {
        let role = role.trim();
        if Role::ALL.iter().any(|one| one.as_str() == role) {
            return Ok(Target::Role(role.to_string()));
        }
        return Err(AppError::new("trainings.assignment_target").on_field("target"));
    }
    if let Some(person) = raw.strip_prefix("person:") {
        let person = bare(person, "employees");
        if person.is_empty() {
            return Err(AppError::new("trainings.assignment_target").on_field("target"));
        }
        return Ok(Target::Person(person));
    }
    Err(AppError::new("trainings.assignment_target").on_field("target"))
}

fn shown(role: &Option<String>, employee: &Option<String>) -> String {
    match (role.as_deref(), employee.as_deref()) {
        (Some(role), _) => format!("role:{role}"),
        (None, Some(person)) => format!("person:{person}"),
        (None, None) => String::new(),
    }
}

#[derive(Debug, Deserialize, SurrealValue)]
struct CourseRef {
    id: String,
    archived: bool,
}

async fn course_of(handle: &Handle, id: &str) -> Result<CourseRef> {
    let mut found = handle
        .conn()
        .query("SELECT record::id(id) AS id, archived FROM type::record('course', $id)")
        .bind(("id", bare(id, "course")))
        .await
        .map_err(AppError::from)?;
    let rows: Vec<CourseRef> = found.take(0).map_err(AppError::from)?;
    rows.into_iter()
        .next()
        .ok_or_else(|| AppError::not_found("trainings.no_such_course").on_field("course"))
}

/// The staff cards a target reaches now, and how many active accounts were
/// skipped because they have no card.
async fn reach(handle: &Handle, target: &Target) -> Result<(Vec<String>, i64)> {
    match target {
        Target::Person(id) => {
            let card = xlarge_module_employees::published::card(handle, id).await?;
            match card {
                Some(card) if !card.archived => Ok((vec![card.id], 0)),
                _ => Err(AppError::not_found("trainings.no_such_card").on_field("target")),
            }
        }
        Target::Role(role) => {
            let mut cards = Vec::new();
            let mut skipped = 0i64;
            for user in xlarge_platform::identity::list_users(handle).await? {
                if user.state != "active" || &user.role != role {
                    continue;
                }
                match xlarge_module_employees::published::of_user(handle, &user.id).await? {
                    Some(card) if !card.archived => cards.push(card.id),
                    _ => skipped += 1,
                }
            }
            cards.sort();
            cards.dedup();
            Ok((cards, skipped))
        }
    }
}

#[derive(Debug, Deserialize, SurrealValue)]
struct Found {
    id: String,
}

async fn find(handle: &Handle, course: &str, target: &Target) -> Result<Option<String>> {
    // Each statement is a literal. The course, the role and the person stay bound.
    let mut found = match target {
        Target::Role(role) => handle
            .conn()
            .query(
                "SELECT record::id(id) AS id FROM course_assignment
                 WHERE course = type::record('course', $course) AND role = $role",
            )
            .bind(("course", course.to_string()))
            .bind(("role", role.clone()))
            .await
            .map_err(AppError::from)?,
        Target::Person(person) => handle
            .conn()
            .query(
                "SELECT record::id(id) AS id FROM course_assignment
                 WHERE course = type::record('course', $course)
                   AND employee = type::record('employees', $person)",
            )
            .bind(("course", course.to_string()))
            .bind(("person", person.clone()))
            .await
            .map_err(AppError::from)?,
    };
    let rows: Vec<Found> = found.take(0).map_err(AppError::from)?;
    Ok(rows.into_iter().next().map(|row| row.id))
}

async fn enrolled_ids(handle: &Handle, assignment: &str) -> Result<HashSet<String>> {
    let mut found = handle
        .conn()
        .query(
            "SELECT VALUE record::id(employee) FROM course_enrolment
             WHERE assignment = type::record('course_assignment', $id)",
        )
        .bind(("id", assignment.to_string()))
        .await
        .map_err(AppError::from)?;
    let rows: Vec<String> = found.take(0).map_err(AppError::from)?;
    Ok(rows.into_iter().collect())
}

fn fresh(cards: Vec<String>, have: &HashSet<String>) -> Vec<String> {
    cards.into_iter().filter(|id| !have.contains(id)).collect()
}

struct Saving<'a> {
    existing: Option<&'a str>,
    course: &'a str,
    target: &'a Target,
    due_on: &'a str,
    note: Option<&'a str>,
    skipped: i64,
    people: &'a [String],
    by: &'a str,
}

async fn write(handle: &Handle, saving: Saving<'_>) -> Result<String> {
    let id = saving
        .existing
        .map(str::to_string)
        .unwrap_or_else(xlarge_platform::ids::new_id);
    let (role, person) = match saving.target {
        Target::Role(role) => (Some(role.clone()), None),
        Target::Person(person) => (None, Some(person.clone())),
    };
    // One statement per target, written here as a literal. An `IF` that still
    // builds the other record refuses a role assignment, whose person is none,
    // as a bad employee. An empty `$people` enrols nobody. Every caller value
    // stays bound.
    let saved = match (saving.existing.is_none(), saving.target) {
        (true, Target::Role(_)) => handle.guarded(
            "CREATE type::record('course_assignment', $id) SET
                 course = type::record('course', $course),
                 role = $role,
                 due_on = $due,
                 note = $note ?? NONE,
                 skipped = $skipped,
                 archived = false,
                 created_by = type::record('app_user', $by);
             FOR $seat IN $people {
                 CREATE course_enrolment SET
                     assignment = type::record('course_assignment', $id),
                     employee = type::record('employees', $seat);
             };",
        ),
        (true, Target::Person(_)) => handle.guarded(
            "CREATE type::record('course_assignment', $id) SET
                 course = type::record('course', $course),
                 employee = type::record('employees', $person),
                 due_on = $due,
                 note = $note ?? NONE,
                 skipped = $skipped,
                 archived = false,
                 created_by = type::record('app_user', $by);
             FOR $seat IN $people {
                 CREATE course_enrolment SET
                     assignment = type::record('course_assignment', $id),
                     employee = type::record('employees', $seat);
             };",
        ),
        (false, _) => handle.guarded(
            "UPDATE type::record('course_assignment', $id) SET
                 due_on = $due,
                 note = $note ?? NONE,
                 skipped = $skipped,
                 archived = false;
             FOR $seat IN $people {
                 CREATE course_enrolment SET
                     assignment = type::record('course_assignment', $id),
                     employee = type::record('employees', $seat);
             };",
        ),
    };
    saved
        .bind("id", &id)
        .bind("course", saving.course)
        .bind("role", role)
        .bind("person", person)
        .bind("due", saving.due_on)
        .bind("note", saving.note)
        .bind("skipped", saving.skipped)
        .bind("people", saving.people)
        .bind("by", saving.by)
        .run()
        .await?;
    Ok(id)
}

/// Assign a course. An administrator only. The same course and target a
/// second time reuses the assignment and enrols only newcomers.
pub async fn assign(ctx: &Ctx, input: Assign) -> Result<Assigned> {
    if !is_admin(ctx) {
        return Err(AppError::forbidden("trainings.admin_only"));
    }
    let target = target_of(&input.target)?;
    let due = day(&input.due_on)?;
    let due_on = due.to_string();
    let note = tidy(input.note);
    if note
        .as_deref()
        .is_some_and(|text| text.chars().count() > NOTE_MOST)
    {
        return Err(AppError::new("trainings.note_too_long").on_field("note"));
    }
    let course = course_of(ctx.handle(), &input.course).await?;
    if course.archived {
        return Err(AppError::new("trainings.course_archived").on_field("course"));
    }
    let (cards, skipped) = reach(ctx.handle(), &target).await?;
    let existing = find(ctx.handle(), &course.id, &target).await?;
    let have = match &existing {
        Some(id) => enrolled_ids(ctx.handle(), id).await?,
        None => HashSet::new(),
    };
    let adding = fresh(cards, &have);
    let added = counted(adding.len())?;
    let enrolled = counted(have.len())? + added;
    let saving = Saving {
        existing: existing.as_deref(),
        course: &course.id,
        target: &target,
        due_on: &due_on,
        note: note.as_deref(),
        skipped,
        people: &adding,
        by: ctx.actor(),
    };
    let written = match write(ctx.handle(), saving).await {
        Ok(id) => id,
        Err(err) if err.code == "db.duplicate" && existing.is_none() => {
            let id = find(ctx.handle(), &course.id, &target)
                .await?
                .ok_or_else(|| AppError::internal("trainings.score"))?;
            let have = enrolled_ids(ctx.handle(), &id).await?;
            let adding = fresh_again(ctx.handle(), &target, &have).await?;
            let added_now = counted(adding.len())?;
            write(
                ctx.handle(),
                Saving {
                    existing: Some(&id),
                    course: &course.id,
                    target: &target,
                    due_on: &due_on,
                    note: note.as_deref(),
                    skipped,
                    people: &adding,
                    by: ctx.actor(),
                },
            )
            .await?;
            return Ok(Assigned {
                id,
                course: course.id,
                target: shown_target(&target),
                due_on,
                note,
                added: added_now,
                skipped,
                enrolled: counted(have.len())? + added_now,
            });
        }
        Err(err) => return Err(err),
    };
    Ok(Assigned {
        id: written,
        course: course.id,
        target: shown_target(&target),
        due_on,
        note,
        added,
        skipped,
        enrolled,
    })
}

fn shown_target(target: &Target) -> String {
    match target {
        Target::Role(role) => format!("role:{role}"),
        Target::Person(person) => format!("person:{person}"),
    }
}

async fn fresh_again(
    handle: &Handle,
    target: &Target,
    have: &HashSet<String>,
) -> Result<Vec<String>> {
    let (cards, _) = reach(handle, target).await?;
    Ok(fresh(cards, have))
}

/// Late when the due day is before today and the revision published now
/// has not been passed. No published revision is not a pass.
fn is_late(due_on: &str, today: NaiveDate, passed: bool) -> bool {
    NaiveDate::parse_from_str(due_on, "%Y-%m-%d").is_ok_and(|due| due < today && !passed)
}

#[derive(Debug, Deserialize, SurrealValue)]
struct Seat {
    id: String,
    course: String,
    code: String,
    title: String,
    employee: String,
    name: String,
    due_on: String,
    published: Option<String>,
    skipped: i64,
}

const SEAT_FIELDS: &str = "record::id(id) AS id, \
     record::id(assignment.course) AS course, assignment.course.code AS code, \
     assignment.course.title AS title, record::id(employee) AS employee, \
     employee.name AS name, assignment.due_on AS due_on, \
     IF assignment.course.published = NONE THEN NONE \
        ELSE record::id(assignment.course.published) END AS published, \
     assignment.skipped AS skipped";

#[derive(Debug, Deserialize, SurrealValue)]
struct Sat {
    employee: String,
    revision: String,
    score: Option<i64>,
    passed: Option<bool>,
}

struct Standing {
    passed: bool,
    score: Option<i64>,
}

async fn standings(handle: &Handle) -> Result<HashMap<(String, String), Standing>> {
    let mut found = handle
        .conn()
        .query(
            "SELECT record::id(employee) AS employee, record::id(revision) AS revision,
                    score, passed
             FROM attempt WHERE finished_at != NONE
             ORDER BY finished_at DESC",
        )
        .await
        .map_err(AppError::from)?;
    let rows: Vec<Sat> = found.take(0).map_err(AppError::from)?;
    let mut out = HashMap::new();
    for row in rows {
        let entry = out.entry((row.employee, row.revision)).or_insert(Standing {
            passed: false,
            score: row.score,
        });
        if row.passed == Some(true) {
            entry.passed = true;
        }
    }
    Ok(out)
}

fn judge(
    seat: &Seat,
    today: NaiveDate,
    marks: &HashMap<(String, String), Standing>,
) -> (bool, bool, Option<i64>) {
    let standing = seat
        .published
        .as_ref()
        .and_then(|revision| marks.get(&(seat.employee.clone(), revision.clone())));
    let passed = standing.is_some_and(|one| one.passed);
    let score = standing.and_then(|one| one.score);
    (passed, is_late(&seat.due_on, today, passed), score)
}

/// Courses one staff card is enrolled on. Late is read the same way as on
/// my training: the due day is before today and the revision published now
/// has not been passed.
pub async fn courses_for(ctx: &Ctx, card: &str) -> Result<Vec<MyTraining>> {
    let mut found = ctx
        .handle()
        .conn()
        .query(format!(
            "SELECT {SEAT_FIELDS} FROM course_enrolment
             WHERE employee = type::record('employees', $card)
               AND assignment.archived = false
             ORDER BY assignment.due_on"
        ))
        .bind(("card", card.to_string()))
        .await
        .map_err(AppError::from)?;
    let seats: Vec<Seat> = found.take(0).map_err(AppError::from)?;
    let marks = standings(ctx.handle()).await?;
    let today = ctx.today().date;
    Ok(seats
        .iter()
        .map(|seat| {
            let (passed, late, score) = judge(seat, today, &marks);
            MyTraining {
                id: seat.id.clone(),
                course: seat.course.clone(),
                code: seat.code.clone(),
                title: seat.title.clone(),
                due_on: seat.due_on.clone(),
                passed,
                late,
                score,
            }
        })
        .collect())
}

/// The caller's own assignments. No staff card is an empty list, not a
/// refusal: there is nothing of theirs to show.
pub async fn my_training(ctx: &Ctx) -> Result<Vec<MyTraining>> {
    let card = match xlarge_module_employees::published::of_user(ctx.handle(), ctx.actor()).await? {
        Some(card) if !card.archived => card.id,
        _ => return Ok(Vec::new()),
    };
    courses_for(ctx, &card).await
}

/// Who is enrolled, who passed, who is late. An administrator only: a
/// result is somebody else's.
pub async fn course_results(ctx: &Ctx) -> Result<Vec<CourseResult>> {
    if !is_admin(ctx) {
        return Err(AppError::forbidden("trainings.admin_only"));
    }
    let mut found = ctx
        .handle()
        .conn()
        .query(format!(
            "SELECT {SEAT_FIELDS} FROM course_enrolment
             WHERE assignment.archived = false
             ORDER BY assignment.course.code, employee.name"
        ))
        .await
        .map_err(AppError::from)?;
    let seats: Vec<Seat> = found.take(0).map_err(AppError::from)?;
    let marks = standings(ctx.handle()).await?;
    let today = ctx.today().date;
    Ok(seats
        .iter()
        .map(|seat| {
            let (passed, late, score) = judge(seat, today, &marks);
            CourseResult {
                id: seat.id.clone(),
                course: seat.course.clone(),
                code: seat.code.clone(),
                title: seat.title.clone(),
                employee: seat.employee.clone(),
                name: seat.name.clone(),
                due_on: seat.due_on.clone(),
                passed,
                late,
                score,
                skipped: seat.skipped,
            }
        })
        .collect())
}

#[derive(Debug, Deserialize, SurrealValue)]
struct AssignmentRow {
    id: String,
    course: String,
    code: String,
    title: String,
    role: Option<String>,
    employee: Option<String>,
    due_on: String,
    note: Option<String>,
    skipped: i64,
    archived: bool,
}

/// The assignments, so a screen can say how many accounts were skipped.
/// An administrator only.
pub async fn assignments(ctx: &Ctx) -> Result<Vec<Assignment>> {
    if !is_admin(ctx) {
        return Err(AppError::forbidden("trainings.admin_only"));
    }
    let mut found = ctx
        .handle()
        .conn()
        .query(
            "SELECT record::id(id) AS id, record::id(course) AS course,
                    course.code AS code, course.title AS title, role,
                    IF employee = NONE THEN NONE ELSE record::id(employee) END AS employee,
                    due_on, note, skipped, archived
             FROM course_assignment WHERE archived = false
             ORDER BY due_on, course.code",
        )
        .await
        .map_err(AppError::from)?;
    let rows: Vec<AssignmentRow> = found.take(0).map_err(AppError::from)?;
    Ok(rows
        .into_iter()
        .map(|row| Assignment {
            id: row.id,
            course: row.course,
            code: row.code,
            title: row.title,
            target: shown(&row.role, &row.employee),
            due_on: row.due_on,
            note: row.note,
            skipped: row.skipped,
            archived: row.archived,
        })
        .collect())
}

/// A course due within seven days, and a course overdue, each to the person
/// and to their manager, once an enrolment and a window. A pass of the
/// revision published now drops the row out of both, because `passed_now`
/// is read. Installed beside the certificate rules, from `seed`.
pub async fn bell_rules(handle: &Handle) -> Result<()> {
    use xlarge_platform::notify::{Level, NewRule, ensure_rule};
    let due = "assignment.archived = false AND passed_now = false \
               AND assignment.due_on >= $today \
               AND assignment.due_on <= time::format(<datetime> ($today + 'T00:00:00Z') + 7d, '%Y-%m-%d')";
    let overdue =
        "assignment.archived = false AND passed_now = false AND assignment.due_on < $today";
    let person = "employee.user != NONE";
    let manager = "employee.manager != NONE AND employee.manager.user != NONE";
    for (key, name, window, which, to, code, link) in [
        (
            "trainings.course_due",
            "A course due",
            "due",
            due,
            ("employee.user", person),
            "trainings.alert.course_due",
            "screen:trainings.my_training",
        ),
        (
            "trainings.course_due_manager",
            "A course of somebody of yours due",
            "due",
            due,
            ("employee.manager.user", manager),
            "trainings.alert.course_due_theirs",
            "screen:trainings.course_results",
        ),
        (
            "trainings.course_overdue",
            "A course overdue",
            "overdue",
            overdue,
            ("employee.user", person),
            "trainings.alert.course_overdue",
            "screen:trainings.my_training",
        ),
        (
            "trainings.course_overdue_manager",
            "A course of somebody of yours overdue",
            "overdue",
            overdue,
            ("employee.manager.user", manager),
            "trainings.alert.course_overdue_theirs",
            "screen:trainings.course_results",
        ),
    ] {
        let (to, whose) = to;
        ensure_rule(
            handle,
            NewRule {
                key: key.into(),
                name: name.into(),
                query: format!(
                    "SELECT string::concat(record::id(id), '@{window}') AS id, \
                     employee.name AS name, assignment.course.title AS title, \
                     assignment.due_on AS due, record::id({to}) AS to FROM course_enrolment \
                     WHERE {which} AND {whose}"
                ),
                code: code.into(),
                level: Some(Level::Warning),
                role: Some(Role::Manager),
                link: Some(link.into()),
            },
        )
        .await?;
    }
    Ok(())
}
