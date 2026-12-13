//! Maintenance plans, and the work they raise when they fall due.

use super::register::{equipment_company, equipment_named};
use super::stages::seed_stages_for;
use super::{day, meter_interval, positive, touched};
use xlarge_platform::company::{self, READ_AND, READ_IN};
use xlarge_platform::db::Handle;
use xlarge_platform::error::{AppError, Result};
use xlarge_platform::ids;
use xlarge_platform::page::{Cursor, Listing, Page, SortKey, Source};

use crate::model::{At, NewPlan, Plan, PlanChange, Raised};

const PLAN_FIELDS: &str = "record::id(id) AS id, record::id(company ?? type::record('company', 'the')) AS company, equipment.code AS equipment, title, \
     interval_days, next_due_on, interval_meter, next_meter_due, archived, version";

pub async fn create_plan(handle: &Handle, input: NewPlan) -> Result<Plan> {
    let company_id = equipment_company(handle, &input.equipment, "equipment").await?;
    company::write_company(handle, Some(&company_id))?;
    let equipment = equipment_named(handle, &input.equipment, "equipment").await?;
    let interval = positive(input.interval_days)?;
    let next = day(&input.next_due_on, "nextDueOn")?;
    let interval_meter = meter_interval(input.interval_meter.flatten())?;
    let id = ids::new_id();
    // A meter interval takes its first mark from the last reading still
    // counted, and with none yet it waits for one (docs/invariants.md 785).
    handle
        .guarded(
            "LET $e = type::record('equipment', $equipment);
             LET $every = IF ($interval_meter ?? NONE) = NONE THEN NONE
                          ELSE type::decimal($interval_meter) END;
             LET $last = (SELECT VALUE value FROM equipment_reading
                                    WHERE equipment = $e AND struck_at = NONE ORDER BY value DESC LIMIT 1)[0];
             CREATE type::record('maintenance_plan', $id) SET
                 company = type::record('company', $company), equipment = $e,
                 title = $title, interval_days = $interval, next_due_on = $next,
                 interval_meter = $every,
                 next_meter_due = IF $every = NONE OR $last = NONE THEN NONE
                                  ELSE $last + $every END",
        )
        .bind("interval_meter", interval_meter)
        .bind("id", &id)
        .bind("company", company_id)
        .bind("equipment", equipment)
        .bind("title", input.title)
        .bind("interval", interval)
        .bind("next", next)
        .run()
        .await?;
    plan(handle, &id)
        .await
        .map_err(|_| AppError::internal("equipment.plan_not_created"))
}

pub async fn plan(handle: &Handle, id: &str) -> Result<Plan> {
    let (open, companies) = company::bound(handle);
    let mut response = handle
        .company_read()
        .conn()
        .query(format!(
            "SELECT {PLAN_FIELDS} FROM type::record('maintenance_plan', $id) WHERE {}",
            READ_IN
        ))
        .bind(("id", id.to_string()))
        .bind(("xl_open", open))
        .bind(("xl_companies", companies))
        .await
        .map_err(AppError::from)?;
    let row: Option<Plan> = response.take(0).map_err(AppError::from)?;
    row.ok_or_else(|| AppError::not_found("equipment.plan_not_found").with("id", id))
}

pub async fn update_plan(handle: &Handle, change: PlanChange) -> Result<Plan> {
    let held = plan(handle, &change.id).await?;
    company::write_company(handle, Some(&held.company))?;
    let interval = change.interval_days.map(positive).transpose()?;
    let next = change
        .next_due_on
        .as_deref()
        .map(|text| day(text, "nextDueOn"))
        .transpose()?;
    let interval_meter = change.interval_meter.map(meter_interval).transpose()?;
    let next_meter = change
        .next_meter_due
        .map(|mark| mark.map(|n| n.to_string()));
    // A new meter interval takes its mark from the last reading still counted
    // (none yet: it waits), and a mark said by a person is kept as said.
    let wrote = touched(
        handle
            .guarded(
                "LET $p = (SELECT equipment FROM ONLY type::record('maintenance_plan', $id));
                 LET $last = IF $p = NONE THEN NONE ELSE
                     (SELECT VALUE value FROM equipment_reading
                                WHERE equipment = $p.equipment AND struck_at = NONE ORDER BY value DESC LIMIT 1)[0] END;
                 LET $every = IF ($interval_meter ?? NONE) = NONE THEN NONE
                              ELSE type::decimal($interval_meter) END;
                 UPDATE type::record('maintenance_plan', $id) SET
                     title = IF $set_title THEN $title ELSE title END,
                     interval_days = IF $set_interval THEN $interval ELSE interval_days END,
                     next_due_on = IF $set_next THEN $next ELSE next_due_on END,
                     interval_meter = IF $set_interval_meter THEN $every ELSE interval_meter END,
                     next_meter_due = IF $set_next_meter THEN
                             (IF ($next_meter ?? NONE) = NONE THEN NONE
                              ELSE type::decimal($next_meter) END)
                         ELSE IF $set_interval_meter THEN
                             (IF $every = NONE OR $last = NONE THEN NONE ELSE $last + $every END)
                         ELSE next_meter_due END,
                     version = version + 1
                 WHERE version = $version
                 RETURN VALUE record::id(id)",
            )
            .bind("set_interval_meter", interval_meter.is_some())
            .bind("interval_meter", interval_meter.flatten())
            .bind("set_next_meter", next_meter.is_some())
            .bind("next_meter", next_meter.flatten())
            .bind("id", &change.id)
            .bind("version", change.version)
            .bind("set_title", change.title.is_some())
            .bind("title", change.title.unwrap_or_default())
            .bind("set_interval", interval.is_some())
            .bind("interval", interval.unwrap_or(1))
            .bind("set_next", next.is_some())
            .bind("next", next.unwrap_or_default()),
    )
    .await?;
    if !wrote {
        return Err(plan_stale_or_gone(handle, &change.id).await);
    }
    plan(handle, &change.id).await
}

pub async fn set_plan_archived(handle: &Handle, at: At, archived: bool) -> Result<Plan> {
    let held = plan(handle, &at.id).await?;
    company::write_company(handle, Some(&held.company))?;
    let wrote = touched(
        handle
            .guarded(
                "UPDATE type::record('maintenance_plan', $id)
                     SET archived = $archived, version = version + 1
                     WHERE version = $version
                     RETURN VALUE record::id(id)",
            )
            .bind("id", &at.id)
            .bind("version", at.version)
            .bind("archived", archived),
    )
    .await?;
    if !wrote {
        return Err(plan_stale_or_gone(handle, &at.id).await);
    }
    plan(handle, &at.id).await
}

async fn plan_stale_or_gone(handle: &Handle, id: &str) -> AppError {
    match plan(handle, id).await {
        Ok(_) => AppError::new("equipment.stale")
            .with("id", id)
            .on_field("version"),
        Err(err) => err,
    }
}

pub async fn plans(handle: &Handle, page: Page, include_archived: bool) -> Result<Listing<Plan>> {
    let mut filter: Vec<&'static str> = vec![READ_IN];
    if !include_archived {
        filter.push("archived = false");
    }
    // By its title or the equipment it is for (spec 008).
    if page.searched().is_some() {
        filter.push(
            "fn::fold_key(title) CONTAINS fn::fold_key($query) \
             OR fn::fold_key(equipment.code ?? '') CONTAINS fn::fold_key($query)",
        );
    }
    xlarge_platform::page::read(
        handle,
        Source {
            table: "maintenance_plan",
            fields: PLAN_FIELDS,
            order_by: "next_due_on",
            sort_key: SortKey::Text,
            newest_first: false,
            filter: &filter,
        },
        &page,
        {
            let mut binds = page.query_binds();
            company::extend_binds(handle, &mut binds);
            binds
        },
        |row: &Plan| Cursor::at(row.next_due_on.clone(), row.id.clone()),
    )
    .await
}

/// Raise the work every plan that has come due asks for, once.
///
/// "Due" is the workspace's day (`today`), and every missed day is caught up,
/// because a plan due last week is still due. Each plan is its own guarded
/// write that looks again, inside the transaction, at whether the plan and its
/// instrument are still in use and still due — somebody may have finished the
/// last request, archived the plan or put the instrument away since the plans
/// were listed. The request's key is the plan and the day it was due, so a
/// second run, a second server or a person pressing it too raise nothing more
/// (docs/invariants.md 761).
pub async fn raise_due_requests(handle: &Handle, today: &str) -> Result<Raised> {
    let (open, companies) = company::bound(handle);
    let mut response = handle
        .company_read()
        .conn()
        .query(format!(
            "SELECT VALUE record::id(id) FROM maintenance_plan
             WHERE archived = false AND equipment.archived = false
                   AND (next_due_on <= $today OR interval_meter != NONE) {}",
            READ_AND
        ))
        .bind(("today", today.to_string()))
        .bind(("xl_open", open))
        .bind(("xl_companies", companies))
        .await
        .map_err(AppError::from)?;
    let due: Vec<String> = response.take(0).map_err(AppError::from)?;
    let mut raised = Raised::default();
    for plan_id in due {
        match raise_one(handle, &plan_id, today).await {
            Ok(true) => raised.raised += 1,
            Ok(false) => {}
            Err(err) if err.code == "db.duplicate" => raised.already_raised += 1,
            // One plan that fails is named and left for the next hour. The
            // plans after it are still raised.
            Err(err) => {
                tracing::warn!(
                    plan = %plan_id,
                    code = %err.code,
                    "a due plan was not raised"
                );
                raised.failed.push(plan_id);
            }
        }
    }
    Ok(raised)
}

/// One plan's request for its due day, if — looked at again inside this very
/// write — the plan and its instrument are still in use and the plan is still
/// due. Answers whether it raised one; a request already raised for that day
/// answers `db.duplicate` (the key is the plan and its day).
///
/// A plan due by its meter (spec 034) falls due when the last reading still
/// counted reaches its mark; its request carries the mark, and the day it was
/// raised as its due day. A meter interval with no mark yet takes its first
/// from the last reading and raises nothing that time (invariant 785). A plan
/// with work still open raises nothing, whichever way it fell due: the open
/// request's key (`open_plan`) refuses a second one if two runs race.
pub async fn raise_one(handle: &Handle, plan_id: &str, today: &str) -> Result<bool> {
    let parent = plan(handle, plan_id).await?;
    let company_id = company::write_company(handle, Some(&parent.company))?;
    seed_stages_for(handle, &company_id).await?;
    let mut committed = handle
        .guarded(
            "LET $p = (SELECT equipment, title, next_due_on, interval_meter, next_meter_due,
                              archived
                       FROM type::record('maintenance_plan', $plan))[0];
             LET $e = (SELECT archived, team FROM equipment WHERE id = $p.equipment)[0];
             LET $last = (SELECT VALUE value FROM equipment_reading
                                    WHERE equipment = $p.equipment AND struck_at = NONE ORDER BY value DESC LIMIT 1)[0];
             IF $p.interval_meter != NONE AND $p.next_meter_due = NONE AND $last != NONE {
                 UPDATE type::record('maintenance_plan', $plan)
                     SET next_meter_due = $last + interval_meter, version = version + 1;
             };
             LET $open = (SELECT VALUE id FROM maintenance_request
                          WHERE open_plan = type::record('maintenance_plan', $plan) LIMIT 1);
             LET $new_stage = (SELECT VALUE record::id(id) FROM maintenance_stage
                               WHERE kind = 'new' AND archived = false
                                 AND company = type::record('company', $company)
                               ORDER BY position, id LIMIT 1)[0];
             LET $by_day = $p.next_due_on <= $today;
             LET $by_meter = $p.next_meter_due != NONE AND $last != NONE
                             AND $last >= $p.next_meter_due;
             LET $made = IF $p.archived = false AND $e.archived = false
                            AND array::len($open) = 0 AND ($by_day OR $by_meter) {
                 (CREATE maintenance_request SET
                     company = type::record('company', $company),
                     equipment = $p.equipment, title = $p.title,
                     kind = 'preventive',
                     stage = IF $new_stage = NONE THEN NONE
                             ELSE type::record('maintenance_stage', $new_stage) END,
                     plan = type::record('maintenance_plan', $plan),
                     due_on = IF $by_day THEN $p.next_due_on ELSE $today END,
                     due_meter = IF $by_meter THEN $p.next_meter_due ELSE NONE END,
                     team = $e.team
                  RETURN VALUE record::id(id))
             } ELSE { [] };
             RETURN $made",
        )
        .bind("plan", plan_id)
        .bind("company", company_id)
        .bind("today", today)
        .run()
        .await?;
    let ids: Vec<String> = committed.answer()?;
    Ok(!ids.is_empty())
}
