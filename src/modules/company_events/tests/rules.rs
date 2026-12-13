//! Every rule this module promises (spec 111), with a test that tries to
//! break it.

use xlarge_module_company_events::agenda;
use xlarge_module_company_events::model::{
    Answering, Cancelling, EventChange, EventFilter, NewEvent,
};
use xlarge_platform::context::Ctx;
use xlarge_platform::db::{Db, Handle, TenantId};
use xlarge_platform::error::{AppError, Result};
use xlarge_platform::files::Store;
use xlarge_platform::identity::{self, NewUser, Role};
use xlarge_platform::tenant;

async fn workspace(db: &Db, key: &str) -> Result<Handle> {
    tenant::create(
        db,
        tenant::NewTenant {
            key: key.into(),
            name: key.into(),
            timezone: Some("Europe/Istanbul".into()),
            base_currency: None,
            state: None,
        },
    )
    .await?;
    for module in ["company_events", "teams", "employees", "departments"] {
        xlarge_platform::entitlement::grant(db, key, module, None, None).await?;
    }
    let handle = db.tenant(&TenantId::parse(key)?).await?;
    identity::migrate(&handle).await?;
    xlarge_module_departments::migrate(&handle).await?;
    xlarge_module_employees::migrate(&handle).await?;
    xlarge_module_teams::migrate(&handle).await?;
    xlarge_module_company_events::migrate(&handle).await?;
    Ok(handle)
}

async fn signed_in(db: &Db, handle: &Handle, key: &str, email: &str, role: Role) -> Result<Ctx> {
    identity::create_user(
        handle,
        NewUser {
            email: email.into(),
            name: email.split('@').next().unwrap_or(email).into(),
            role,
            password: Some("a long enough password".into()),
        },
    )
    .await?;
    let grant = identity::sign_in(handle, email, "a long enough password").await?;
    Ctx::open(db, &Store::in_memory(), key, &grant.token).await
}

fn meeting(title: &str) -> NewEvent {
    NewEvent {
        title: title.into(),
        starts_at: Some("2026-10-20T09:30".into()),
        ends_at: Some("2026-10-20T11:00".into()),
        day: None,
        place: Some("Room 2".into()),
        note: None,
        audience: None,
        department: None,
        team: None,
        event_type: None,
    }
}

async fn told(handle: &Handle, person: &Ctx) -> Result<Vec<String>> {
    let mut found = handle
        .conn()
        .query("SELECT VALUE code FROM notification WHERE user = $user")
        .bind(("user", person.actor().to_string()))
        .await
        .map_err(AppError::from)?;
    found.take(0).map_err(AppError::from)
}

#[tokio::test]
async fn a_team_s_event_is_answered_by_its_members_and_its_cancellation_told_to_those_coming()
-> Result<()> {
    let db = Db::in_memory().await?;
    let handle = workspace(&db, "acme").await?;
    let manager = signed_in(&db, &handle, "acme", "mia@example.com", Role::Manager).await?;
    let mut members = Vec::new();
    for email in ["ada@example.com", "ben@example.com", "cem@example.com"] {
        members.push(signed_in(&db, &handle, "acme", email, Role::Operator).await?);
    }
    let outsider = signed_in(&db, &handle, "acme", "out@example.com", Role::Operator).await?;
    let team = xlarge_module_teams::teams::create(
        &manager,
        serde_json::from_value(serde_json::json!({
            "name": "Night shift", "lead": "mia@example.com",
            "members": ["ada@example.com", "ben@example.com", "cem@example.com"],
        }))
        .expect("a team"),
    )
    .await?;
    let event = agenda::create(
        &manager,
        NewEvent {
            audience: Some("team".into()),
            team: Some(team.id.clone()),
            ..meeting("Shift briefing")
        },
    )
    .await?;
    assert_eq!(event.row.state, "new", "new when made");
    assert_eq!(event.for_whom.as_deref(), Some("Night shift"));
    assert_eq!(event.when, "2026-10-20 09:30 – 11:00");
    assert_eq!(
        (event.row.day.as_str(), event.row.last_day.as_str()),
        ("2026-10-20", "2026-10-20")
    );
    let answer = |coming: bool| Answering {
        id: event.row.id.clone(),
        coming,
    };
    agenda::answer(&members[0], answer(true)).await?;
    agenda::answer(&members[1], answer(true)).await?;
    agenda::answer(&members[2], answer(true)).await?;
    // Answering again changes the answer, never makes a second.
    let changed = agenda::answer(&members[2], answer(false)).await?;
    assert_eq!(changed.answers.len(), 3);
    assert_eq!(changed.row.coming, 2);
    let refused = agenda::answer(&outsider, answer(true))
        .await
        .expect_err("not on the team");
    assert_eq!(refused.code, "company_events.not_for_you");
    let refused = agenda::cancel(
        &members[0],
        Cancelling {
            id: event.row.id.clone(),
            version: changed.row.version,
            reason: "No".into(),
        },
    )
    .await
    .expect_err("not theirs");
    assert_eq!(refused.code, "company_events.not_yours");

    let cancelled = agenda::cancel(
        &manager,
        Cancelling {
            id: event.row.id.clone(),
            version: changed.row.version,
            reason: "The room is flooded".into(),
        },
    )
    .await?;
    assert_eq!(cancelled.row.state, "cancelled");
    for (person, expected) in [
        (&members[0], 1),
        (&members[1], 1),
        (&members[2], 0),
        (&manager, 0),
    ] {
        assert_eq!(
            told(&handle, person)
                .await?
                .iter()
                .filter(|code| *code == "company_events.alert.cancelled")
                .count(),
            expected,
            "{}",
            person.actor()
        );
    }
    let refused = agenda::update(
        &manager,
        EventChange {
            id: event.row.id.clone(),
            version: cancelled.row.version,
            title: Some("Again".into()),
            place: None,
            note: None,
            state: None,
        },
    )
    .await
    .expect_err("kept as it is");
    assert_eq!(refused.code, "company_events.cancelled");
    Ok(())
}

#[tokio::test]
async fn a_new_event_is_planned_marked_done_by_a_change_and_listed_by_state() -> Result<()> {
    let db = Db::in_memory().await?;
    let handle = workspace(&db, "acme").await?;
    let manager = signed_in(&db, &handle, "acme", "mia@example.com", Role::Manager).await?;
    let first = agenda::create(&manager, meeting("Briefing")).await?;
    agenda::create(&manager, meeting("Lunch")).await?;
    assert_eq!(first.row.state, "new");
    let done = agenda::update(
        &manager,
        EventChange {
            id: first.row.id.clone(),
            version: first.row.version,
            title: None,
            place: None,
            note: None,
            state: Some("done".into()),
        },
    )
    .await?;
    assert_eq!(done.row.state, "done");
    let listed = |state: &str| {
        agenda::list(
            &manager,
            EventFilter {
                state: Some(state.into()),
                ..EventFilter::default()
            },
        )
    };
    let titles =
        |listing: xlarge_platform::page::Listing<xlarge_module_company_events::model::EventRow>| {
            listing
                .rows
                .into_iter()
                .map(|row| row.title)
                .collect::<Vec<_>>()
        };
    assert_eq!(titles(listed("done").await?), ["Briefing"]);
    assert_eq!(titles(listed("new").await?), ["Lunch"]);
    let refused = agenda::update(
        &manager,
        EventChange {
            id: first.row.id.clone(),
            version: done.row.version,
            title: None,
            place: None,
            note: None,
            state: Some("cancelled".into()),
        },
    )
    .await
    .expect_err("cancelling is its own move");
    assert_eq!(refused.code, "company_events.not_now");
    Ok(())
}

#[tokio::test]
async fn a_whole_day_and_the_month_s_events() -> Result<()> {
    let db = Db::in_memory().await?;
    let handle = workspace(&db, "acme").await?;
    let manager = signed_in(&db, &handle, "acme", "mia@example.com", Role::Manager).await?;
    let day = agenda::create(
        &manager,
        NewEvent {
            starts_at: None,
            ends_at: None,
            day: Some("2026-10-29".into()),
            ..meeting("Republic Day")
        },
    )
    .await?;
    assert!(day.row.all_day);
    assert_eq!(
        (day.row.day.as_str(), day.row.last_day.as_str()),
        ("2026-10-29", "2026-10-29")
    );
    assert_eq!(day.when, "2026-10-29");
    let refused = agenda::create(
        &manager,
        NewEvent {
            ends_at: Some("2026-10-20T08:00".into()),
            ..meeting("Backwards")
        },
    )
    .await
    .expect_err("ends first");
    assert_eq!(refused.code, "company_events.ends_before_it_starts");
    let briefing = agenda::create(&manager, meeting("Briefing")).await?;
    let gone = agenda::create(&manager, meeting("Gone")).await?;
    agenda::cancel(
        &manager,
        Cancelling {
            id: gone.row.id.clone(),
            version: gone.row.version,
            reason: "No".into(),
        },
    )
    .await?;
    let month = agenda::calendar(
        &manager,
        xlarge_platform::calendar::range(
            serde_json::json!({ "from": "2026-10-01", "to": "2026-10-31" }),
        )?,
    )
    .await?;
    let titles: Vec<&str> = month["rows"]
        .as_array()
        .expect("rows")
        .iter()
        .map(|row| row["title"].as_str().expect("a title"))
        .collect();
    assert_eq!(
        titles,
        ["Briefing", "Republic Day"],
        "never the cancelled one"
    );
    assert_eq!(month["rows"][0]["id"], briefing.row.id.as_str());
    assert!(
        month["rows"][1]["start"].is_null(),
        "a whole day has no moment"
    );
    Ok(())
}

// invariant 1019
#[tokio::test]
async fn another_workspace_lists_none_of_these_events() -> Result<()> {
    let db = Db::in_memory().await?;
    let handle = workspace(&db, "acme").await?;
    let manager = signed_in(&db, &handle, "acme", "mia@example.com", Role::Manager).await?;
    let event = agenda::create(&manager, meeting("Briefing")).await?;
    let elsewhere = workspace(&db, "globex").await?;
    let theirs = signed_in(&db, &elsewhere, "globex", "gus@example.com", Role::Manager).await?;
    assert!(
        agenda::list(&theirs, EventFilter::default())
            .await?
            .rows
            .is_empty()
    );
    assert!(agenda::row(&elsewhere, &event.row.id).await.is_err());
    Ok(())
}

#[tokio::test]
async fn a_department_event_names_a_department_that_exists() -> Result<()> {
    let db = Db::in_memory().await?;
    let handle = workspace(&db, "acme").await?;
    let manager = signed_in(&db, &handle, "acme", "mia@example.com", Role::Manager).await?;
    let missing = agenda::create(
        &manager,
        NewEvent {
            audience: Some("department".into()),
            department: Some("no-such-department".into()),
            ..meeting("Lab meeting")
        },
    )
    .await
    .expect_err("no such department");
    assert_eq!(missing.code, "company_events.no_such_department");
    assert_eq!(missing.field.as_deref(), Some("department"));

    let department = xlarge_module_departments::actions::create(
        &handle,
        xlarge_module_departments::model::NewRecord {
            code: "LAB".into(),
            name: "Laboratory".into(),
            description: None,
        },
    )
    .await?;
    let event = agenda::create(
        &manager,
        NewEvent {
            audience: Some("department".into()),
            department: Some(department.id.clone()),
            ..meeting("Lab meeting")
        },
    )
    .await?;
    assert_eq!(event.row.audience, "department");
    assert_eq!(
        event.row.department.as_deref(),
        Some(department.id.as_str())
    );
    Ok(())
}
