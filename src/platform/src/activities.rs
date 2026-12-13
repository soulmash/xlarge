//! An activity on a record, and a person's own to-do (spec 178).
//!
//! The five common types are seeded when a workspace is migrated. Planned,
//! today and overdue are read from the due day against the workspace's today,
//! so a row does not have to be rewritten overnight to change its group.

use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::context::Ctx;
use crate::db::Handle;
use crate::error::{AppError, Result};
use crate::identity::Role;
use crate::registry::{ActionDef, ActionKind};

/// The types every workspace starts with. The name is a dictionary code,
/// said in the reader's language when a screen asks.
const SEEDED: &[(&str, &str, &str, i64)] = &[
    ("call", "activities.type.call", "message-circle", 1),
    ("meeting", "activities.type.meeting", "calendar", 3),
    ("email", "activities.type.email", "inbox", 1),
    ("todo", "activities.type.todo", "list-checks", 0),
    ("upload", "activities.type.upload", "upload", 2),
];

const READ: &str = "record::id(id) AS id, record_table, record_id, \
     type.code AS type_code, type.name AS type_name, type.icon AS icon, \
     summary, note, due_on, record::id(assignee) AS assignee, done, done_at, \
     feedback, version";

/// One activity, as a screen and a caller see it.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Activity {
    pub id: String,
    #[serde(rename = "type")]
    pub type_code: String,
    pub type_name: String,
    pub icon: String,
    pub summary: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    pub due_on: String,
    pub assignee: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub record_table: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub record_id: Option<String>,
    pub state: String,
    pub done: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub done_at: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub feedback: Option<String>,
    pub version: i64,
}

/// What scheduling an activity sends.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Schedule {
    #[serde(rename = "type")]
    pub type_code: String,
    pub summary: String,
    #[serde(default)]
    pub note: Option<String>,
    #[serde(default)]
    pub due_on: Option<String>,
    #[serde(default)]
    pub assignee: Option<String>,
    #[serde(default)]
    pub record_table: Option<String>,
    #[serde(default)]
    pub record_id: Option<String>,
}

/// Marking one done, with the note of what happened.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Done {
    pub id: String,
    pub version: i64,
    #[serde(default)]
    pub feedback: Option<String>,
}

/// Moving the due day.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Reschedule {
    pub id: String,
    pub version: i64,
    pub due_on: String,
}

/// Taking an open activity away.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Cancel {
    pub id: String,
    pub version: i64,
}

/// A row another module already keeps, copied onto this activity so the
/// record's panel can show it. The same id is the same activity. A summary
/// longer than the column keeps the whole text in the note.
#[derive(Debug, Clone)]
pub struct Keep {
    pub id: String,
    pub type_code: String,
    pub summary: String,
    pub note: Option<String>,
    pub due_on: String,
    pub assignee: String,
    pub record_table: String,
    pub record_id: String,
    pub done: bool,
}

/// A type, as stored. `name` is the dictionary code until a screen says it.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ActivityType {
    pub code: String,
    pub name: String,
    pub icon: String,
    pub default_days: i64,
}

struct StoredType {
    id: String,
    default_days: i64,
    default_assignee: Option<String>,
}

/// Write the five common types when they are not there yet.
pub async fn ensure_types(handle: &Handle) -> Result<()> {
    let mut response = handle
        .conn()
        .query("SELECT code FROM activity_type")
        .await
        .map_err(AppError::from)?;
    let rows: Vec<Value> = response.take(0).map_err(AppError::from)?;
    let have: Vec<String> = rows.iter().map(|row| text_at(row, "code")).collect();
    for (code, name, icon, days) in SEEDED {
        if have.iter().any(|found| found == code) {
            continue;
        }
        // IGNORE: another process bringing this workspace forward may write the
        // same type between the look above and this write. Theirs is the type;
        // a duplicate is the same answer as having made it, and not an error.
        // A collision with that writer is waited out, as an apply is.
        crate::db::again_on_conflict_for(crate::db::SCHEMA_RETRY_FOR, || async {
            handle
                .conn()
                .query(
                    "INSERT IGNORE INTO activity_type {
                         id: type::record('activity_type', $id),
                         code: $code, name: $name, icon: $icon, default_days: $days
                     }",
                )
                .bind(("id", (*code).to_string()))
                .bind(("code", (*code).to_string()))
                .bind(("name", (*name).to_string()))
                .bind(("icon", (*icon).to_string()))
                .bind(("days", *days))
                .await
                .and_then(|response| response.check())
                .map(|_| ())
                .map_err(AppError::from)
        })
        .await?;
    }
    Ok(())
}

/// The types this workspace has, the seeded ones first in code order.
pub async fn types(handle: &Handle) -> Result<Vec<ActivityType>> {
    let mut response = handle
        .conn()
        .query("SELECT code, name, icon, default_days FROM activity_type")
        .await
        .map_err(AppError::from)?;
    let rows: Vec<Value> = response.take(0).map_err(AppError::from)?;
    let mut found: Vec<ActivityType> = rows
        .iter()
        .map(|row| ActivityType {
            code: text_at(row, "code"),
            name: text_at(row, "name"),
            icon: text_at(row, "icon"),
            default_days: number_at(row, "default_days"),
        })
        .collect();
    found.sort_by(|one, other| one.code.cmp(&other.code));
    Ok(found)
}

/// Schedule an activity. A record is named by its kind and its id, both, or
/// neither (a personal to-do). The assignee is the one sent, else the type's
/// default, else the person asking when that person is an account here.
pub async fn schedule(ctx: &Ctx, input: Schedule) -> Result<Activity> {
    let kind = stored_type(ctx.handle(), &input.type_code).await?;
    let summary = required_text(&input.summary, 200, "summary", "activities.summary_needed")?;
    let note = optional_text(input.note, 4000, "note", "activities.note_too_long")?;
    let (record_table, record_id) = record_of(input.record_table, input.record_id)?;
    let due_on = match crate::wire::tidy(input.due_on) {
        Some(day) => a_day(&day)?,
        None => plus_days(ctx.today().date, kind.default_days)?,
    };
    let assignee = assignee_of(ctx, input.assignee, kind.default_assignee).await?;
    let id = crate::ids::new_id();
    ctx.handle()
        .conn()
        .query(
            "CREATE type::record('activity', $id) SET
                 record_table = $table, record_id = $record,
                 type = type::record('activity_type', $type),
                 summary = $summary, note = $note, due_on = $due,
                 assignee = type::record('app_user', $assignee),
                 done = false, version = 1",
        )
        .bind(("id", id.clone()))
        .bind(("table", record_table))
        .bind(("record", record_id))
        .bind(("type", kind.id))
        .bind(("summary", summary))
        .bind(("note", note))
        .bind(("due", due_on))
        .bind(("assignee", assignee))
        .await
        .and_then(|response| response.check())
        .map_err(AppError::from)?;
    get(ctx, &id).await
}

/// One activity. Missing is `activities.no_such`.
pub async fn get(ctx: &Ctx, id: &str) -> Result<Activity> {
    found(ctx, id)
        .await?
        .ok_or_else(|| AppError::not_found("activities.no_such"))
}

/// Mark it done and keep what was said about it. A second time is refused.
pub async fn done(ctx: &Ctx, input: Done) -> Result<Activity> {
    let current = open_for(ctx, &input.id, input.version).await?;
    ctx.remember(&current);
    let feedback = optional_text(
        input.feedback,
        2000,
        "feedback",
        "activities.feedback_too_long",
    )?;
    ctx.handle()
        .conn()
        .query(
            "LET $done = (UPDATE type::record('activity', $id) SET
                 done = true, done_at = $done_at, feedback = $feedback,
                 version = version + 1
             WHERE version = $version RETURN VALUE id);
             IF array::len($done) = 0 { THROW '{\"code\":\"activities.stale\",\"field\":\"version\"}' };",
        )
        .bind(("id", input.id.clone()))
        .bind(("done_at", ctx.now()))
        .bind(("feedback", feedback))
        .bind(("version", input.version))
        .await
        .and_then(|response| response.check())
        .map_err(AppError::from)?;
    wrote(ctx, &input.id, input.version).await
}

/// Move the due day of an activity that is still open.
pub async fn reschedule(ctx: &Ctx, input: Reschedule) -> Result<Activity> {
    let current = open_for(ctx, &input.id, input.version).await?;
    ctx.remember(&current);
    let due_on = a_day(&input.due_on)?;
    ctx.handle()
        .conn()
        .query(
            "LET $done = (UPDATE type::record('activity', $id) SET
                 due_on = $due, version = version + 1
             WHERE version = $version RETURN VALUE id);
             IF array::len($done) = 0 { THROW '{\"code\":\"activities.stale\",\"field\":\"version\"}' };",
        )
        .bind(("id", input.id.clone()))
        .bind(("due", due_on))
        .bind(("version", input.version))
        .await
        .and_then(|response| response.check())
        .map_err(AppError::from)?;
    wrote(ctx, &input.id, input.version).await
}

/// Remove an activity that is still open. A finished one stays.
pub async fn cancel(ctx: &Ctx, input: Cancel) -> Result<Activity> {
    let current = open_for(ctx, &input.id, input.version).await?;
    // The version sits in the delete. A reschedule that lands after the read
    // above moves the version, and this then matches nothing.
    ctx.handle()
        .conn()
        .query(
            "LET $gone = (DELETE type::record('activity', $id)
                 WHERE done = false AND version = $version
                 RETURN BEFORE);
             IF array::len($gone) = 0 { THROW '{\"code\":\"activities.stale\",\"field\":\"version\"}' };",
        )
        .bind(("id", input.id))
        .bind(("version", input.version))
        .await
        .and_then(|response| response.check())
        .map_err(AppError::from)?;
    Ok(current)
}

/// Open activities for the person asking, split by the day they are due.
/// A finished one is not in any group. The answer has no `rows` key: the
/// screen binds each group on its own.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Groups {
    pub overdue: Vec<Activity>,
    pub today: Vec<Activity>,
    pub planned: Vec<Activity>,
}

/// A to-do the person asking keeps for themselves. It names no record, and
/// it is assigned to them. The caller cannot name somebody else.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct AddMine {
    #[serde(rename = "type")]
    pub type_code: String,
    pub summary: String,
    #[serde(default)]
    pub note: Option<String>,
    #[serde(default)]
    pub due_on: Option<String>,
}

/// What is still open for this person, overdue then today then planned.
pub async fn mine(ctx: &Ctx) -> Result<Groups> {
    let mut response = ctx
        .handle()
        .conn()
        .query(format!(
            "SELECT {READ} FROM activity
             WHERE record::id(assignee) = $user AND done = false
             ORDER BY due_on
             LIMIT 200"
        ))
        .bind(("user", ctx.principal().user.clone()))
        .await
        .map_err(AppError::from)?;
    let rows: Vec<Value> = response.take(0).map_err(AppError::from)?;
    let mut groups = Groups {
        overdue: Vec::new(),
        today: Vec::new(),
        planned: Vec::new(),
    };
    for row in &rows {
        if row.get("id").and_then(Value::as_str).is_none() && text_at(row, "summary").is_empty() {
            continue;
        }
        let activity = activity_from(ctx, row);
        match activity.state.as_str() {
            "overdue" => groups.overdue.push(activity),
            "today" => groups.today.push(activity),
            _ => groups.planned.push(activity),
        }
    }
    Ok(groups)
}

/// One activity this person may look at. Staff see only their own.
pub async fn one(ctx: &Ctx, id: &str) -> Result<Activity> {
    let current = get(ctx, id).await?;
    may_touch(ctx, &current.assignee)?;
    Ok(current)
}

/// A personal to-do: no record, and assigned to the person asking.
pub async fn add_mine(ctx: &Ctx, input: AddMine) -> Result<Activity> {
    if !person_exists(ctx.handle(), &ctx.principal().user).await? {
        return Err(AppError::new("activities.assignee_needed").on_field("assignee"));
    }
    schedule(
        ctx,
        Schedule {
            type_code: input.type_code,
            summary: input.summary,
            note: input.note,
            due_on: input.due_on,
            assignee: Some(ctx.principal().user.clone()),
            record_table: None,
            record_id: None,
        },
    )
    .await
}

/// How many activities are still open for the person asking. The shell's
/// badge and the first screen's number. The machine that runs a job is not
/// a person, so it has none.
pub async fn open_count(ctx: &Ctx) -> Result<usize> {
    let user = ctx.principal().user.clone();
    if user.is_empty() || user == "system" {
        return Ok(0);
    }
    let mut response = ctx
        .handle()
        .conn()
        .query(
            "RETURN count(SELECT id FROM activity
             WHERE record::id(assignee) = $user AND done = false)",
        )
        .bind(("user", user))
        .await
        .map_err(AppError::from)?;
    let n: Option<usize> = response.take(0).map_err(AppError::from)?;
    Ok(n.unwrap_or(0))
}

/// A plan as the list shows it.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PlanRow {
    pub id: String,
    pub name: String,
    pub version: i64,
}

/// One step of a plan.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PlanLine {
    pub id: String,
    #[serde(rename = "type")]
    pub type_code: String,
    pub type_name: String,
    pub offset_days: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub summary: Option<String>,
    pub position: i64,
}

/// A plan and its steps, in the order they are launched.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Plan {
    pub id: String,
    pub name: String,
    pub version: i64,
    pub lines: Vec<PlanLine>,
}

/// Naming a plan.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct AddPlan {
    pub name: String,
}

/// One step on a plan. `offset_days` arrives as text from a form and as a
/// number from a caller; both are a whole number of days.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct AddLine {
    pub id: String,
    #[serde(rename = "type")]
    pub type_code: String,
    #[serde(default)]
    pub offset_days: Value,
    #[serde(default)]
    pub summary: Option<String>,
}

/// Launching every step of a plan on one record. The record does not have
/// to exist yet: the activities remember it by kind and id.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Launch {
    pub id: String,
    pub record_table: String,
    pub record_id: String,
}

/// What a launch made. The record is echoed so a form can see what it sent.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Launched {
    pub record_table: String,
    pub record_id: String,
    pub count: i64,
}

/// The plans this workspace has, by name.
pub async fn plans(ctx: &Ctx) -> Result<Vec<PlanRow>> {
    let mut response = ctx
        .handle()
        .conn()
        .query(
            "SELECT record::id(id) AS id, name, version FROM activity_plan
             ORDER BY name LIMIT 200",
        )
        .await
        .map_err(AppError::from)?;
    let rows: Vec<Value> = response.take(0).map_err(AppError::from)?;
    Ok(rows
        .iter()
        .filter(|row| !text_at(row, "id").is_empty())
        .map(|row| PlanRow {
            id: text_at(row, "id"),
            name: text_at(row, "name"),
            version: number_at(row, "version"),
        })
        .collect())
}

/// One plan and its steps. Missing is `activities.no_such_plan`.
pub async fn plan(ctx: &Ctx, id: &str) -> Result<Plan> {
    let mut response = ctx
        .handle()
        .conn()
        .query("SELECT record::id(id) AS id, name, version FROM type::record('activity_plan', $id)")
        .bind(("id", id.to_string()))
        .await
        .map_err(AppError::from)?;
    let rows: Vec<Value> = response.take(0).map_err(AppError::from)?;
    let Some(row) = rows
        .into_iter()
        .next()
        .filter(|row| !text_at(row, "id").is_empty())
    else {
        return Err(AppError::not_found("activities.no_such_plan"));
    };
    Ok(Plan {
        id: text_at(&row, "id"),
        name: text_at(&row, "name"),
        version: number_at(&row, "version"),
        lines: lines_of(ctx, id).await?,
    })
}

/// Name a plan. It starts with no steps.
pub async fn add_plan(ctx: &Ctx, input: AddPlan) -> Result<Plan> {
    let name = plan_name(&input.name)?;
    let id = crate::ids::new_id();
    ctx.handle()
        .conn()
        .query("CREATE type::record('activity_plan', $id) SET name = $name, version = 1")
        .bind(("id", id.clone()))
        .bind(("name", name))
        .await
        .and_then(|response| response.check())
        .map_err(AppError::from)?;
    plan(ctx, &id).await
}

/// Add a step. The offset is days after the launch, and may be negative.
pub async fn add_line(ctx: &Ctx, input: AddLine) -> Result<PlanLine> {
    plan(ctx, &input.id).await?;
    let kind = stored_type(ctx.handle(), &input.type_code).await?;
    let offset = offset_of(&input.offset_days)?;
    let summary = optional_text(input.summary, 200, "summary", "activities.summary_too_long")?;
    let position = next_position(ctx, &input.id).await?;
    let id = crate::ids::new_id();
    ctx.handle()
        .conn()
        .query(
            "CREATE type::record('activity_plan_line', $id) SET
                 plan = type::record('activity_plan', $plan),
                 type = type::record('activity_type', $type),
                 offset_days = $offset, summary = $summary, position = $position",
        )
        .bind(("id", id.clone()))
        .bind(("plan", input.id))
        .bind(("type", kind.id))
        .bind(("offset", offset))
        .bind(("summary", summary.clone()))
        .bind(("position", position))
        .await
        .and_then(|response| response.check())
        .map_err(AppError::from)?;
    Ok(PlanLine {
        id,
        type_code: input.type_code.trim().to_string(),
        type_name: String::new(),
        offset_days: offset,
        summary,
        position,
    })
}

/// Launch every step on one record, as ordinary activities assigned to the
/// person asking. An empty plan launches nothing. The steps are one
/// transaction: a later step the database refuses leaves none of them.
pub async fn launch(ctx: &Ctx, input: Launch) -> Result<Launched> {
    let found = plan(ctx, &input.id).await?;
    if found.lines.is_empty() {
        return Err(AppError::new("activities.plan_empty"));
    }
    let (table, record) = record_of(Some(input.record_table), Some(input.record_id))?;
    let (Some(table), Some(record)) = (table, record) else {
        return Err(AppError::new("activities.record_half").on_field("record"));
    };
    if !person_exists(ctx.handle(), &ctx.principal().user).await? {
        return Err(AppError::new("activities.assignee_needed").on_field("assignee"));
    }
    let mut steps = Vec::with_capacity(found.lines.len());
    for line in &found.lines {
        let kind = stored_type(ctx.handle(), &line.type_code).await?;
        let summary = line.summary.clone().unwrap_or_else(|| found.name.clone());
        let summary = required_text(&summary, 200, "summary", "activities.summary_needed")?;
        let due = plus_days(ctx.today().date, line.offset_days)?;
        steps.push(serde_json::json!({
            "id": crate::ids::new_id(),
            "type_id": kind.id,
            "summary": summary,
            "due": due,
        }));
    }
    ctx.handle()
        .guarded(
            "FOR $row IN $rows {
                 CREATE type::record('activity', $row.id) SET
                     record_table = $table, record_id = $record,
                     type = type::record('activity_type', $row.type_id),
                     summary = $row.summary, note = NONE, due_on = $row.due,
                     assignee = type::record('app_user', $assignee),
                     done = false, version = 1;
             };",
        )
        .bind("rows", &steps)
        .bind("table", &table)
        .bind("record", &record)
        .bind("assignee", &ctx.principal().user)
        .run()
        .await?;
    Ok(Launched {
        record_table: table,
        record_id: record,
        count: found.lines.len() as i64,
    })
}

/// Activities on one record. An unknown field is ignored: a screen also
/// sends the period and a page size. Nothing on the record is an empty list,
/// including a record that does not exist, so opening the screen never fails
/// for want of an activity. Staff see only the rows assigned to them: the
/// note on somebody else's row stays with that person. A company-tagged
/// record the caller is not in answers nothing, the same wall as the record
/// itself (spec 189). Tagging the activity row is a separate decision.
pub async fn of(ctx: &Ctx, input: &Value) -> Result<Vec<Activity>> {
    let table = input
        .get("table")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim();
    let id = input.get("id").and_then(Value::as_str).unwrap_or("").trim();
    if table.is_empty() || id.is_empty() {
        return Ok(Vec::new());
    }
    if parent_hidden(ctx, table, id).await? {
        return Ok(Vec::new());
    }
    let mut response = ctx
        .handle()
        .conn()
        .query(format!(
            "SELECT {READ} FROM activity
             WHERE record_table = $table AND record_id = $id
             ORDER BY done, due_on
             LIMIT 200"
        ))
        .bind(("table", table.to_string()))
        .bind(("id", id.to_string()))
        .await
        .map_err(AppError::from)?;
    let rows: Vec<Value> = response.take(0).map_err(AppError::from)?;
    let staff = ctx.principal().role == Role::Staff;
    let user = ctx.principal().user.as_str();
    Ok(rows
        .iter()
        .filter(|row| {
            row.get("id").and_then(Value::as_str).is_some() || !text_at(row, "summary").is_empty()
        })
        .map(|row| activity_from(ctx, row))
        .filter(|activity| !staff || activity.assignee == user)
        .collect())
}

/// Whether this record is a company document the caller may not read.
/// A record that is not there is not hidden: an activity may name one that
/// does not exist yet. A table this database has no company column for is
/// not hidden either.
async fn parent_hidden(ctx: &Ctx, table: &str, id: &str) -> Result<bool> {
    if ctx.sees_every_company() || !crate::company::TAGGED.contains(&table) {
        return Ok(false);
    }
    let mut response = match ctx
        .handle()
        .conn()
        .query(
            "SELECT VALUE record::id(company ?? type::record('company', 'the'))
             FROM ONLY type::record($table, $id)",
        )
        .bind(("table", table.to_string()))
        .bind(("id", id.to_string()))
        .await
    {
        Ok(response) => response,
        // No such table in this workspace: there is no company to refuse.
        Err(err) if missing_table(&err.to_string()) => return Ok(false),
        Err(err) => return Err(AppError::from(err)),
    };
    let company: Option<String> = match response.take(0) {
        Ok(company) => company,
        Err(err) if missing_table(&err.to_string()) => return Ok(false),
        Err(err) => return Err(AppError::from(err)),
    };
    let Some(company) = company.filter(|company| !company.is_empty()) else {
        return Ok(false);
    };
    Ok(!ctx.companies().contains(&company))
}

pub(crate) fn missing_table(text: &str) -> bool {
    let text = text.to_ascii_lowercase();
    text.contains("does not exist")
        || text.contains("doesn't exist")
        || (text.contains("table") && text.contains("not found"))
}

/// Copy one row onto the platform activity. `Ok(false)` leaves it where it
/// was: there is no such type, or nobody in this workspace to assign it to.
/// The person who happened to open the screen is not that assignee.
/// A second copy of the same id writes again only when something changed.
pub async fn keep(ctx: &Ctx, row: Keep) -> Result<bool> {
    let id = match record_id_of(&row.id) {
        Ok(id) => id,
        Err(_) => return Ok(false),
    };
    let table = match kind_of(&row.record_table) {
        Ok(table) => table,
        Err(_) => return Ok(false),
    };
    let record = match record_id_of(&row.record_id) {
        Ok(record) => record,
        Err(_) => return Ok(false),
    };
    let assignee = match record_id_of(&row.assignee) {
        Ok(assignee) => assignee,
        Err(_) => return Ok(false),
    };
    if !person_exists(ctx.handle(), &assignee).await? {
        return Ok(false);
    }
    let kind = match stored_type(ctx.handle(), &row.type_code).await {
        Ok(kind) => kind,
        Err(err) if err.code == "activities.not_a_type" => return Ok(false),
        Err(err) => return Err(err),
    };
    let due = match a_day(&row.due_on) {
        Ok(due) => due,
        Err(_) => return Ok(false),
    };
    let full = row.summary.trim();
    if full.is_empty() {
        return Ok(false);
    }
    let summary: String = full.chars().take(200).collect();
    let note = match crate::wire::tidy(row.note) {
        Some(text) => Some(text.chars().take(4000).collect()),
        None if full.chars().count() > 200 => Some(full.chars().take(4000).collect()),
        None => None,
    };
    if let Some(current) = found(ctx, &id).await?
        && current.summary == summary
        && current.note == note
        && current.due_on == due
        && current.assignee == assignee
        && current.record_table.as_deref() == Some(table.as_str())
        && current.record_id.as_deref() == Some(record.as_str())
        && current.type_code == kind.id
        && current.done == row.done
    {
        return Ok(true);
    }
    if found(ctx, &id).await?.is_some() {
        ctx.handle()
            .conn()
            .query(
                "UPDATE type::record('activity', $id) SET
                     record_table = $table, record_id = $record,
                     type = type::record('activity_type', $type),
                     summary = $summary, note = $note, due_on = $due,
                     assignee = type::record('app_user', $assignee),
                     done = $done,
                     done_at = IF $done THEN (done_at ?? time::now()) ELSE NONE END,
                     version = version + 1",
            )
            .bind(("id", id))
            .bind(("table", table))
            .bind(("record", record))
            .bind(("type", kind.id.clone()))
            .bind(("summary", summary))
            .bind(("note", note))
            .bind(("due", due))
            .bind(("assignee", assignee))
            .bind(("done", row.done))
            .await
            .and_then(|response| response.check())
            .map_err(AppError::from)?;
    } else {
        ctx.handle()
            .conn()
            .query(
                "CREATE type::record('activity', $id) SET
                     record_table = $table, record_id = $record,
                     type = type::record('activity_type', $type),
                     summary = $summary, note = $note, due_on = $due,
                     assignee = type::record('app_user', $assignee),
                     done = $done,
                     done_at = IF $done THEN time::now() ELSE NONE END,
                     version = 1",
            )
            .bind(("id", id))
            .bind(("table", table))
            .bind(("record", record))
            .bind(("type", kind.id))
            .bind(("summary", summary))
            .bind(("note", note))
            .bind(("due", due))
            .bind(("assignee", assignee))
            .bind(("done", row.done))
            .await
            .and_then(|response| response.check())
            .map_err(AppError::from)?;
    }
    Ok(true)
}

fn definitions_inner() -> Vec<ActionDef> {
    vec![
        ActionDef {
            name: "activities.schedule",
            permission: "activities.write",
            kind: ActionKind::Write,
            confirm: false,
            script_safe: false,
            summary: "Schedule an activity on a record, or a to-do with no record",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let asked: Schedule = crate::wire::read(input)?;
                    out(&schedule(&ctx, asked).await?)
                })
            },
        },
        ActionDef {
            name: "activities.done",
            permission: "activities.own",
            kind: ActionKind::Write,
            confirm: false,
            script_safe: false,
            summary: "Mark an activity done and keep what was said about it",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let asked: Done = crate::wire::read(input)?;
                    out(&done(&ctx, asked).await?)
                })
            },
        },
        ActionDef {
            name: "activities.reschedule",
            permission: "activities.own",
            kind: ActionKind::Write,
            confirm: false,
            script_safe: false,
            summary: "Move an open activity to another day",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let asked: Reschedule = crate::wire::read(input)?;
                    out(&reschedule(&ctx, asked).await?)
                })
            },
        },
        ActionDef {
            name: "activities.cancel",
            permission: "activities.own",
            kind: ActionKind::Write,
            confirm: false,
            script_safe: false,
            summary: "Cancel an activity that is still open",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let asked: Cancel = crate::wire::read(input)?;
                    out(&cancel(&ctx, asked).await?)
                })
            },
        },
        ActionDef {
            name: "activities.mine",
            permission: "activities.read",
            kind: ActionKind::Read,
            confirm: false,
            script_safe: false,
            summary: "Open activities for the person asking, grouped by when they are due",
            personal: &[],
            handler: |ctx, _input| Box::pin(async move { out(&mine(&ctx).await?) }),
        },
        ActionDef {
            name: "activities.one",
            permission: "activities.read",
            kind: ActionKind::Read,
            confirm: false,
            script_safe: false,
            summary: "One activity, when this person may see it",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let id = input.get("id").and_then(Value::as_str).unwrap_or("");
                    if id.is_empty() {
                        return Err(AppError::not_found("activities.no_such"));
                    }
                    out(&one(&ctx, id).await?)
                })
            },
        },
        ActionDef {
            name: "activities.add_mine",
            permission: "activities.own",
            kind: ActionKind::Write,
            confirm: false,
            script_safe: false,
            summary: "Add a to-do for the person asking, with no record",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let asked: AddMine = crate::wire::read(input)?;
                    out(&add_mine(&ctx, asked).await?)
                })
            },
        },
        ActionDef {
            name: "activities.plans",
            permission: "activities.read",
            kind: ActionKind::Read,
            confirm: false,
            script_safe: false,
            summary: "The activity plans this workspace has",
            personal: &[],
            handler: |ctx, _input| Box::pin(async move { out(&plans(&ctx).await?) }),
        },
        ActionDef {
            name: "activities.plan",
            permission: "activities.read",
            kind: ActionKind::Read,
            confirm: false,
            script_safe: false,
            summary: "One activity plan and its steps",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let id = input.get("id").and_then(Value::as_str).unwrap_or("");
                    if id.is_empty() {
                        return Err(AppError::not_found("activities.no_such_plan"));
                    }
                    out(&plan(&ctx, id).await?)
                })
            },
        },
        ActionDef {
            name: "activities.add_plan",
            permission: "activities.write",
            kind: ActionKind::Write,
            confirm: false,
            script_safe: false,
            summary: "Name an activity plan",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let asked: AddPlan = crate::wire::read(input)?;
                    out(&add_plan(&ctx, asked).await?)
                })
            },
        },
        ActionDef {
            name: "activities.add_line",
            permission: "activities.write",
            kind: ActionKind::Write,
            confirm: false,
            script_safe: false,
            summary: "Add a step to an activity plan",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let asked: AddLine = crate::wire::read(input)?;
                    out(&add_line(&ctx, asked).await?)
                })
            },
        },
        ActionDef {
            name: "activities.launch",
            permission: "activities.write",
            kind: ActionKind::Write,
            confirm: false,
            script_safe: false,
            summary: "Launch an activity plan on one record",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let asked: Launch = crate::wire::read(input)?;
                    out(&launch(&ctx, asked).await?)
                })
            },
        },
        ActionDef {
            name: "activities.of",
            permission: "activities.read",
            kind: ActionKind::Read,
            confirm: false,
            script_safe: false,
            summary: "Activities on one record",
            personal: &[],
            handler: |ctx, input| Box::pin(async move { out(&of(&ctx, &input).await?) }),
        },
    ]
}

/// The actions a workspace can call.
pub fn definitions() -> Vec<ActionDef> {
    definitions_inner()
}

/// What a write of an activity is about, so a rule can see the record.
pub const SUBJECTS: &[crate::registry::SubjectDef] = &[
    crate::registry::SubjectDef {
        action: "activities.schedule",
        kind: "activity",
        id: "id",
    },
    crate::registry::SubjectDef {
        action: "activities.reschedule",
        kind: "activity",
        id: "id",
    },
    crate::registry::SubjectDef {
        action: "activities.done",
        kind: "activity",
        id: "id",
    },
];

async fn open_for(ctx: &Ctx, id: &str, version: i64) -> Result<Activity> {
    let current = get(ctx, id).await?;
    if current.done {
        return Err(AppError::new("activities.already_done"));
    }
    if current.version != version {
        return Err(AppError::conflict("activities.stale").on_field("version"));
    }
    may_touch(ctx, &current.assignee)?;
    Ok(current)
}

/// Staff may finish, move or cancel only what is assigned to them. The
/// action is `.own`, which they can call; whose row it is is decided here.
fn may_touch(ctx: &Ctx, assignee: &str) -> Result<()> {
    if ctx.principal().role == Role::Staff && ctx.principal().user != assignee {
        Err(AppError::forbidden("activities.not_yours"))
    } else {
        Ok(())
    }
}

async fn wrote(ctx: &Ctx, id: &str, expected: i64) -> Result<Activity> {
    let current = get(ctx, id).await?;
    if current.version == expected {
        return Err(AppError::conflict("activities.stale").on_field("version"));
    }
    Ok(current)
}

pub(crate) async fn found(ctx: &Ctx, id: &str) -> Result<Option<Activity>> {
    let mut response = ctx
        .handle()
        .conn()
        .query(format!("SELECT {READ} FROM type::record('activity', $id)"))
        .bind(("id", id.to_string()))
        .await
        .map_err(AppError::from)?;
    let rows: Vec<Value> = response.take(0).map_err(AppError::from)?;
    let Some(row) = rows.into_iter().next() else {
        return Ok(None);
    };
    if row.get("id").and_then(Value::as_str).is_none() && text_at(&row, "summary").is_empty() {
        return Ok(None);
    }
    Ok(Some(activity_from(ctx, &row)))
}

fn activity_from(ctx: &Ctx, row: &Value) -> Activity {
    let done = flag_at(row, "done");
    let due_on = text_at(row, "due_on");
    let today = ctx.today().date.format("%Y-%m-%d").to_string();
    let stored_name = text_at(row, "type_name");
    Activity {
        id: text_at(row, "id"),
        type_code: text_at(row, "type_code"),
        type_name: said(ctx.language(), &stored_name),
        icon: text_at(row, "icon"),
        summary: text_at(row, "summary"),
        note: optional_at(row, "note"),
        due_on,
        assignee: text_at(row, "assignee"),
        record_table: optional_at(row, "record_table"),
        record_id: optional_at(row, "record_id"),
        state: state_of(done, &text_at(row, "due_on"), &today),
        done,
        done_at: when_at(row, "done_at"),
        feedback: optional_at(row, "feedback"),
        version: number_at(row, "version"),
    }
}

fn state_of(done: bool, due: &str, today: &str) -> String {
    if done {
        "done".into()
    } else if due < today {
        "overdue".into()
    } else if due == today {
        "today".into()
    } else {
        "planned".into()
    }
}

fn said(language: &str, stored: &str) -> String {
    if stored.starts_with("activities.type.") {
        crate::i18n::say(language, stored, &[])
    } else {
        stored.to_string()
    }
}

async fn stored_type(handle: &Handle, code: &str) -> Result<StoredType> {
    let code = code.trim();
    let mut response = handle
        .conn()
        .query(
            "SELECT record::id(id) AS id, default_days, default_assignee
             FROM activity_type WHERE code = $code LIMIT 1",
        )
        .bind(("code", code.to_string()))
        .await
        .map_err(AppError::from)?;
    let rows: Vec<Value> = response.take(0).map_err(AppError::from)?;
    let Some(row) = rows.into_iter().next() else {
        return Err(AppError::new("activities.not_a_type").on_field("type"));
    };
    if text_at(&row, "id").is_empty() {
        return Err(AppError::new("activities.not_a_type").on_field("type"));
    }
    Ok(StoredType {
        id: text_at(&row, "id"),
        default_days: number_at(&row, "default_days"),
        default_assignee: record_id_at(&row, "default_assignee"),
    })
}

async fn assignee_of(
    ctx: &Ctx,
    sent: Option<String>,
    default_assignee: Option<String>,
) -> Result<String> {
    let chosen = crate::wire::tidy(sent).or(default_assignee);
    let id = match chosen {
        Some(id) => id,
        None if person_exists(ctx.handle(), &ctx.principal().user).await? => {
            ctx.principal().user.clone()
        }
        None => return Err(AppError::new("activities.assignee_needed").on_field("assignee")),
    };
    if !person_exists(ctx.handle(), &id).await? {
        return Err(AppError::new("activities.no_such_person").on_field("assignee"));
    }
    Ok(id)
}

async fn person_exists(handle: &Handle, id: &str) -> Result<bool> {
    if id.is_empty() || id == "system" {
        return Ok(false);
    }
    let mut response = handle
        .conn()
        .query("RETURN record::exists(type::record('app_user', $id))")
        .bind(("id", id.to_string()))
        .await
        .map_err(AppError::from)?;
    let exists: Option<bool> = response.take(0).map_err(AppError::from)?;
    Ok(exists == Some(true))
}

fn record_of(
    table: Option<String>,
    id: Option<String>,
) -> Result<(Option<String>, Option<String>)> {
    let table = crate::wire::tidy(table);
    let id = crate::wire::tidy(id);
    match (table, id) {
        (None, None) => Ok((None, None)),
        (Some(table), Some(id)) => Ok((Some(kind_of(&table)?), Some(record_id_of(&id)?))),
        _ => Err(AppError::new("activities.record_half").on_field("record")),
    }
}

fn kind_of(raw: &str) -> Result<String> {
    let kind = raw.trim();
    let ok = (1..=61).contains(&kind.len())
        && kind
            .chars()
            .next()
            .is_some_and(|ch| ch.is_ascii_lowercase())
        && kind
            .chars()
            .all(|ch| ch.is_ascii_lowercase() || ch.is_ascii_digit() || ch == '_' || ch == '.');
    if ok {
        Ok(kind.to_string())
    } else {
        Err(AppError::new("activities.not_a_record").on_field("recordTable"))
    }
}

fn record_id_of(raw: &str) -> Result<String> {
    let record = raw.trim();
    let ok = (1..=80).contains(&record.chars().count())
        && record.chars().all(|ch| {
            ch.is_ascii_alphanumeric() || ch == '_' || ch == '-' || ch == ':' || ch == '.'
        });
    if ok {
        Ok(record.to_string())
    } else {
        Err(AppError::new("activities.not_a_record").on_field("recordId"))
    }
}

fn a_day(raw: &str) -> Result<String> {
    let raw = raw.trim();
    NaiveDate::parse_from_str(raw, "%Y-%m-%d")
        .map(|day| day.format("%Y-%m-%d").to_string())
        .map_err(|_| AppError::new("activities.not_a_day").on_field("dueOn"))
}

fn plus_days(day: NaiveDate, days: i64) -> Result<String> {
    day.checked_add_signed(chrono::TimeDelta::days(days))
        .map(|next| next.format("%Y-%m-%d").to_string())
        .ok_or_else(|| AppError::new("activities.not_a_day").on_field("dueOn"))
}

fn required_text(raw: &str, limit: usize, field: &str, empty: &str) -> Result<String> {
    let text = crate::wire::tidy(Some(raw.to_string())).unwrap_or_default();
    if text.is_empty() {
        return Err(AppError::new(empty).on_field(field));
    }
    if text.chars().count() > limit {
        let code = if field == "summary" {
            "activities.summary_too_long"
        } else {
            empty
        };
        return Err(AppError::new(code).on_field(field));
    }
    Ok(text)
}

fn optional_text(
    raw: Option<String>,
    limit: usize,
    field: &str,
    too_long: &str,
) -> Result<Option<String>> {
    let Some(text) = crate::wire::tidy(raw) else {
        return Ok(None);
    };
    if text.chars().count() > limit {
        return Err(AppError::new(too_long).on_field(field));
    }
    Ok(Some(text))
}

fn text_at(row: &Value, key: &str) -> String {
    match row.get(key) {
        Some(Value::String(text)) => text.clone(),
        Some(other) => other.as_str().unwrap_or("").to_string(),
        None => String::new(),
    }
}

fn optional_at(row: &Value, key: &str) -> Option<String> {
    match row.get(key) {
        Some(Value::String(text)) if !text.is_empty() => Some(text.clone()),
        Some(Value::Null) | None => None,
        Some(other) => other
            .as_str()
            .map(str::to_string)
            .filter(|text| !text.is_empty()),
    }
}

fn number_at(row: &Value, key: &str) -> i64 {
    row.get(key).and_then(Value::as_i64).unwrap_or(0)
}

fn flag_at(row: &Value, key: &str) -> bool {
    row.get(key).and_then(Value::as_bool).unwrap_or(false)
}

fn when_at(row: &Value, key: &str) -> Option<String> {
    match row.get(key)? {
        Value::Null => None,
        Value::String(text) if !text.is_empty() => Some(text.clone()),
        other => other
            .get("datetime")
            .and_then(Value::as_str)
            .map(str::to_string)
            .or_else(|| other.as_str().map(str::to_string)),
    }
}

fn record_id_at(row: &Value, key: &str) -> Option<String> {
    let value = row.get(key)?;
    let text = match value {
        Value::Null => return None,
        Value::String(text) => text.clone(),
        other => other
            .get("id")
            .or_else(|| other.get("tb"))
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string(),
    };
    let id = text.rsplit(':').next().unwrap_or("").trim();
    if id.is_empty() || id == "NONE" {
        None
    } else {
        Some(id.to_string())
    }
}

async fn lines_of(ctx: &Ctx, plan_id: &str) -> Result<Vec<PlanLine>> {
    let mut response = ctx
        .handle()
        .conn()
        .query(
            "SELECT record::id(id) AS id, type.code AS type_code, type.name AS type_name,
                    offset_days, summary, position
             FROM activity_plan_line
             WHERE plan = type::record('activity_plan', $plan)
             ORDER BY position",
        )
        .bind(("plan", plan_id.to_string()))
        .await
        .map_err(AppError::from)?;
    let rows: Vec<Value> = response.take(0).map_err(AppError::from)?;
    Ok(rows
        .iter()
        .filter(|row| !text_at(row, "id").is_empty())
        .map(|row| PlanLine {
            id: text_at(row, "id"),
            type_code: text_at(row, "type_code"),
            type_name: said(ctx.language(), &text_at(row, "type_name")),
            offset_days: number_at(row, "offset_days"),
            summary: optional_at(row, "summary"),
            position: number_at(row, "position"),
        })
        .collect())
}

async fn next_position(ctx: &Ctx, plan_id: &str) -> Result<i64> {
    let mut response = ctx
        .handle()
        .conn()
        .query(
            "RETURN count(SELECT id FROM activity_plan_line
             WHERE plan = type::record('activity_plan', $plan))",
        )
        .bind(("plan", plan_id.to_string()))
        .await
        .map_err(AppError::from)?;
    let n: Option<usize> = response.take(0).map_err(AppError::from)?;
    Ok(n.unwrap_or(0) as i64)
}

fn plan_name(raw: &str) -> Result<String> {
    let text = crate::wire::tidy(Some(raw.to_string())).unwrap_or_default();
    if text.is_empty() {
        return Err(AppError::new("activities.name_needed").on_field("name"));
    }
    if text.chars().count() > 80 {
        return Err(AppError::new("activities.name_too_long").on_field("name"));
    }
    Ok(text)
}

fn offset_of(value: &Value) -> Result<i64> {
    let parsed = match value {
        Value::Number(number) => number.as_i64(),
        Value::String(text) => text.trim().parse::<i64>().ok(),
        _ => None,
    };
    match parsed {
        Some(days) if (-365..=3650).contains(&days) => Ok(days),
        _ => Err(AppError::new("activities.offset").on_field("offsetDays")),
    }
}

fn out<T: Serialize>(value: &T) -> Result<Value> {
    serde_json::to_value(value).map_err(|_| AppError::internal("action.bad_output"))
}
