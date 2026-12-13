//! Instruments and all maintenance records stay behind the company wall (spec 199).

use chrono::{TimeZone, Utc};
use xlarge_module_equipment::{actions, bookings, faults, meters, teams};
use xlarge_platform::context::Ctx;
use xlarge_platform::db::{Db, Handle, TenantId};
use xlarge_platform::error::{AppError, Result};
use xlarge_platform::files::Store;
use xlarge_platform::identity::{self, NewUser, Role};
use xlarge_platform::page::Page;
use xlarge_platform::tenant;

const TABLES: &[&str] = &[
    "equipment",
    "equipment_tree",
    "maintenance_plan",
    "maintenance_stage",
    "maintenance_request",
    "equipment_fault",
    "equipment_key",
    "equipment_reading",
    "equipment_booking",
    "maintenance_team",
    "maintenance_team_member",
    "maintenance_part",
];

struct World {
    handle: Handle,
    a: Ctx,
    b: Ctx,
    multi: Ctx,
    card: String,
}

struct Filled {
    equipment: String,
    request: String,
    plan: String,
    fault: String,
    booking: String,
    team: String,
}

async fn person(db: &Db, handle: &Handle, email: &str) -> Result<Ctx> {
    identity::create_user(
        handle,
        NewUser {
            email: email.into(),
            name: email.into(),
            role: Role::Owner,
            password: Some("a long enough password".into()),
        },
    )
    .await?;
    open_again(db, handle, email).await
}

async fn open_again(db: &Db, handle: &Handle, email: &str) -> Result<Ctx> {
    let grant = identity::sign_in(handle, email, "a long enough password").await?;
    Ctx::open(db, &Store::in_memory(), "acme", &grant.token).await
}

async fn ready() -> Result<World> {
    let db = Db::in_memory().await?;
    tenant::create(
        &db,
        tenant::NewTenant {
            key: "acme".into(),
            name: "Acme".into(),
            timezone: Some("UTC".into()),
            base_currency: None,
            state: None,
        },
    )
    .await?;
    let handle = db.tenant(&TenantId::parse("acme")?).await?;
    identity::migrate(&handle).await?;
    xlarge_module_departments::migrate(&handle).await?;
    xlarge_module_employees::migrate(&handle).await?;
    xlarge_module_equipment::migrate(&handle).await?;
    xlarge_module_equipment::seed(&handle).await?;

    let owner = person(&db, &handle, "owner@example.com").await?;
    let owner_id = owner.principal().user.clone();
    let session = owner.principal().session.clone().expect("a session");
    identity::add_company(
        &handle,
        Some(&session),
        &owner_id,
        &["the".to_string()],
        Some("the"),
        "south",
        "South",
    )
    .await?;
    identity::set_current_company(&handle, &session, &owner_id, "the").await?;
    let multi = open_again(&db, &handle, "owner@example.com").await?;
    let a = person(&db, &handle, "a@example.com").await?;
    let b = person(&db, &handle, "b@example.com").await?;
    identity::add_company_member(&handle, "the", &a.principal().user).await?;
    identity::add_company_member(&handle, "south", &b.principal().user).await?;
    let a = open_again(&db, &handle, "a@example.com").await?;
    let b = open_again(&db, &handle, "b@example.com").await?;
    let card = xlarge_module_employees::actions::create(
        &handle,
        &owner_id,
        serde_json::from_value(serde_json::json!({ "name": "Maintenance technician" }))
            .expect("an employee"),
    )
    .await?;
    let card = xlarge_module_employees::actions::link_user(
        &handle,
        serde_json::from_value(serde_json::json!({
            "id": card.id, "version": card.version, "user": owner_id
        }))
        .expect("a link"),
    )
    .await?
    .id;
    Ok(World {
        handle,
        a,
        b,
        multi,
        card,
    })
}

async fn fill(ctx: &Ctx, world: &World, code: &str) -> Result<Filled> {
    let equipment = actions::create(
        ctx.handle(),
        serde_json::from_value(serde_json::json!({
            "code": code, "name": format!("Instrument {code}"), "meterUnit": "hours"
        }))
        .expect("an instrument"),
    )
    .await?;
    let team = teams::create_team(
        ctx.handle(),
        serde_json::from_value(serde_json::json!({ "name": format!("Team {code}") }))
            .expect("a team"),
    )
    .await?;
    teams::add_member(
        ctx.handle(),
        serde_json::from_value(serde_json::json!({
            "team": team.id, "employee": world.card
        }))
        .expect("a member"),
    )
    .await?;
    let request = actions::create_request(
        ctx.handle(),
        serde_json::from_value(serde_json::json!({
            "equipment": code, "title": format!("Repair {code}")
        }))
        .expect("a request"),
    )
    .await?;
    let plan = actions::create_plan(
        ctx.handle(),
        serde_json::from_value(serde_json::json!({
            "equipment": code, "title": format!("Plan {code}"),
            "intervalDays": 30, "nextDueOn": "2099-01-01"
        }))
        .expect("a plan"),
    )
    .await?;
    let fault = faults::report(
        ctx.handle(),
        &ctx.principal().user,
        serde_json::from_value(serde_json::json!({
            "equipment": code, "title": format!("Fault {code}"), "stopsUse": false
        }))
        .expect("a fault"),
    )
    .await?;
    meters::record(
        ctx.handle(),
        &ctx.principal().user,
        serde_json::from_value(serde_json::json!({ "id": equipment.id, "value": "10" }))
            .expect("a reading"),
    )
    .await?;
    let booking = bookings::book(
        ctx.handle(),
        &ctx.principal().user,
        Utc.with_ymd_and_hms(2026, 11, 21, 9, 0, 0).unwrap(),
        "UTC",
        serde_json::from_value(serde_json::json!({
            "id": equipment.id, "purpose": format!("Booking {code}"),
            "startsAt": "2099-01-01T10:00", "endsAt": "2099-01-01T11:00"
        }))
        .expect("a booking"),
    )
    .await?;
    world
        .handle
        .conn()
        .query(
            "CREATE maintenance_part SET company = type::record('company', $company),
                 request = type::record('maintenance_request', $request),
                 sku = 'PART', name = 'Part', qty = 1dec, shelf = 'STOCK'",
        )
        .bind(("company", equipment.company.clone()))
        .bind(("request", request.id.clone()))
        .await
        .map_err(AppError::from)?
        .check()
        .map_err(AppError::from)?;
    Ok(Filled {
        equipment: equipment.id,
        request: request.id,
        plan: plan.id,
        fault: fault.id,
        booking: booking.id,
        team: team.id,
    })
}

#[tokio::test]
async fn one_company_cannot_read_change_or_reference_anothers_equipment() -> Result<()> {
    let world = ready().await?;
    let a = fill(&world.a, &world, "EQ-A").await?;
    let b = fill(&world.b, &world, "EQ-B").await?;
    assert_eq!(
        actions::list(world.a.handle(), Page::default(), false)
            .await?
            .rows
            .len(),
        1
    );
    assert_eq!(
        actions::list(world.multi.handle(), Page::default(), false)
            .await?
            .rows
            .len(),
        2
    );
    assert_eq!(
        actions::get(world.a.handle(), &a.equipment).await?.company,
        "the"
    );
    assert_eq!(
        actions::get(world.multi.handle(), &b.equipment)
            .await?
            .company,
        "south"
    );
    assert!(actions::get(world.a.handle(), &b.equipment).await.is_err());
    assert!(
        actions::request(world.a.handle(), &b.request)
            .await
            .is_err()
    );
    assert!(actions::plan(world.a.handle(), &b.plan).await.is_err());
    assert!(faults::fault(world.a.handle(), &b.fault).await.is_err());
    assert!(
        bookings::booking(world.a.handle(), &b.booking)
            .await
            .is_err()
    );
    assert!(
        actions::create_request(
            world.a.handle(),
            serde_json::from_value(serde_json::json!({
                "equipment": "EQ-B", "title": "Stolen"
            }))
            .expect("a request"),
        )
        .await
        .is_err()
    );
    assert!(
        actions::create_plan(
            world.a.handle(),
            serde_json::from_value(serde_json::json!({
                "equipment": "EQ-B", "title": "Stolen",
                "intervalDays": 30, "nextDueOn": "2099-01-01"
            }))
            .expect("a plan"),
        )
        .await
        .is_err()
    );
    assert!(
        faults::update(
            world.a.handle(),
            serde_json::from_value(serde_json::json!({
                "id": b.fault, "version": 1, "title": "Stolen"
            }))
            .expect("a change"),
        )
        .await
        .is_err()
    );
    assert!(
        bookings::cancel(
            world.a.handle(),
            &world.a.principal().user,
            serde_json::from_value(serde_json::json!({ "id": b.booking, "version": 1 }))
                .expect("a cancellation"),
        )
        .await
        .is_err()
    );
    assert!(
        meters::record(
            world.a.handle(),
            &world.a.principal().user,
            serde_json::from_value(serde_json::json!({ "id": b.equipment, "value": "11" }))
                .expect("a reading"),
        )
        .await
        .is_err()
    );
    assert!(
        teams::add_member(
            world.a.handle(),
            serde_json::from_value(serde_json::json!({
                "team": b.team, "employee": world.card
            }))
            .expect("a member"),
        )
        .await
        .is_err()
    );
    assert!(
        meters::list(world.a.handle(), &b.equipment, Page::default())
            .await?
            .rows
            .is_empty()
    );

    let reading = world.a.handle().company_read();
    for table in TABLES {
        let mut response = reading
            .conn()
            .query(format!(
                "SELECT VALUE record::id(company ?? type::record('company', 'the')) FROM {table}"
            ))
            .await
            .map_err(AppError::from)?;
        let companies: Vec<String> = response.take(0).map_err(AppError::from)?;
        assert!(!companies.is_empty(), "{table}");
        assert!(companies.iter().all(|company| company == "the"), "{table}");
    }
    reading
        .conn()
        .query("UPDATE type::record('equipment', $id) SET name = 'Stolen', version = version + 1")
        .bind(("id", b.equipment.clone()))
        .await
        .ok();
    let mut raw_create = reading
        .conn()
        .query("CREATE equipment SET company = company:south, code = 'RAW', name = 'Raw'")
        .await
        .map_err(AppError::from)?
        .check()
        .map_err(AppError::from)?;
    let created: Vec<serde_json::Value> = raw_create.take(0).map_err(AppError::from)?;
    assert!(created.is_empty());
    assert_eq!(
        actions::get(world.b.handle(), &b.equipment).await?.name,
        "Instrument EQ-B"
    );
    Ok(())
}

#[tokio::test]
async fn old_equipment_rows_migrate_to_the_first_company() -> Result<()> {
    let world = ready().await?;
    fill(&world.a, &world, "EQ-OLD").await?;
    for (event, table) in [
        ("equipment_fault_resolving_stamps_once", "equipment_fault"),
        ("equipment_reading_is_struck_once", "equipment_reading"),
        ("equipment_booking_is_cancelled_once", "equipment_booking"),
    ] {
        world
            .handle
            .conn()
            .query(format!("REMOVE EVENT IF EXISTS {event} ON {table}"))
            .await
            .map_err(AppError::from)?
            .check()
            .map_err(AppError::from)?;
    }
    for table in TABLES {
        let versioned = !matches!(
            *table,
            "equipment_tree" | "equipment_key" | "maintenance_team_member"
        );
        let statement = if versioned {
            format!("UPDATE {table} SET company = NONE, version = version + 1")
        } else {
            format!("UPDATE {table} SET company = NONE")
        };
        world
            .handle
            .conn()
            .query(statement)
            .await
            .map_err(AppError::from)?
            .check()
            .map_err(AppError::from)?;
        world
            .handle
            .conn()
            .query(format!("REMOVE FIELD IF EXISTS company ON {table}"))
            .await
            .map_err(AppError::from)?
            .check()
            .map_err(AppError::from)?;
    }
    world
        .handle
        .conn()
        .query("UPDATE _schema_version:equipment SET fingerprint = NONE")
        .await
        .map_err(AppError::from)?
        .check()
        .map_err(AppError::from)?;
    xlarge_module_equipment::migrate(&world.handle).await?;
    for table in TABLES {
        let mut response = world
            .handle
            .conn()
            .query(format!("SELECT VALUE record::id(company) FROM {table}"))
            .await
            .map_err(AppError::from)?;
        let companies: Vec<String> = response.take(0).map_err(AppError::from)?;
        assert!(!companies.is_empty(), "{table}");
        assert!(companies.iter().all(|company| company == "the"), "{table}");
    }
    assert_eq!(
        actions::list(world.a.handle(), Page::default(), false)
            .await?
            .rows
            .len(),
        1
    );
    assert!(
        actions::list(world.b.handle(), Page::default(), false)
            .await?
            .rows
            .is_empty()
    );
    Ok(())
}
