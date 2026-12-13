//! Activities on a record: types, schedule, done, reschedule, cancel (spec 178).

use xlarge_platform::activities::{
    self, AddLine, AddMine, AddPlan, Cancel, Done, Keep, Launch, Reschedule, Schedule,
};
use xlarge_platform::clock::Clock;
use xlarge_platform::context::Ctx;
use xlarge_platform::db::{Db, TenantId};
use xlarge_platform::error::Result;
use xlarge_platform::files::Store;
use xlarge_platform::identity::{self, NewUser, Opened, Role};
use xlarge_platform::tenant::{self, NewTenant};

async fn workspace(key: &str) -> Result<(Db, Ctx)> {
    let db = Db::in_memory()
        .await?
        .with_clock(Clock::fixed("2026-10-14T05:00:00Z").expect("a clock"));
    tenant::create(
        &db,
        NewTenant {
            key: key.into(),
            name: key.into(),
            timezone: None,
            base_currency: None,
            state: None,
        },
    )
    .await?;
    let handle = db.tenant(&TenantId::parse(key)?).await?;
    identity::migrate(&handle).await?;
    let ctx = Ctx::system(&db, &Store::in_memory(), key).await?;
    Ok((db, ctx))
}

async fn person(ctx: &Ctx, email: &str, role: Role) -> Result<String> {
    let user = identity::create_user(
        ctx.handle(),
        NewUser {
            email: email.into(),
            name: email.into(),
            role,
            password: None,
        },
    )
    .await?;
    Ok(user.id)
}

fn schedule(assignee: &str, due: Option<&str>, table: Option<&str>, id: Option<&str>) -> Schedule {
    Schedule {
        type_code: "call".into(),
        summary: "Ring the buyer".into(),
        note: Some("Ask about the sample".into()),
        due_on: due.map(str::to_string),
        assignee: Some(assignee.into()),
        record_table: table.map(str::to_string),
        record_id: id.map(str::to_string),
    }
}

#[tokio::test]
async fn a_workspace_starts_with_the_five_common_types() -> Result<()> {
    let (_db, ctx) = workspace("acme").await?;
    let types = activities::types(ctx.handle()).await?;
    let codes: Vec<&str> = types.iter().map(|kind| kind.code.as_str()).collect();
    assert_eq!(codes, ["call", "email", "meeting", "todo", "upload"]);
    assert_eq!(types[0].name, "activities.type.call");
    assert_eq!(types[0].icon, "message-circle");
    assert_eq!(types[0].default_days, 1);
    identity::migrate(ctx.handle()).await?;
    assert_eq!(activities::types(ctx.handle()).await?.len(), 5);
    let schema = include_str!("../schema/tenant.surql");
    assert!(
        schema.contains(
            "DEFINE TABLE OVERWRITE activity_type SCHEMAFULL PERMISSIONS FOR select FULL"
        )
    );
    assert!(
        schema.contains("DEFINE TABLE OVERWRITE activity SCHEMAFULL PERMISSIONS FOR select FULL")
    );
    Ok(())
}

#[tokio::test]
async fn scheduling_computes_the_state_and_done_keeps_the_feedback() -> Result<()> {
    let (_db, ctx) = workspace("acme").await?;
    let ada = person(&ctx, "ada@example.com", Role::Operator).await?;
    let planned = activities::schedule(
        &ctx,
        schedule(&ada, Some("2026-10-15"), Some("partner"), Some("p-1")),
    )
    .await?;
    assert_eq!(planned.state, "planned");
    assert_eq!(planned.type_code, "call");
    assert_eq!(planned.type_name, "Call");
    assert_eq!(planned.record_table.as_deref(), Some("partner"));
    assert_eq!(planned.version, 1);
    assert!(!planned.done);

    let today = activities::schedule(&ctx, schedule(&ada, Some("2026-10-14"), None, None)).await?;
    assert_eq!(today.state, "today");
    assert!(today.record_table.is_none());
    assert!(today.record_id.is_none());

    let late = activities::schedule(
        &ctx,
        schedule(&ada, Some("2026-10-13"), Some("crm.lead"), Some("lead-1")),
    )
    .await?;
    assert_eq!(late.state, "overdue");

    let by_the_type = activities::schedule(
        &ctx,
        Schedule {
            type_code: "call".into(),
            summary: "Follow up".into(),
            note: None,
            due_on: None,
            assignee: Some(ada.clone()),
            record_table: Some("partner".into()),
            record_id: Some("p-2".into()),
        },
    )
    .await?;
    assert_eq!(by_the_type.due_on, "2026-10-15");
    assert_eq!(by_the_type.state, "planned");

    let finished = activities::done(
        &ctx,
        Done {
            id: planned.id.clone(),
            version: planned.version,
            feedback: Some("They asked for Friday".into()),
        },
    )
    .await?;
    assert!(finished.done);
    assert_eq!(finished.state, "done");
    assert_eq!(finished.feedback.as_deref(), Some("They asked for Friday"));
    assert!(finished.done_at.is_some());
    assert_eq!(finished.version, 2);
    let again = activities::done(
        &ctx,
        Done {
            id: planned.id.clone(),
            version: finished.version,
            feedback: None,
        },
    )
    .await
    .expect_err("already done");
    assert_eq!(again.code, "activities.already_done");

    let moved = activities::reschedule(
        &ctx,
        Reschedule {
            id: late.id.clone(),
            version: late.version,
            due_on: "2026-10-20".into(),
        },
    )
    .await?;
    assert_eq!(moved.due_on, "2026-10-20");
    assert_eq!(moved.state, "planned");
    assert_eq!(moved.version, 2);
    let stale = activities::reschedule(
        &ctx,
        Reschedule {
            id: late.id.clone(),
            version: late.version,
            due_on: "2026-10-21".into(),
        },
    )
    .await
    .expect_err("stale");
    assert_eq!(stale.code, "activities.stale");

    let gone = activities::cancel(
        &ctx,
        Cancel {
            id: today.id.clone(),
            version: today.version,
        },
    )
    .await?;
    assert_eq!(gone.id, today.id);
    let missing = activities::get(&ctx, &today.id).await.expect_err("gone");
    assert_eq!(missing.code, "activities.no_such");
    let kept = activities::cancel(
        &ctx,
        Cancel {
            id: finished.id,
            version: finished.version,
        },
    )
    .await
    .expect_err("done stays");
    assert_eq!(kept.code, "activities.already_done");
    Ok(())
}

#[tokio::test]
async fn a_bad_activity_is_refused_before_it_is_kept() -> Result<()> {
    let (_db, ctx) = workspace("acme").await?;
    let ada = person(&ctx, "ada@example.com", Role::Operator).await?;
    let err = activities::schedule(&ctx, schedule("nobody", Some("2026-10-15"), None, None))
        .await
        .expect_err("person");
    assert_eq!(err.code, "activities.no_such_person");
    let err = activities::schedule(
        &ctx,
        Schedule {
            type_code: "visit".into(),
            summary: "Go".into(),
            note: None,
            due_on: None,
            assignee: Some(ada.clone()),
            record_table: None,
            record_id: None,
        },
    )
    .await
    .expect_err("type");
    assert_eq!(err.code, "activities.not_a_type");
    let err = activities::schedule(
        &ctx,
        Schedule {
            type_code: "todo".into(),
            summary: "  ".into(),
            note: None,
            due_on: None,
            assignee: Some(ada.clone()),
            record_table: None,
            record_id: None,
        },
    )
    .await
    .expect_err("summary");
    assert_eq!(err.code, "activities.summary_needed");
    let err = activities::schedule(&ctx, schedule(&ada, Some("14-10-2026"), None, None))
        .await
        .expect_err("day");
    assert_eq!(err.code, "activities.not_a_day");
    let err = activities::schedule(&ctx, schedule(&ada, None, Some("partner"), None))
        .await
        .expect_err("half");
    assert_eq!(err.code, "activities.record_half");
    let err = activities::schedule(
        &ctx,
        Schedule {
            type_code: "todo".into(),
            summary: "Alone".into(),
            note: None,
            due_on: None,
            assignee: None,
            record_table: None,
            record_id: None,
        },
    )
    .await
    .expect_err("the machine is not a person");
    assert_eq!(err.code, "activities.assignee_needed");

    let broken = ctx
        .handle()
        .conn()
        .query(
            "CREATE activity SET record_table = 'partner', summary = 'x',
                 type = type::record('activity_type', 'call'), due_on = '2026-10-14',
                 assignee = type::record('app_user', $user)",
        )
        .bind(("user", ada))
        .await
        .map_err(xlarge_platform::error::AppError::from)
        .and_then(|response| {
            response
                .check()
                .map_err(xlarge_platform::error::AppError::from)
        });
    assert_eq!(
        broken.expect_err("half a record").code,
        "activities.record_half"
    );
    Ok(())
}

#[tokio::test]
async fn another_workspace_cannot_see_these_rows_and_staff_only_their_own() -> Result<()> {
    let (db, ctx) = workspace("acme").await?;
    let ada = person(&ctx, "ada@example.com", Role::Staff).await?;
    let ben = person(&ctx, "ben@example.com", Role::Staff).await?;
    let made = activities::schedule(
        &ctx,
        schedule(&ada, Some("2026-10-20"), Some("partner"), Some("p-1")),
    )
    .await?;

    tenant::create(
        &db,
        NewTenant {
            key: "beta".into(),
            name: "Beta".into(),
            timezone: None,
            base_currency: None,
            state: None,
        },
    )
    .await?;
    let other = db.tenant(&TenantId::parse("beta")?).await?;
    identity::migrate(&other).await?;
    let mut response = other.conn().query("SELECT id FROM activity").await?;
    let rows: Vec<serde_json::Value> = response.take(0)?;
    assert!(rows.is_empty(), "{rows:?}");
    let beta = Ctx::system(&db, &Store::in_memory(), "beta").await?;
    let missing = activities::get(&beta, &made.id)
        .await
        .expect_err("other workspace");
    assert_eq!(missing.code, "activities.no_such");

    let staff = match identity::sign_in_vouched_for(
        ctx.handle(),
        &identity::get_by_id(ctx.handle(), &ben).await?,
    )
    .await?
    {
        Opened::Session(grant) => grant,
        Opened::Waiting(_) => panic!("no second step"),
    };
    let as_ben = Ctx::open(&db, &Store::in_memory(), "acme", &staff.token).await?;
    let refused = activities::done(
        &as_ben,
        Done {
            id: made.id.clone(),
            version: made.version,
            feedback: Some("not mine".into()),
        },
    )
    .await
    .expect_err("somebody else's");
    assert_eq!(refused.code, "activities.not_yours");

    let ada_session = match identity::sign_in_vouched_for(
        ctx.handle(),
        &identity::get_by_id(ctx.handle(), &ada).await?,
    )
    .await?
    {
        Opened::Session(grant) => grant,
        Opened::Waiting(_) => panic!("no second step"),
    };
    let as_ada = Ctx::open(&db, &Store::in_memory(), "acme", &ada_session.token).await?;
    let finished = activities::done(
        &as_ada,
        Done {
            id: made.id,
            version: made.version,
            feedback: Some("done".into()),
        },
    )
    .await?;
    assert_eq!(finished.state, "done");
    Ok(())
}

async fn signed(db: &Db, ctx: &Ctx, user: &str) -> Result<Ctx> {
    let grant = match identity::sign_in_vouched_for(
        ctx.handle(),
        &identity::get_by_id(ctx.handle(), user).await?,
    )
    .await?
    {
        Opened::Session(grant) => grant,
        Opened::Waiting(_) => panic!("no second step"),
    };
    Ctx::open(db, &Store::in_memory(), "acme", &grant.token).await
}

#[tokio::test]
async fn my_activities_group_what_is_open_and_a_to_do_needs_no_record() -> Result<()> {
    let (db, ctx) = workspace("acme").await?;
    let ada = person(&ctx, "ada@example.com", Role::Operator).await?;
    let ben = person(&ctx, "ben@example.com", Role::Staff).await?;
    let late = activities::schedule(
        &ctx,
        schedule(&ada, Some("2026-10-13"), Some("partner"), Some("p-1")),
    )
    .await?;
    let today = activities::schedule(&ctx, schedule(&ada, Some("2026-10-14"), None, None)).await?;
    let later = activities::schedule(
        &ctx,
        schedule(&ada, Some("2026-10-20"), Some("crm.lead"), Some("lead-1")),
    )
    .await?;
    activities::schedule(&ctx, schedule(&ben, Some("2026-10-14"), None, None)).await?;

    let as_ada = signed(&db, &ctx, &ada).await?;
    let groups = activities::mine(&as_ada).await?;
    assert!(serde_json::to_value(&groups).unwrap().get("rows").is_none());
    assert_eq!(ids(&groups.overdue), vec![late.id.as_str()]);
    assert_eq!(ids(&groups.today), vec![today.id.as_str()]);
    assert_eq!(ids(&groups.planned), vec![later.id.as_str()]);
    assert_eq!(activities::open_count(&as_ada).await?, 3);
    assert_eq!(activities::open_count(&ctx).await?, 0);

    let as_ben = signed(&db, &ctx, &ben).await?;
    let bens = activities::mine(&as_ben).await?;
    assert!(bens.overdue.is_empty() && bens.planned.is_empty());
    assert_eq!(bens.today.len(), 1);
    assert_eq!(activities::open_count(&as_ben).await?, 1);
    let refused = activities::one(&as_ben, &late.id)
        .await
        .expect_err("not yours");
    assert_eq!(refused.code, "activities.not_yours");

    let todo = activities::add_mine(
        &as_ada,
        AddMine {
            type_code: "todo".into(),
            summary: "Call the buyer back".into(),
            note: Some("What was said".into()),
            due_on: Some("2099-06-01".into()),
        },
    )
    .await?;
    assert!(todo.record_table.is_none() && todo.record_id.is_none());
    assert_eq!(todo.assignee, ada);
    assert_eq!(todo.type_code, "todo");
    assert_eq!(todo.due_on, "2099-06-01");
    assert_eq!(todo.state, "planned");
    let seen = activities::one(&as_ada, &todo.id).await?;
    assert_eq!(seen.summary, todo.summary);

    activities::done(
        &as_ada,
        Done {
            id: today.id.clone(),
            version: today.version,
            feedback: Some("They asked for Friday".into()),
        },
    )
    .await?;
    assert!(activities::mine(&as_ada).await?.today.is_empty());

    activities::reschedule(
        &as_ada,
        Reschedule {
            id: late.id.clone(),
            version: late.version,
            due_on: "2026-10-21".into(),
        },
    )
    .await?;
    let groups = activities::mine(&as_ada).await?;
    assert!(groups.overdue.is_empty());
    assert!(groups.planned.iter().any(|row| row.id == late.id));

    let machine = activities::add_mine(
        &ctx,
        AddMine {
            type_code: "todo".into(),
            summary: "No person".into(),
            note: None,
            due_on: None,
        },
    )
    .await
    .expect_err("the machine is not a person");
    assert_eq!(machine.code, "activities.assignee_needed");
    Ok(())
}

fn ids(rows: &[xlarge_platform::activities::Activity]) -> Vec<&str> {
    rows.iter().map(|row| row.id.as_str()).collect()
}

#[tokio::test]
async fn a_plan_launches_its_steps_on_a_record_that_need_not_exist() -> Result<()> {
    let (db, ctx) = workspace("acme").await?;
    let ada = person(&ctx, "ada@example.com", Role::Operator).await?;
    let as_ada = signed(&db, &ctx, &ada).await?;
    let named = activities::add_plan(
        &as_ada,
        AddPlan {
            name: "Follow up".into(),
        },
    )
    .await?;
    assert_eq!(named.name, "Follow up");
    assert!(named.lines.is_empty());
    let empty = activities::launch(
        &as_ada,
        Launch {
            id: named.id.clone(),
            record_table: "p1".into(),
            record_id: "r1".into(),
        },
    )
    .await
    .expect_err("no steps");
    assert_eq!(empty.code, "activities.plan_empty");

    let call = activities::add_line(
        &as_ada,
        AddLine {
            id: named.id.clone(),
            type_code: "call".into(),
            offset_days: serde_json::json!("2"),
            summary: Some("Call the buyer back".into()),
        },
    )
    .await?;
    assert_eq!(call.type_code, "call");
    assert_eq!(call.offset_days, 2);
    assert_eq!(call.summary.as_deref(), Some("Call the buyer back"));
    assert_eq!(call.position, 0);
    activities::add_line(
        &as_ada,
        AddLine {
            id: named.id.clone(),
            type_code: "todo".into(),
            offset_days: serde_json::json!(-1),
            summary: None,
        },
    )
    .await?;
    let found = activities::plan(&as_ada, &named.id).await?;
    assert_eq!(found.lines.len(), 2);
    assert_eq!(found.lines[1].position, 1);
    assert_eq!(found.lines[1].summary, None);
    assert_eq!(found.lines[0].type_name, "Call");

    let launched = activities::launch(
        &as_ada,
        Launch {
            id: named.id.clone(),
            record_table: "p1".into(),
            record_id: "r1".into(),
        },
    )
    .await?;
    assert_eq!(launched.record_table, "p1");
    assert_eq!(launched.record_id, "r1");
    assert_eq!(launched.count, 2);
    let groups = activities::mine(&as_ada).await?;
    let made: Vec<_> = groups
        .overdue
        .iter()
        .chain(groups.today.iter())
        .chain(groups.planned.iter())
        .filter(|row| row.record_id.as_deref() == Some("r1"))
        .collect();
    assert_eq!(made.len(), 2);
    assert!(
        made.iter()
            .any(|row| row.due_on == "2026-10-16" && row.state == "planned")
    );
    assert!(
        made.iter()
            .any(|row| row.due_on == "2026-10-13" && row.state == "overdue")
    );
    assert!(
        made.iter()
            .all(|row| row.record_table.as_deref() == Some("p1"))
    );

    let bad = activities::add_line(
        &as_ada,
        AddLine {
            id: named.id.clone(),
            type_code: "call".into(),
            offset_days: serde_json::json!("4000"),
            summary: None,
        },
    )
    .await
    .expect_err("offset");
    assert_eq!(bad.code, "activities.offset");
    let missing = activities::plan(&as_ada, "no-such-plan")
        .await
        .expect_err("missing");
    assert_eq!(missing.code, "activities.no_such_plan");

    tenant::create(
        &db,
        NewTenant {
            key: "beta".into(),
            name: "Beta".into(),
            timezone: None,
            base_currency: None,
            state: None,
        },
    )
    .await?;
    let other = db.tenant(&TenantId::parse("beta")?).await?;
    identity::migrate(&other).await?;
    let mut response = other.conn().query("SELECT id FROM activity_plan").await?;
    let rows: Vec<serde_json::Value> = response.take(0)?;
    assert!(rows.is_empty(), "{rows:?}");
    let schema = include_str!("../schema/tenant.surql");
    assert!(
        schema.contains(
            "DEFINE TABLE OVERWRITE activity_plan SCHEMAFULL PERMISSIONS FOR select FULL"
        )
    );
    assert!(schema.contains(
        "DEFINE TABLE OVERWRITE activity_plan_line SCHEMAFULL PERMISSIONS FOR select FULL"
    ));
    Ok(())
}

#[tokio::test]
async fn activities_on_a_record_come_back_for_that_record_only() -> Result<()> {
    let (db, ctx) = workspace("acme").await?;
    let ada = person(&ctx, "ada@example.com", Role::Operator).await?;
    let as_ada = signed(&db, &ctx, &ada).await?;
    let asked = serde_json::json!({
        "id": "r1",
        "table": "crm.lead",
        "period": "today",
        "limit": 20,
    });
    assert!(activities::of(&as_ada, &asked).await?.is_empty());
    let made = activities::schedule(
        &as_ada,
        schedule(&ada, Some("2026-10-20"), Some("crm.lead"), Some("r1")),
    )
    .await?;
    let rows = activities::of(&as_ada, &asked).await?;
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].id, made.id);
    assert!(
        activities::of(
            &as_ada,
            &serde_json::json!({ "id": "r2", "table": "crm.lead" }),
        )
        .await?
        .is_empty()
    );

    let skipped = activities::keep(
        &as_ada,
        Keep {
            id: "kept1".into(),
            type_code: "note".into(),
            summary: "A note".into(),
            note: None,
            due_on: "2026-10-20".into(),
            assignee: ada.clone(),
            record_table: "crm.lead".into(),
            record_id: "r9".into(),
            done: false,
        },
    )
    .await?;
    assert!(!skipped, "a note is not a platform type");
    let long = "n".repeat(250);
    assert!(
        activities::keep(
            &as_ada,
            Keep {
                id: "kept1".into(),
                type_code: "call".into(),
                summary: long.clone(),
                note: None,
                due_on: "2026-10-20".into(),
                assignee: ada.clone(),
                record_table: "crm.lead".into(),
                record_id: "r9".into(),
                done: false,
            },
        )
        .await?
    );
    let copied = activities::of(
        &as_ada,
        &serde_json::json!({ "id": "r9", "table": "crm.lead" }),
    )
    .await?;
    assert_eq!(copied.len(), 1);
    assert_eq!(copied[0].summary.chars().count(), 200);
    assert_eq!(copied[0].note.as_deref(), Some(long.as_str()));
    assert_eq!(copied[0].version, 1);
    assert!(
        activities::keep(
            &as_ada,
            Keep {
                id: "kept1".into(),
                type_code: "call".into(),
                summary: long,
                note: None,
                due_on: "2026-10-20".into(),
                assignee: ada.clone(),
                record_table: "crm.lead".into(),
                record_id: "r9".into(),
                done: false,
            },
        )
        .await?
    );
    let again = activities::of(
        &as_ada,
        &serde_json::json!({ "id": "r9", "table": "crm.lead" }),
    )
    .await?;
    assert_eq!(
        again[0].version, 1,
        "a second copy of the same row writes nothing"
    );
    let nobody = activities::keep(
        &as_ada,
        Keep {
            id: "kept2".into(),
            type_code: "todo".into(),
            summary: "Nobody".into(),
            note: None,
            due_on: "2026-10-20".into(),
            assignee: "nobody".into(),
            record_table: "crm.lead".into(),
            record_id: "r9".into(),
            done: false,
        },
    )
    .await?;
    assert!(!nobody);
    Ok(())
}

/// The delete itself carries the version. `open_for` already refused a stale
/// call, and a reschedule that lands after that read used to be deleted
/// anyway, because the delete only asked `done = false`.
#[tokio::test]
async fn cancel_does_not_drop_an_activity_whose_version_moved() -> Result<()> {
    let (_db, ctx) = workspace("acme").await?;
    let ada = person(&ctx, "ada@example.com", Role::Operator).await?;
    let made = activities::schedule(&ctx, schedule(&ada, Some("2026-10-15"), None, None)).await?;
    let moved = activities::reschedule(
        &ctx,
        Reschedule {
            id: made.id.clone(),
            version: made.version,
            due_on: "2026-10-20".into(),
        },
    )
    .await?;
    assert_eq!(moved.version, made.version + 1);

    // The statement `cancel` runs after it has read the row, with the version
    // it read. A version that has since moved must leave the row.
    let _ = ctx
        .handle()
        .conn()
        .query(cancel_statement())
        .bind(("id", made.id.clone()))
        .bind(("version", made.version))
        .await;
    let kept = activities::get(&ctx, &made.id).await?;
    assert_eq!(kept.due_on, "2026-10-20");
    assert_eq!(kept.version, moved.version);

    let gone = activities::cancel(
        &ctx,
        Cancel {
            id: made.id,
            version: moved.version,
        },
    )
    .await?;
    assert_eq!(gone.version, moved.version);
    let missing = activities::get(&ctx, &gone.id)
        .await
        .expect_err("cancelled at the version it holds");
    assert_eq!(missing.code, "activities.no_such");
    Ok(())
}

/// Staff read activities on a record, and `activities.read` is theirs. The
/// note on somebody else's row is not. A person narrowed to one company does
/// not read activities on another company's invoice.
#[tokio::test]
async fn staff_do_not_see_another_persons_note_or_another_companys_invoice() -> Result<()> {
    let (db, ctx) = workspace("acme").await?;
    let ada = person(&ctx, "ada@example.com", Role::Staff).await?;
    let ben = person(&ctx, "ben@example.com", Role::Staff).await?;
    let op = person(&ctx, "op@example.com", Role::Operator).await?;
    activities::schedule(
        &ctx,
        schedule(&ada, Some("2026-10-20"), Some("crm.lead"), Some("r1")),
    )
    .await?;
    activities::schedule(
        &ctx,
        schedule(&ben, Some("2026-10-20"), Some("crm.lead"), Some("r1")),
    )
    .await?;

    let as_ben = signed(&db, &ctx, &ben).await?;
    let his = activities::of(
        &as_ben,
        &serde_json::json!({ "table": "crm.lead", "id": "r1" }),
    )
    .await?;
    assert!(
        his.iter().all(|row| row.assignee == ben),
        "staff saw another person's note: {his:?}"
    );
    assert_eq!(his.len(), 1);

    let as_op = signed(&db, &ctx, &op).await?;
    let both = activities::of(
        &as_op,
        &serde_json::json!({ "table": "crm.lead", "id": "r1" }),
    )
    .await?;
    assert_eq!(both.len(), 2, "an operator still sees both");

    ctx.handle()
        .conn()
        .query(
            "CREATE type::record('company', 'subsidiary') SET
                 name = 'Subsidiary', tax_number = '1234567890';
             CREATE type::record('invoice', 'inv-sub') SET
                 company = type::record('company', 'subsidiary');
             CREATE type::record('invoice', 'inv-the') SET
                 company = type::record('company', 'the');",
        )
        .await?
        .check()?;
    identity::add_company_member(ctx.handle(), "the", &ada).await?;
    identity::add_company_member(ctx.handle(), "the", &op).await?;
    activities::schedule(
        &ctx,
        Schedule {
            type_code: "todo".into(),
            summary: "Chase the other company".into(),
            note: Some("Their private figure".into()),
            due_on: Some("2026-10-20".into()),
            assignee: Some(ada.clone()),
            record_table: Some("invoice".into()),
            record_id: Some("inv-sub".into()),
        },
    )
    .await?;
    activities::schedule(
        &ctx,
        Schedule {
            type_code: "todo".into(),
            summary: "Chase our invoice".into(),
            note: Some("Our figure".into()),
            due_on: Some("2026-10-20".into()),
            assignee: Some(ada.clone()),
            record_table: Some("invoice".into()),
            record_id: Some("inv-the".into()),
        },
    )
    .await?;

    let as_ada = signed(&db, &ctx, &ada).await?;
    assert_eq!(as_ada.companies(), vec!["the".to_string()]);
    assert!(!as_ada.sees_every_company());
    let hidden = activities::of(
        &as_ada,
        &serde_json::json!({ "table": "invoice", "id": "inv-sub" }),
    )
    .await?;
    assert!(
        hidden.is_empty(),
        "another company's invoice showed its activities: {hidden:?}"
    );
    let ours = activities::of(
        &as_ada,
        &serde_json::json!({ "table": "invoice", "id": "inv-the" }),
    )
    .await?;
    assert_eq!(ours.len(), 1);
    assert_eq!(ours[0].note.as_deref(), Some("Our figure"));

    let as_op = signed(&db, &ctx, &op).await?;
    let hidden = activities::of(
        &as_op,
        &serde_json::json!({ "table": "invoice", "id": "inv-sub" }),
    )
    .await?;
    assert!(
        hidden.is_empty(),
        "an operator narrowed away still saw the other company: {hidden:?}"
    );
    Ok(())
}

/// A later step that the database refuses must not leave the earlier steps.
/// Each step used to be its own write.
#[tokio::test]
async fn a_plan_that_stops_on_a_later_step_keeps_no_activity() -> Result<()> {
    let (db, ctx) = workspace("acme").await?;
    let ada = person(&ctx, "ada@example.com", Role::Operator).await?;
    let as_ada = signed(&db, &ctx, &ada).await?;
    let plan = activities::add_plan(
        &as_ada,
        AddPlan {
            name: "Follow up".into(),
        },
    )
    .await?;
    for (code, offset, summary) in [
        ("call", 0, "First"),
        ("todo", 1, "Second"),
        ("email", 2, "Third"),
    ] {
        activities::add_line(
            &as_ada,
            AddLine {
                id: plan.id.clone(),
                type_code: code.into(),
                offset_days: serde_json::json!(offset),
                summary: Some(summary.into()),
            },
        )
        .await?;
    }
    ctx.handle()
        .conn()
        .query(
            "DEFINE EVENT OVERWRITE activity_stop_test ON TABLE activity
             WHEN $event = 'CREATE' AND $after.summary = 'Third'
             THEN { THROW '{\"code\":\"activities.stopped\"}' };",
        )
        .await?
        .check()?;
    let stopped = activities::launch(
        &as_ada,
        Launch {
            id: plan.id,
            record_table: "p1".into(),
            record_id: "r-stop".into(),
        },
    )
    .await
    .expect_err("the third step is refused");
    assert_eq!(stopped.code, "activities.stopped");
    let mut response = ctx
        .handle()
        .conn()
        .query("SELECT id FROM activity WHERE record_id = 'r-stop'")
        .await?;
    let rows: Vec<serde_json::Value> = response.take(0)?;
    assert!(
        rows.is_empty(),
        "a stopped launch left steps behind: {rows:?}"
    );
    Ok(())
}

/// The SurrealQL `cancel` sends, as the engine sees it.
fn cancel_statement() -> String {
    let source = include_str!("../src/activities.rs");
    let start = source.find("pub async fn cancel(").expect("cancel");
    let end = source[start..]
        .find("pub struct Groups")
        .map(|at| start + at)
        .expect("the function after cancel");
    let body = &source[start..end];
    let open = body.find('"').expect("a query string");
    let bytes = body.as_bytes();
    let mut out = String::new();
    let mut i = open + 1;
    while i < bytes.len() {
        match bytes[i] {
            b'\\' => {
                i += 1;
                out.push(match bytes[i] {
                    b'n' => '\n',
                    b'r' => '\r',
                    b't' => '\t',
                    b'"' => '"',
                    b'\\' => '\\',
                    other => other as char,
                });
            }
            b'"' => break,
            other => out.push(other as char),
        }
        i += 1;
    }
    assert!(out.contains("DELETE"), "cancel's query is not a delete");
    out
}
