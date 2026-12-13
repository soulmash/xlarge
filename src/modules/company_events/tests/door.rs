//! Ticket types and registrations through the door (spec 188). The registry
//! refuses a person who may not write, and the action refuses whoever did
//! not organise the event, a manager aside.

use serde_json::json;
use xlarge_module_company_events::agenda;
use xlarge_module_company_events::model::{NewEvent, Registering};
use xlarge_module_company_events::tickets;
use xlarge_platform::clock::Clock;
use xlarge_platform::context::Ctx;
use xlarge_platform::db::{Db, Handle, TenantId};
use xlarge_platform::error::Result;
use xlarge_platform::files::Store;
use xlarge_platform::identity::{self, NewUser, Role};
use xlarge_platform::registry::Registry;
use xlarge_platform::tenant;

async fn world() -> Result<(Db, Handle, Registry)> {
    let db = Db::in_memory()
        .await?
        .with_clock(Clock::fixed("2026-11-15T09:00:00Z").expect("an instant"));
    tenant::create(
        &db,
        tenant::NewTenant {
            key: "acme".into(),
            name: "Acme".into(),
            timezone: Some("Europe/Istanbul".into()),
            base_currency: None,
            state: None,
        },
    )
    .await?;
    for module in ["company_events", "teams", "employees", "departments"] {
        xlarge_platform::entitlement::grant(&db, "acme", module, None, None).await?;
    }
    let handle = db.tenant(&TenantId::parse("acme")?).await?;
    identity::migrate(&handle).await?;
    xlarge_module_departments::migrate(&handle).await?;
    xlarge_module_employees::migrate(&handle).await?;
    xlarge_module_teams::migrate(&handle).await?;
    xlarge_module_company_events::migrate(&handle).await?;
    for (email, role) in [
        ("manager@acme.test", Role::Manager),
        ("organiser@acme.test", Role::Operator),
        ("other@acme.test", Role::Operator),
        ("staff@acme.test", Role::Staff),
    ] {
        identity::create_user(
            &handle,
            NewUser {
                email: email.into(),
                name: email.into(),
                role,
                password: Some("a long enough password".into()),
            },
        )
        .await?;
    }
    let mut registry = Registry::new();
    registry.add(xlarge_module_company_events::actions::definitions())?;
    Ok((db, handle, registry))
}

async fn as_who(db: &Db, handle: &Handle, email: &str) -> Result<Ctx> {
    let grant = identity::sign_in(handle, email, "a long enough password").await?;
    Ctx::open(db, &Store::in_memory(), "acme", &grant.token).await
}

#[tokio::test]
async fn the_organiser_makes_lists_and_cancels_and_nobody_else_does() -> Result<()> {
    let (db, handle, registry) = world().await?;
    let organiser = as_who(&db, &handle, "organiser@acme.test").await?;
    let manager = as_who(&db, &handle, "manager@acme.test").await?;
    let other = as_who(&db, &handle, "other@acme.test").await?;
    let staff = as_who(&db, &handle, "staff@acme.test").await?;
    let event = agenda::create(
        &organiser,
        NewEvent {
            title: "Open day".into(),
            starts_at: Some("2026-10-20T09:30".into()),
            ends_at: Some("2026-10-20T11:00".into()),
            day: None,
            place: None,
            note: None,
            audience: None,
            department: None,
            team: None,
            event_type: None,
        },
    )
    .await?
    .row
    .id;

    let refused = registry
        .call(
            &staff,
            "company_events.create_ticket",
            json!({"event": event, "name": "Door", "priceKurus": 0, "seatLimit": 2}),
        )
        .await
        .expect_err("staff may not write");
    assert_eq!(refused.code, "action.not_allowed");

    let not_theirs = registry
        .call(
            &other,
            "company_events.create_ticket",
            json!({"event": event, "name": "Door", "priceKurus": 0, "seatLimit": 2}),
        )
        .await
        .expect_err("another operator did not organise it");
    assert_eq!(not_theirs.code, "company_events.not_yours");

    let made = registry
        .call(
            &organiser,
            "company_events.create_ticket",
            json!({
                "event": event,
                "name": "Door",
                "priceKurus": 0,
                "seatLimit": 2,
                "saleFrom": "2026-11-01T09:00",
                "saleUntil": "2026-12-01T18:00",
            }),
        )
        .await?;
    assert_eq!(made["name"], "Door");
    assert_eq!(made["priceKurus"], 0);
    assert_eq!(made["seatLimit"], 2);
    let ticket = made["id"].as_str().expect("an id");

    let listed = registry
        .call(
            &manager,
            "company_events.list_tickets",
            json!({"event": event}),
        )
        .await?;
    assert_eq!(listed.as_array().map(Vec::len), Some(1));
    let hidden = registry
        .call(
            &other,
            "company_events.list_tickets",
            json!({"event": event}),
        )
        .await
        .expect_err("the list is the organiser's");
    assert_eq!(hidden.code, "company_events.not_yours");

    let joined = tickets::register(
        &handle,
        Registering {
            ticket: ticket.into(),
            name: "Ada".into(),
            email: "ada@example.com".into(),
        },
    )
    .await?;
    assert_eq!(joined.state, "confirmed");
    let rows = registry
        .call(
            &organiser,
            "company_events.list_registrations",
            json!({"event": event}),
        )
        .await?;
    let row = &rows[0];
    assert_eq!(row["email"], "ada@example.com");
    assert!(row.get("ticketCode").is_none(), "{row}");

    let cancelled = registry
        .call(
            &organiser,
            "company_events.cancel_registration",
            json!({"id": joined.id}),
        )
        .await?;
    assert_eq!(cancelled["state"], "cancelled");
    assert!(cancelled.get("ticketCode").is_none(), "{cancelled}");
    let blocked = registry
        .call(
            &other,
            "company_events.cancel_registration",
            json!({"id": joined.id}),
        )
        .await
        .expect_err("not their event");
    assert_eq!(blocked.code, "company_events.not_yours");
    Ok(())
}
