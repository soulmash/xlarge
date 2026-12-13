//! Maintenance requests: the work done on an instrument.

use super::plans::plan;
use super::register::{equipment_company, equipment_named};
use super::stages::{seed_stages_for, stage_for, stage_label, stages};
use super::{days_after, touched};
use xlarge_platform::company::{self, READ_IN};
use xlarge_platform::db::Handle;
use xlarge_platform::error::{AppError, Result};
use xlarge_platform::ids;
use xlarge_platform::page::{Cursor, Listing, Page, SortKey, Source};
use xlarge_platform::wire::tidy;

use crate::model::{Moving, NewRequest, Request, RequestChange};

/// A request, with its instrument's code and its assignee's name read through
/// their links (the name is what `employees` publishes).
const REQUEST_FIELDS: &str = "record::id(id) AS id, record::id(company ?? type::record('company', 'the')) AS company, equipment.code AS equipment, title, \
     description, kind, priority ?? 'normal' AS priority, state, \
     IF stage = NONE THEN NONE ELSE record::id(stage) END AS stage, \
     stage.name AS stage_name, '' AS stage_label, duration_minutes, \
     IF assignee = NONE THEN NONE ELSE record::id(assignee) END AS assignee, \
     assignee.name AS assignee_name, \
     IF plan = NONE THEN NONE ELSE record::id(plan) END AS plan, \
     due_on, due_meter, cost, started_on, done_on, created_at, \
     IF team = NONE THEN NONE ELSE record::id(team) END AS team, version";

pub async fn create_request(handle: &Handle, input: NewRequest) -> Result<Request> {
    let company_id = equipment_company(handle, &input.equipment, "equipment").await?;
    company::write_company(handle, Some(&company_id))?;
    seed_stages_for(handle, &company_id).await?;
    let equipment = equipment_named(handle, &input.equipment, "equipment").await?;
    // How soon, in the four words the schema knows; an empty box is normal.
    let priority = match input
        .priority
        .as_deref()
        .map(str::trim)
        .filter(|p| !p.is_empty())
    {
        None => "normal".to_string(),
        Some(p) if ["low", "normal", "high", "urgent"].contains(&p) => p.to_string(),
        Some(p) => {
            return Err(AppError::new("equipment.unknown_priority")
                .with("priority", p)
                .on_field("priority"));
        }
    };
    let id = ids::new_id();
    let team = tidy(input.team);
    let stage = stage_for(handle, "new", &company_id).await?;
    handle
        .guarded(
            "CREATE type::record('maintenance_request', $id) SET
                 company = type::record('company', $company),
                 equipment = type::record('equipment', $equipment),
                 title = $title, description = $description ?? NONE,
                 kind = $kind ?? 'corrective', priority = $priority,
                 stage = IF ($stage ?? NONE) = NONE THEN NONE
                         ELSE type::record('maintenance_stage', $stage) END,
                 assignee = IF ($assignee ?? NONE) = NONE THEN NONE
                            ELSE type::record('employees', $assignee) END,
                 team = IF $set_team THEN type::record('maintenance_team', $team)
                        ELSE (SELECT VALUE team FROM type::record('equipment', $equipment))[0] END",
        )
        .bind("id", &id)
        .bind("company", company_id)
        .bind("equipment", equipment)
        .bind("title", input.title)
        .bind("description", tidy(input.description))
        .bind("priority", priority)
        .bind("kind", tidy(input.kind))
        .bind("stage", stage)
        .bind("assignee", tidy(input.assignee))
        .bind("set_team", team.is_some())
        .bind("team", team.unwrap_or_default())
        .run()
        .await
        .map_err(no_such_employee)?;
    request(handle, &id)
        .await
        .map_err(|_| AppError::internal("equipment.request_not_created"))
}

/// A card that is not this workspace's is a row that is not here, and the
/// database says so as an invalid value on the field; the caller is told
/// which person could not be found.
fn no_such_employee(err: AppError) -> AppError {
    if err.code != "db.invalid_value" {
        return err;
    }
    match err.field.as_deref() {
        Some("assignee") => AppError::new("equipment.no_such_employee").on_field("assignee"),
        Some("team") => AppError::new("equipment.no_such_team").on_field("team"),
        _ => err,
    }
}

pub async fn request(handle: &Handle, id: &str) -> Result<Request> {
    let (open, companies) = company::bound(handle);
    let mut response = handle
        .company_read()
        .conn()
        .query(format!(
            "SELECT {REQUEST_FIELDS} FROM type::record('maintenance_request', $id) WHERE {}",
            READ_IN
        ))
        .bind(("id", id.to_string()))
        .bind(("xl_open", open))
        .bind(("xl_companies", companies))
        .await
        .map_err(AppError::from)?;
    let row: Option<Request> = response.take(0).map_err(AppError::from)?;
    let mut row =
        row.ok_or_else(|| AppError::not_found("equipment.request_not_found").with("id", id))?;
    if let Some(stage) = &row.stage {
        row.stage_label = Some(stage_label(stage, row.stage_name.as_deref()));
    }
    Ok(row)
}

pub async fn update_request(handle: &Handle, change: RequestChange) -> Result<Request> {
    let held = request(handle, &change.id).await?;
    company::write_company(handle, Some(&held.company))?;
    let wrote = touched(
        handle
            .guarded(
                "UPDATE type::record('maintenance_request', $id) SET
                     title = IF $set_title THEN $title ELSE title END,
                     description = IF $set_description THEN $description ?? NONE
                                   ELSE description END,
                     assignee = IF $set_assignee THEN
                         (IF ($assignee ?? NONE) = NONE THEN NONE
                          ELSE type::record('employees', $assignee) END)
                         ELSE assignee END,
                     duration_minutes = IF $set_duration THEN $duration ELSE duration_minutes END,
                     version = version + 1
                 WHERE version = $version
                 RETURN VALUE record::id(id)",
            )
            .bind("id", &change.id)
            .bind("version", change.version)
            .bind("set_title", change.title.is_some())
            .bind("title", change.title.unwrap_or_default())
            .bind("set_description", change.description.is_some())
            .bind("description", tidy(change.description.flatten()))
            .bind("set_assignee", change.assignee.is_some())
            .bind("assignee", tidy(change.assignee.flatten()))
            .bind("set_duration", change.duration_minutes.is_some())
            .bind("duration", change.duration_minutes),
    )
    .await
    .map_err(no_such_employee)?;
    if !wrote {
        return Err(match request(handle, &change.id).await {
            Ok(_) => AppError::new("equipment.stale")
                .with("id", &change.id)
                .on_field("version"),
            Err(err) => err,
        });
    }
    request(handle, &change.id).await
}

/// A request moved on, on the workspace's day.
///
/// The step and its day are one write, guarded by the state the caller saw:
/// somebody who moved it first leaves this one with nothing to move
/// (`equipment.request_moved_on`). Finishing a plan's request counts the plan's
/// next due day from the day the work was done (docs/invariants.md 787), and
/// its next meter mark from the last reading still counted (spec 034).
/// Cancelling does not: a cancelled service is a service not done, and the
/// plan stays due until somebody reschedules it.
pub async fn move_request(handle: &Handle, moving: Moving, today: &str) -> Result<Request> {
    let now = request(handle, &moving.id).await?;
    company::write_company(handle, Some(&now.company))?;
    // A stage says which state the work takes; a state on its own lands on
    // the first stage still in use that stands for it.
    let stage = match tidy(moving.stage.clone()) {
        Some(id) => {
            let stage = stages(handle)
                .await?
                .into_iter()
                .find(|stage| stage.id == id)
                .ok_or_else(|| AppError::not_found("equipment.no_such_stage").on_field("stage"))?;
            if stage.archived {
                return Err(AppError::new("equipment.stage_archived").on_field("stage"));
            }
            Some(stage)
        }
        None => None,
    };
    let to = match (&stage, tidy(moving.state.clone())) {
        (Some(stage), _) => stage.kind.clone(),
        (None, Some(state)) => state,
        (None, None) => {
            return Err(AppError::new("equipment.say_where").on_field("state"));
        }
    };
    let landed = match &stage {
        Some(stage) => Some(stage.id.clone()),
        None => stage_for(handle, &to, &now.company).await?,
    };
    let next_due = match (&now.plan, to.as_str()) {
        (Some(plan_id), "done") => {
            let plan = plan(handle, plan_id).await?;
            Some((plan_id.clone(), days_after(today, plan.interval_days)?))
        }
        _ => None,
    };
    let (plan_id, next) = next_due.unzip();
    let moved = touched(
        handle
            .guarded(
                "LET $moved = (UPDATE type::record('maintenance_request', $id) SET
                     state = $to,
                     stage = IF ($stage ?? NONE) = NONE THEN NONE
                             ELSE type::record('maintenance_stage', $stage) END,
                     started_on = IF $to = 'in_progress' AND started_on = NONE
                                  THEN $today ELSE started_on END,
                     done_on = IF $to = 'done' AND done_on = NONE
                               THEN $today ELSE done_on END,
                     cost = IF $set_cost THEN
                         (IF ($cost ?? NONE) = NONE THEN NONE ELSE type::decimal($cost) END)
                         ELSE cost END,
                     version = version + 1
                 WHERE state = $from
                 RETURN VALUE record::id(id));
                 IF array::len($moved) > 0 AND ($plan ?? NONE) != NONE {
                     LET $p = (SELECT equipment, interval_meter
                               FROM ONLY type::record('maintenance_plan', $plan));
                     LET $last = (SELECT VALUE value FROM equipment_reading
                                            WHERE equipment = $p.equipment
                                                  AND struck_at = NONE ORDER BY value DESC LIMIT 1)[0];
                     UPDATE type::record('maintenance_plan', $plan) SET
                         next_due_on = $next,
                         next_meter_due = IF interval_meter = NONE OR $last = NONE THEN NONE
                                          ELSE $last + interval_meter END,
                         version = version + 1;
                 };
                 RETURN $moved",
            )
            .bind("id", &moving.id)
            .bind("to", &to)
            .bind("stage", landed)
            .bind("from", &now.state)
            .bind("today", today)
            .bind("plan", plan_id)
            .bind("next", next)
            .bind("set_cost", moving.cost.is_some())
            .bind("cost", moving.cost.flatten().map(|c| c.to_string())),
    )
    .await?;
    if !moved {
        return Err(AppError::conflict("equipment.request_moved_on")
            .with("id", &moving.id)
            .on_field("state"));
    }
    request(handle, &moving.id).await
}

pub async fn requests(
    handle: &Handle,
    page: Page,
    include_closed: bool,
) -> Result<Listing<Request>> {
    let mut filter: Vec<&str> = vec![READ_IN];
    if !include_closed {
        filter.push("state IN ['new', 'in_progress']");
    }
    // A picker over this list can be typed into (`docs/module-contract.md`):
    // by what the work is called, or by the instrument's code.
    if page.searched().is_some() {
        filter.push(
            "(fn::fold_key(title) CONTAINS fn::fold_key($query) \
              OR fn::fold_key(equipment.code ?? '') CONTAINS fn::fold_key($query))",
        );
    }
    xlarge_platform::page::read(
        handle,
        Source {
            table: "maintenance_request",
            fields: REQUEST_FIELDS,
            order_by: "created_at",
            sort_key: SortKey::Time,
            newest_first: true,
            filter: &filter,
        },
        &page,
        {
            let mut binds = page.query_binds();
            company::extend_binds(handle, &mut binds);
            binds
        },
        |row: &Request| Cursor::at(row.created_at.to_rfc3339(), row.id.clone()),
    )
    .await
    .map(|mut listing| {
        for row in &mut listing.rows {
            if let Some(stage) = &row.stage {
                row.stage_label = Some(stage_label(stage, row.stage_name.as_deref()));
            }
        }
        listing
    })
}
