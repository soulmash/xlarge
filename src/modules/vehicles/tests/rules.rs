//! Every rule this module promises (spec 114), with a test that tries to break
//! it: a plate one however written, a driver one at a time with the history
//! kept, a logbook whose odometer never goes back, an inspection's next day on
//! the month and on its manager's bell a week before, once; and another
//! workspace seeing nothing.

use rust_decimal::Decimal;
use xlarge_module_vehicles::fleet;
use xlarge_module_vehicles::model::{
    Assigning, At, NewLog, NewVehicle, OnDay, Vehicle, VehicleChange, VehicleFilter,
};
use xlarge_platform::clock::Clock;
use xlarge_platform::context::Ctx;
use xlarge_platform::db::{Db, Handle, TenantId};
use xlarge_platform::error::{AppError, Result};
use xlarge_platform::files::Store;
use xlarge_platform::identity::{self, NewUser, Role};
use xlarge_platform::tenant;

/// The readme names the schema version the manifest applies.
#[test]
fn the_readme_names_the_manifest_schema_version() {
    let manifest = xlarge_module_vehicles::manifest().expect("a manifest");
    let readme = include_str!("../README.md");
    assert!(
        readme.contains(&format!("Schema version | {}", manifest.schema_version)),
        "readme against {}",
        manifest.schema_version
    );
}

async fn workspace(db: &Db, key: &str) -> Result<Handle> {
    tenant::create(
        db,
        tenant::NewTenant {
            key: key.into(),
            name: key.into(),
            timezone: None,
            base_currency: None,
            state: None,
        },
    )
    .await?;
    for module in ["vehicles", "employees", "departments", "partners"] {
        xlarge_platform::entitlement::grant(db, key, module, None, None).await?;
    }
    let handle = db.tenant(&TenantId::parse(key)?).await?;
    identity::migrate(&handle).await?;
    xlarge_module_partners::migrate(&handle).await?;
    xlarge_module_departments::migrate(&handle).await?;
    xlarge_module_employees::migrate(&handle).await?;
    xlarge_module_vehicles::migrate(&handle).await?;
    xlarge_module_vehicles::seed(&handle).await?;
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

async fn a_card(handle: &Handle, name: &str) -> Result<String> {
    let card = xlarge_module_employees::actions::create(
        handle,
        "test",
        xlarge_module_employees::model::NewEmployee {
            name: name.into(),
            phone: None,
            position: None,
            department: None,
            manager: None,
            hired_at: None,
        },
    )
    .await?;
    Ok(card.id)
}

/// A workspace whose clock stands on a day.
async fn on(day: &str) -> Result<(Db, Handle, Ctx)> {
    let db = Db::in_memory()
        .await?
        .with_clock(Clock::fixed(&format!("{day}T09:00:00Z")).expect("an instant"));
    let handle = workspace(&db, "acme").await?;
    let manager = signed_in(&db, &handle, "acme", "mia@example.com", Role::Manager).await?;
    Ok((db, handle, manager))
}

fn d(text: &str) -> Decimal {
    Decimal::from_str_exact(text).expect("a decimal")
}

fn refused_with(found: Result<impl std::fmt::Debug>, code: &str) {
    match found {
        Err(err) => assert_eq!(err.code, code, "{err:?}"),
        Ok(answer) => panic!("expected {code}, got {answer:?}"),
    }
}

async fn a_van(ctx: &Ctx, plate: &str) -> Result<Vehicle> {
    fleet::create(
        ctx,
        NewVehicle {
            plate: plate.into(),
            make: "Fiat".into(),
            model: "Doblo".into(),
            year: 2022,
            odometer: Some(48_200),
            asset: None,
            note: None,
            capacity_kg: None,
            capacity_m3: None,
            chassis: None,
        },
    )
    .await
}

fn fuel(van: &Vehicle, odometer: i64, litres: &str, amount: &str) -> NewLog {
    NewLog {
        id: van.listed.row.id.clone(),
        version: van.listed.row.version,
        kind: "fuel".into(),
        day: Some("2026-10-02".into()),
        odometer,
        litres: Some(d(litres)),
        amount: Some(d(amount)),
        note: None,
        next_due: None,
        service_type: None,
        service_type_code: None,
    }
}

#[tokio::test]
async fn a_plate_is_one_however_it_is_written_and_a_year_makes_sense() -> Result<()> {
    let (_db, _handle, manager) = on("2026-10-01").await?;
    let van = a_van(&manager, "34 abc 123").await?;
    assert_eq!(van.listed.row.plate, "34 ABC 123");
    assert_eq!(van.listed.row.manager.as_deref(), Some("mia@example.com"));
    refused_with(a_van(&manager, "34ABC123").await, "vehicles.plate_taken");
    refused_with(
        fleet::create(
            &manager,
            NewVehicle {
                plate: "06 X 1".into(),
                make: "Ford".into(),
                model: "Transit".into(),
                year: 1800,
                odometer: None,
                asset: None,
                note: None,
                capacity_kg: None,
                capacity_m3: None,
                chassis: None,
            },
        )
        .await,
        "vehicles.bad_year",
    );
    // Assets kept nowhere: a vehicle names none.
    refused_with(
        fleet::create(
            &manager,
            NewVehicle {
                plate: "06 X 2".into(),
                make: "Ford".into(),
                model: "Transit".into(),
                year: 2020,
                odometer: None,
                asset: Some("DB-001".into()),
                note: None,
                capacity_kg: None,
                capacity_m3: None,
                chassis: None,
            },
        )
        .await,
        "vehicles.no_assets",
    );
    let found = fleet::list(
        &manager,
        VehicleFilter {
            query: Some("34abc".into()),
            ..VehicleFilter::default()
        },
    )
    .await?;
    assert_eq!(found.rows.len(), 1);
    Ok(())
}

#[tokio::test]
async fn a_vehicle_keeps_how_much_it_can_carry() -> Result<()> {
    let (_db, _handle, manager) = on("2026-10-01").await?;
    let van = fleet::create(
        &manager,
        NewVehicle {
            plate: "34 YK 17".into(),
            make: "Fiat".into(),
            model: "Doblo".into(),
            year: 2024,
            odometer: Some(1_000),
            asset: None,
            note: None,
            capacity_kg: Some(d("1500")),
            capacity_m3: Some(d("12")),
            chassis: Some("WVWZZZ3CZWE123456".into()),
        },
    )
    .await?;
    assert_eq!(van.listed.row.capacity_kg, Some(d("1500")));
    assert_eq!(van.listed.row.capacity_m3, Some(d("12")));
    assert_eq!(van.listed.row.chassis.as_deref(), Some("WVWZZZ3CZWE123456"));
    let by_chassis = fleet::list(
        &manager,
        VehicleFilter {
            query: Some("wvwzzz".into()),
            ..VehicleFilter::default()
        },
    )
    .await?;
    assert_eq!(by_chassis.rows.len(), 1);
    refused_with(
        fleet::create(
            &manager,
            NewVehicle {
                plate: "34 YK 18".into(),
                make: "Fiat".into(),
                model: "Doblo".into(),
                year: 2024,
                odometer: None,
                asset: None,
                note: None,
                capacity_kg: Some(d("0")),
                capacity_m3: None,
                chassis: None,
            },
        )
        .await,
        "vehicles.bad_capacity",
    );
    refused_with(
        fleet::create(
            &manager,
            NewVehicle {
                plate: "34 YK 19".into(),
                make: "Fiat".into(),
                model: "Doblo".into(),
                year: 2024,
                odometer: None,
                asset: None,
                note: None,
                capacity_kg: None,
                capacity_m3: None,
                chassis: Some("X".repeat(41)),
            },
        )
        .await,
        "vehicles.bad_chassis",
    );
    let changed = fleet::update(
        &manager,
        VehicleChange {
            id: van.listed.row.id.clone(),
            version: Some(van.listed.row.version),
            make: None,
            model: None,
            year: None,
            asset: None,
            manager: None,
            note: None,
            capacity_kg: Some(Some(d("2000"))),
            capacity_m3: None,
            chassis: None,
            fuel: None,
            transmission: None,
            seats: None,
            doors: None,
            colour: None,
            location: None,
            trailer_hitch: None,
            registered_on: None,
            next_driver: None,
        },
    )
    .await?;
    assert_eq!(changed.listed.row.capacity_kg, Some(d("2000")));
    assert_eq!(changed.listed.row.capacity_m3, Some(d("12")));
    assert_eq!(
        changed.listed.row.chassis.as_deref(),
        Some("WVWZZZ3CZWE123456")
    );
    let cleared = fleet::update(
        &manager,
        VehicleChange {
            id: changed.listed.row.id,
            version: Some(changed.listed.row.version),
            make: None,
            model: None,
            year: None,
            asset: None,
            manager: None,
            note: None,
            capacity_kg: Some(None),
            capacity_m3: None,
            chassis: Some(String::new()),
            fuel: None,
            transmission: None,
            seats: None,
            doors: None,
            colour: None,
            location: None,
            trailer_hitch: None,
            registered_on: None,
            next_driver: None,
        },
    )
    .await?;
    assert_eq!(cleared.listed.row.capacity_kg, None);
    assert_eq!(cleared.listed.row.capacity_m3, Some(d("12")));
    assert_eq!(cleared.listed.row.chassis, None);
    Ok(())
}

#[tokio::test]
async fn a_driver_is_one_at_a_time_and_the_history_keeps_them_all() -> Result<()> {
    let (_db, handle, manager) = on("2026-10-01").await?;
    let ada = a_card(&handle, "Ada Lovelace").await?;
    let ben = a_card(&handle, "Ben Okri").await?;
    let van = a_van(&manager, "34 ABC 123").await?;
    let with_ada = fleet::set_driver(
        &manager,
        Assigning {
            id: van.listed.row.id.clone(),
            version: van.listed.row.version,
            employee: ada.clone(),
            day: Some("2026-09-01".into()),
        },
    )
    .await?;
    assert_eq!(with_ada.listed.driver_name.as_deref(), Some("Ada Lovelace"));
    refused_with(
        fleet::set_driver(
            &manager,
            Assigning {
                id: van.listed.row.id.clone(),
                version: van.listed.row.version,
                employee: ben.clone(),
                day: None,
            },
        )
        .await,
        "vehicles.stale",
    );
    let with_ben = fleet::set_driver(
        &manager,
        Assigning {
            id: van.listed.row.id.clone(),
            version: with_ada.listed.row.version,
            employee: ben.clone(),
            day: Some("2026-10-01".into()),
        },
    )
    .await?;
    assert_eq!(with_ben.drivers.len(), 2);
    assert_eq!(
        with_ben.drivers[1].row.until_day.as_deref(),
        Some("2026-10-01")
    );
    assert_eq!(with_ben.drivers[0].row.until_day, None);
    let none = fleet::clear_driver(
        &manager,
        OnDay {
            id: van.listed.row.id.clone(),
            version: with_ben.listed.row.version,
            day: Some("2026-10-05".into()),
        },
    )
    .await?;
    assert!(!none.driven);
    assert!(none.drivers.iter().all(|one| one.row.until_day.is_some()));
    Ok(())
}

#[tokio::test]
async fn the_odometer_never_goes_back_and_the_logbook_keeps_what_was_written() -> Result<()> {
    let (_db, handle, manager) = on("2026-10-01").await?;
    let van = a_van(&manager, "34 ABC 123").await?;
    let van = fleet::add_log(&manager, fuel(&van, 48_650, "42.5", "1950")).await?;
    let van = fleet::add_log(&manager, fuel(&van, 49_100, "40", "1840.50")).await?;
    let van = fleet::add_log(&manager, fuel(&van, 49_100, "5", "230")).await?;
    assert_eq!(van.listed.row.odometer, 49_100);
    assert_eq!(van.logs.len(), 3);
    assert_eq!(van.litres, d("87.5"));
    assert_eq!(van.spent, d("4020.50"));
    refused_with(
        fleet::add_log(&manager, fuel(&van, 49_000, "10", "460")).await,
        "vehicles.odometer_back",
    );
    // Nor past the code: the row refuses it, and the logbook is never changed.
    refused_with(
        handle
            .guarded(
                "UPDATE type::record('vehicle', $id) SET odometer = 100, version = version + 1;",
            )
            .bind("id", &van.listed.row.id)
            .run()
            .await
            .map(|_| ()),
        "vehicles.odometer_back",
    );
    refused_with(
        handle
            .guarded("DELETE vehicle_log;")
            .run()
            .await
            .map(|_| ()),
        "vehicles.log_kept",
    );
    let mut no_litres = fuel(&van, 49_200, "1", "1");
    no_litres.litres = None;
    refused_with(
        fleet::add_log(&manager, no_litres).await,
        "vehicles.litres_needed",
    );
    // Moves only from the state they name.
    refused_with(
        fleet::back(
            &manager,
            At {
                id: van.listed.row.id.clone(),
                version: van.listed.row.version,
            },
        )
        .await,
        "vehicles.not_now",
    );
    let away = fleet::to_service(
        &manager,
        At {
            id: van.listed.row.id.clone(),
            version: van.listed.row.version,
        },
    )
    .await?;
    assert!(away.in_service);
    Ok(())
}

/// Eight writes from the version the caller first read leave one log. A later
/// write that read the new version may use the same odometer again.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_log_from_a_stale_reading_does_not_land_twice() -> Result<()> {
    let (_db, _handle, manager) = on("2026-10-01").await?;
    let van = a_van(&manager, "34 ABC 123").await?;
    let input = fuel(&van, 48_650, "10", "400");
    let mut tasks = Vec::new();
    for _ in 0..8 {
        let ctx = manager.clone();
        let input = input.clone();
        tasks.push(tokio::spawn(async move {
            fleet::add_log(&ctx, input).await.map(|_| ())
        }));
    }
    let mut won = 0;
    for task in tasks {
        match task.await.expect("a writer panicked") {
            Ok(()) => won += 1,
            Err(err) => assert_eq!(err.code, "vehicles.stale", "{err:?}"),
        }
    }
    assert_eq!(won, 1);
    let kept = fleet::vehicle(&manager, &van.listed.row.id).await?;
    assert_eq!(kept.logs.len(), 1);
    assert_eq!(kept.spent, d("400"));
    let again = fleet::add_log(&manager, fuel(&kept, 48_650, "5", "230")).await?;
    assert_eq!(again.logs.len(), 2);
    assert_eq!(again.spent, d("630"));
    Ok(())
}

#[tokio::test]
async fn an_inspection_is_on_the_month_and_rings_its_manager_a_week_before_once() -> Result<()> {
    // Inspected on the 1st of October, the next due on the 15th.
    let (db, handle, manager) = on("2026-10-01").await?;
    let van = a_van(&manager, "34 ABC 123").await?;
    let van = fleet::add_log(
        &manager,
        NewLog {
            id: van.listed.row.id.clone(),
            version: van.listed.row.version,
            kind: "inspection".into(),
            day: Some("2026-10-01".into()),
            odometer: 48_300,
            litres: None,
            amount: Some(d("900")),
            note: None,
            next_due: Some("2026-10-15".into()),
            service_type: None,
            service_type_code: None,
        },
    )
    .await?;
    assert_eq!(
        van.listed.row.next_inspection.as_deref(),
        Some("2026-10-15")
    );
    let month = fleet::calendar(
        &manager,
        xlarge_platform::calendar::range(
            serde_json::json!({ "from": "2026-10-01", "to": "2026-10-31" }),
        )?,
    )
    .await?;
    assert_eq!(month["rows"].as_array().map(Vec::len), Some(1), "{month}");
    assert_eq!(month["rows"][0]["day"], "2026-10-15");

    let told = |handle: Handle, user: String| async move {
        let mut found = handle
            .conn()
            .query("SELECT VALUE code FROM notification WHERE user = $user")
            .bind(("user", user))
            .await
            .map_err(AppError::from)?;
        let codes: Vec<String> = found.take(0).map_err(AppError::from)?;
        Ok::<_, AppError>(codes)
    };
    // On the 1st, two weeks before: nothing.
    xlarge_platform::notify::evaluate(&manager).await?;
    assert!(
        told(handle.clone(), manager.actor().to_string())
            .await?
            .is_empty()
    );

    // On the 8th, a week before: the manager is told, once however often the
    // rules are run.
    let later = db.with_clock(Clock::fixed("2026-10-08T09:00:00Z").expect("an instant"));
    let grant = identity::sign_in(&handle, "mia@example.com", "a long enough password").await?;
    let manager_later = Ctx::open(&later, &Store::in_memory(), "acme", &grant.token).await?;
    xlarge_platform::notify::evaluate(&manager_later).await?;
    xlarge_platform::notify::evaluate(&manager_later).await?;
    assert_eq!(
        told(handle.clone(), manager.actor().to_string()).await?,
        vec!["vehicles.alert.inspection_due"]
    );
    let listed = fleet::list(&manager_later, VehicleFilter::default()).await?;
    assert_eq!(listed.rows[0].standing, "due");
    Ok(())
}

// invariant 997
#[tokio::test]
async fn one_workspaces_vehicles_are_another_workspaces_never() -> Result<()> {
    let (db, _handle, manager) = on("2026-10-01").await?;
    let van = a_van(&manager, "34 ABC 123").await?;
    let other = workspace(&db, "globex").await?;
    let stranger = signed_in(&db, &other, "globex", "sam@example.com", Role::Owner).await?;
    refused_with(
        fleet::vehicle(&stranger, &van.listed.row.id).await,
        "vehicles.no_such_vehicle",
    );
    assert!(
        fleet::list(&stranger, VehicleFilter::default())
            .await?
            .rows
            .is_empty()
    );
    refused_with(
        fleet::to_service(
            &stranger,
            At {
                id: van.listed.row.id.clone(),
                version: van.listed.row.version,
            },
        )
        .await,
        "vehicles.no_such_vehicle",
    );
    // The same plate is theirs to use.
    a_van(&stranger, "34 ABC 123").await?;
    Ok(())
}

#[tokio::test]
async fn the_vehicle_card_keeps_fuel_seats_and_the_next_driver() -> Result<()> {
    let (_db, handle, manager) = on("2026-11-17").await?;
    let ada = a_card(&handle, "Ada Lovelace").await?;
    let van = a_van(&manager, "34 CD 456").await?;
    assert_eq!(van.listed.row.fuel, None);
    assert!(!van.listed.row.trailer_hitch);
    assert_eq!(van.listed.next_driver_name, None);
    let changed: VehicleChange = serde_json::from_value(serde_json::json!({
        "id": van.listed.row.id,
        "version": van.listed.row.version,
        "fuel": "diesel",
        "transmission": "manual",
        "seats": 5,
        "doors": 4,
        "colour": "White",
        "location": "North garage",
        "trailerHitch": true,
        "registeredOn": "2026-11-17",
        "nextDriver": ada,
    }))
    .expect("a card");
    let card = fleet::update(&manager, changed).await?;
    assert_eq!(card.listed.row.fuel.as_deref(), Some("diesel"));
    assert_eq!(card.listed.row.transmission.as_deref(), Some("manual"));
    assert_eq!(card.listed.row.seats, Some(5));
    assert_eq!(card.listed.row.doors, Some(4));
    assert_eq!(card.listed.row.colour.as_deref(), Some("White"));
    assert_eq!(card.listed.row.location.as_deref(), Some("North garage"));
    assert!(card.listed.row.trailer_hitch);
    assert_eq!(card.listed.row.registered_on.as_deref(), Some("2026-11-17"));
    assert_eq!(
        card.listed.next_driver_name.as_deref(),
        Some("Ada Lovelace")
    );
    refused_with(
        fleet::update(
            &manager,
            serde_json::from_value(serde_json::json!({
                "id": card.listed.row.id,
                "version": card.listed.row.version,
                "fuel": "steam",
            }))
            .expect("a change"),
        )
        .await,
        "vehicles.bad_fuel",
    );
    let kept = fleet::vehicle(&manager, &card.listed.row.id).await?;
    assert_eq!(kept.listed.row.fuel.as_deref(), Some("diesel"));
    Ok(())
}
