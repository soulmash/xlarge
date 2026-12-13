//! Event types and stages (spec 190).

use xlarge_module_company_events::agenda;
use xlarge_module_company_events::model::{
    EventChange, NewEvent, NewType, NewTypeMail, NewTypeQuestion, NewTypeTicket,
};
use xlarge_module_company_events::tickets;
use xlarge_module_company_events::types;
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

#[tokio::test]
async fn a_type_copies_its_default_tickets_onto_a_new_event() -> Result<()> {
    let db = Db::in_memory().await?;
    let handle = workspace(&db, "acme").await?;
    let manager = signed_in(&db, &handle, "acme", "mia@example.com", Role::Manager).await?;
    let kind = types::create(
        &manager,
        NewType {
            name: "Conference".into(),
            seat_limit: 80,
        },
    )
    .await?;
    assert_eq!(kind.seat_limit, 80);
    types::add_ticket(
        &manager,
        NewTypeTicket {
            event_type: kind.id.clone(),
            name: "Standard".into(),
            price_kurus: 0,
            seat_limit: 50,
        },
    )
    .await?;
    types::add_ticket(
        &manager,
        NewTypeTicket {
            event_type: kind.id.clone(),
            name: "Paid".into(),
            price_kurus: 25_000,
            seat_limit: 30,
        },
    )
    .await?;
    types::add_question(
        &manager,
        NewTypeQuestion {
            event_type: kind.id.clone(),
            prompt: "Which meal?".into(),
            kind: "one".into(),
            scope: "attendee".into(),
            choices: Some("Meat, Vegetarian".into()),
        },
    )
    .await?;
    types::add_mail(
        &manager,
        NewTypeMail {
            event_type: kind.id.clone(),
            moment: "after_registration".into(),
            offset_n: 0,
            offset_unit: "hours".into(),
            template: "event-welcome".into(),
        },
    )
    .await?;
    let listed = types::list(&handle).await?;
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].name, "Conference");
    let event = agenda::create(
        &manager,
        NewEvent {
            event_type: Some(kind.id.clone()),
            ..meeting("Autumn conference")
        },
    )
    .await?;
    assert_eq!(event.row.state, "new");
    assert_eq!(event.row.event_type.as_deref(), Some(kind.id.as_str()));
    let tickets = tickets::ticket_types(&handle, &event.row.id).await?;
    assert_eq!(tickets.len(), 2);
    assert_eq!(
        (
            tickets[0].name.as_str(),
            tickets[0].price_kurus,
            tickets[0].seat_limit
        ),
        ("Standard", 0, 50)
    );
    assert_eq!(
        (
            tickets[1].name.as_str(),
            tickets[1].price_kurus,
            tickets[1].seat_limit
        ),
        ("Paid", 25_000, 30)
    );
    Ok(())
}

#[tokio::test]
async fn a_type_without_tickets_gives_one_free_ticket_with_its_seats() -> Result<()> {
    let db = Db::in_memory().await?;
    let handle = workspace(&db, "acme").await?;
    let manager = signed_in(&db, &handle, "acme", "mia@example.com", Role::Manager).await?;
    let kind = types::create(
        &manager,
        NewType {
            name: "Briefing".into(),
            seat_limit: 12,
        },
    )
    .await?;
    let event = agenda::create(
        &manager,
        NewEvent {
            event_type: Some(kind.id),
            ..meeting("Monday briefing")
        },
    )
    .await?;
    let tickets = tickets::ticket_types(&handle, &event.row.id).await?;
    assert_eq!(tickets.len(), 1);
    assert_eq!(
        (
            tickets[0].name.as_str(),
            tickets[0].price_kurus,
            tickets[0].seat_limit
        ),
        ("Briefing", 0, 12)
    );
    Ok(())
}

#[tokio::test]
async fn a_failed_copy_does_not_leave_the_new_event() -> Result<()> {
    let db = Db::in_memory().await?;
    let handle = workspace(&db, "acme").await?;
    let manager = signed_in(&db, &handle, "acme", "mia@example.com", Role::Manager).await?;
    let kind = types::create(
        &manager,
        NewType {
            name: "Broken".into(),
            seat_limit: 10,
        },
    )
    .await?;
    // A type may store one choice. An event question of kind `one` may not,
    // so copying this question fails after the event would already exist.
    handle
        .conn()
        .query(
            "CREATE event_type_question SET
                 event_type = type::record('event_type', $type),
                 prompt = 'Pick one', kind = 'one', scope = 'registration',
                 choices = ['Only'];",
        )
        .bind(("type", kind.id.clone()))
        .await
        .map_err(AppError::from)?
        .check()
        .map_err(AppError::from)?;
    let failed = agenda::create(
        &manager,
        NewEvent {
            event_type: Some(kind.id),
            ..meeting("Should not stay")
        },
    )
    .await
    .expect_err("the copied question does not fit an event");
    let mut left = handle
        .conn()
        .query("SELECT VALUE record::id(id) FROM event WHERE title = $title")
        .bind(("title", "Should not stay".to_string()))
        .await
        .map_err(AppError::from)?;
    let left: Vec<String> = left.take(0).map_err(AppError::from)?;
    assert!(
        left.is_empty(),
        "the event stayed behind ({failed}) as {left:?}"
    );
    Ok(())
}

#[tokio::test]
async fn events_move_along_the_board_or_are_cancelled() -> Result<()> {
    let db = Db::in_memory().await?;
    let handle = workspace(&db, "acme").await?;
    let manager = signed_in(&db, &handle, "acme", "mia@example.com", Role::Manager).await?;
    let made = agenda::create(&manager, meeting("Open day")).await?;
    assert_eq!(made.row.state, "new");
    let booked = agenda::update(
        &manager,
        EventChange {
            id: made.row.id.clone(),
            version: made.row.version,
            title: None,
            place: None,
            note: None,
            state: Some("booked".into()),
        },
    )
    .await?;
    assert_eq!(booked.row.state, "booked");
    let announced = agenda::update(
        &manager,
        EventChange {
            id: booked.row.id.clone(),
            version: booked.row.version,
            title: None,
            place: None,
            note: None,
            state: Some("announced".into()),
        },
    )
    .await?;
    assert_eq!(announced.row.state, "announced");
    let done = agenda::update(
        &manager,
        EventChange {
            id: announced.row.id.clone(),
            version: announced.row.version,
            title: None,
            place: None,
            note: None,
            state: Some("done".into()),
        },
    )
    .await?;
    assert_eq!(done.row.state, "done");
    let other = agenda::create(&manager, meeting("Other")).await?;
    let cancelled = agenda::cancel(
        &manager,
        xlarge_module_company_events::model::Cancelling {
            id: other.row.id.clone(),
            version: other.row.version,
            reason: "The room is flooded".into(),
        },
    )
    .await?;
    assert_eq!(cancelled.row.state, "cancelled");
    let refused = agenda::update(
        &manager,
        EventChange {
            id: done.row.id.clone(),
            version: done.row.version,
            title: None,
            place: None,
            note: None,
            state: Some("new".into()),
        },
    )
    .await
    .expect_err("done is final");
    assert_eq!(refused.code, "company_events.not_now");
    Ok(())
}
