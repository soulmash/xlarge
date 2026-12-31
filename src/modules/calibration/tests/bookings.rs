//! An instrument's bookings and its calibration (spec 034): where calibration
//! is granted, a booking that starts on a day the lock denies is refused with
//! the lock's code and due day; an instrument never put under calibration is
//! booked; and without calibration no check runs. A due day falling inside a
//! coming booking is warned of, and refuses nothing.

use serde_json::{Value, json};
use xlarge_platform::clock::Clock;
use xlarge_platform::context::Ctx;
use xlarge_platform::db::{Db, Handle, TenantId};
use xlarge_platform::error::{AppError, Result};
use xlarge_platform::files::Store;
use xlarge_platform::identity::{self, NewUser, Role};
use xlarge_platform::registry::Registry;
use xlarge_platform::tenant;

const PASSWORD: &str = "a long enough password";

struct World {
    db: Db,
    handle: Handle,
    registry: Registry,
    calibration: bool,
}

impl World {
    /// 09:00 on 9 October 2026 in Istanbul; calibration granted or not.
    async fn new(calibration: bool) -> Result<Self> {
        let db = Db::in_memory()
            .await?
            .with_clock(Clock::fixed("2026-10-09T06:00:00Z").expect("an instant"));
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
        let handle = db.tenant(&TenantId::parse("acme")?).await?;
        identity::migrate(&handle).await?;
        xlarge_module_departments::migrate(&handle).await?;
        xlarge_module_employees::migrate(&handle).await?;
        xlarge_module_equipment::migrate(&handle).await?;
        xlarge_module_equipment::seed(&handle).await?;
        xlarge_module_calibration::migrate(&handle).await?;
        xlarge_module_calibration::seed(&handle).await?;
        for module in ["employees", "equipment", "calibration"] {
            xlarge_platform::entitlement::grant(&db, "acme", module, None, None).await?;
        }
        for (email, role) in [
            ("owner@acme.test", Role::Owner),
            ("operator@acme.test", Role::Operator),
        ] {
            identity::create_user(
                &handle,
                NewUser {
                    email: email.into(),
                    name: format!("{role:?}"),
                    role,
                    password: Some(PASSWORD.into()),
                },
            )
            .await?;
        }
        let mut registry = Registry::new();
        registry.add(xlarge_module_equipment::actions::definitions())?;
        registry.add(xlarge_module_calibration::actions::definitions())?;
        registry.add_hooks(xlarge_module_calibration::hooks::definitions())?;
        Ok(Self {
            db,
            handle,
            registry,
            calibration,
        })
    }

    /// Takes calibration away, for the workspace that is not granted it: its
    /// programmes stay, as rows do.
    async fn settle(&self) -> Result<()> {
        if !self.calibration {
            xlarge_platform::entitlement::revoke(&self.db, "acme", "calibration").await?;
        }
        Ok(())
    }

    async fn as_(&self, who: &str) -> Result<Ctx> {
        let grant = identity::sign_in(&self.handle, &format!("{who}@acme.test"), PASSWORD).await?;
        Ctx::open(&self.db, &Store::in_memory(), "acme", &grant.token).await
    }

    async fn call(&self, ctx: &Ctx, action: &str, input: Value) -> Result<Value> {
        self.registry.call(ctx, action, input).await
    }

    /// An instrument; answers its id.
    async fn instrument(&self, code: &str) -> Result<String> {
        let owner = self.as_("owner").await?;
        let made = self
            .call(
                &owner,
                "equipment.create",
                json!({ "code": code, "name": code }),
            )
            .await?;
        Ok(made["id"].as_str().expect("an id").to_string())
    }

    /// Put under calibration with a reading of this outcome.
    async fn calibrated(
        &self,
        code: &str,
        calibrated: &str,
        due: &str,
        outcome: &str,
    ) -> Result<()> {
        let owner = self.as_("owner").await?;
        self.call(
            &owner,
            "calibration.enrol",
            json!({ "equipment": code, "intervalDays": 365 }),
        )
        .await?;
        self.call(
            &owner,
            "calibration.record",
            json!({ "equipment": code, "calibratedOn": calibrated, "dueOn": due, "outcome": outcome }),
        )
        .await?;
        Ok(())
    }

    async fn book(&self, id: &str, from: &str, to: &str) -> Result<Value> {
        let operator = self.as_("operator").await?;
        self.call(
            &operator,
            "equipment.book",
            json!({ "id": id, "startsAt": from, "endsAt": to, "purpose": "Sample 2451" }),
        )
        .await
    }
}

fn refused(outcome: Result<Value>, why: &str) -> AppError {
    match outcome {
        Ok(value) => panic!("{why}: it went through: {value}"),
        Err(err) => err,
    }
}

/// With calibration granted, a booking that starts after the due day is
/// refused with the lock's code and due day; one starting on the due day and
/// running past it is booked; an instrument never enrolled is booked.
#[tokio::test]
async fn a_booking_starts_on_a_day_its_instrument_is_in_calibration() -> Result<()> {
    let world = World::new(true).await?;
    let hplc = world.instrument("HPLC-1").await?;
    world
        .calibrated("HPLC-1", "2025-10-15", "2026-10-15", "pass")
        .await?;
    // 00:30 on the 16th in Istanbul is still the 15th in UTC: the day is the
    // workspace's.
    let err = refused(
        world
            .book(&hplc, "2026-10-16T00:30", "2026-10-16T02:00")
            .await,
        "a booking that starts after the due day",
    );
    assert_eq!(err.code, "calibration.overdue");
    assert_eq!(err.field.as_deref(), Some("startsAt"));
    // The same from the bookings screen, which names the instrument by code.
    let operator = world.as_("operator").await?;
    let by_code = refused(
        world
            .call(
                &operator,
                "equipment.book",
                json!({ "equipment": "hplc-1", "startsAt": "2026-10-17T10:00",
                        "endsAt": "2026-10-17T12:00", "purpose": "Sample 2452" }),
            )
            .await,
        "booked by code after the due day",
    );
    assert_eq!(by_code.code, "calibration.overdue");
    assert_eq!(
        err.params.get("dueOn").map(String::as_str),
        Some("2026-10-15")
    );
    // On the due day itself, and running past it: booked, and warned of.
    world
        .book(&hplc, "2026-10-15T16:00", "2026-10-16T10:00")
        .await?;
    // An instrument nobody put under calibration is booked.
    let oven = world.instrument("OVEN-1").await?;
    world
        .book(&oven, "2026-10-20T10:00", "2026-10-20T12:00")
        .await?;
    // One whose calibration failed is refused, with its code.
    let gc = world.instrument("GC-1").await?;
    world
        .calibrated("GC-1", "2026-10-01", "2027-10-01", "fail")
        .await?;
    let err = refused(
        world
            .book(&gc, "2026-10-10T10:00", "2026-10-10T12:00")
            .await,
        "a failed calibration",
    );
    assert_eq!(err.code, "calibration.failed");
    Ok(())
}

/// Without calibration granted, no check runs: the same overdue instrument is
/// booked, and result entry's lock stays the gate for a measurement.
#[tokio::test]
async fn without_calibration_no_check_runs() -> Result<()> {
    let world = World::new(false).await?;
    let hplc = world.instrument("HPLC-1").await?;
    world
        .calibrated("HPLC-1", "2025-10-15", "2026-10-15", "pass")
        .await?;
    world.settle().await?;
    world
        .book(&hplc, "2026-10-16T10:00", "2026-10-16T12:00")
        .await?;
    Ok(())
}

/// A booking during which the calibration falls due is warned of, on the
/// bookings screen, and nothing is refused; one that ends by the due day, one
/// whose instrument is not under calibration and a cancelled one are not.
#[tokio::test]
async fn a_due_day_inside_a_coming_booking_is_warned_of() -> Result<()> {
    let world = World::new(true).await?;
    let hplc = world.instrument("HPLC-1").await?;
    let oven = world.instrument("OVEN-1").await?;
    world
        .calibrated("HPLC-1", "2025-10-15", "2026-10-15", "pass")
        .await?;
    let across = world
        .book(&hplc, "2026-10-14T10:00", "2026-10-16T10:00")
        .await?;
    // Ends at midnight going into the 16th: its last day is the 15th, the due
    // day itself, which is still in date.
    let second = world.instrument("HPLC-2").await?;
    world
        .calibrated("HPLC-2", "2025-10-15", "2026-10-15", "pass")
        .await?;
    world
        .book(&second, "2026-10-15T10:00", "2026-10-16T00:00")
        .await?;
    world
        .book(&oven, "2026-10-14T10:00", "2026-10-18T10:00")
        .await?;
    let gone = world
        .book(&hplc, "2026-10-12T10:00", "2026-10-13T10:00")
        .await?;
    let operator = world.as_("operator").await?;
    world
        .call(
            &operator,
            "equipment.cancel_booking",
            json!({ "id": gone["id"], "version": gone["version"] }),
        )
        .await?;
    let warned = world
        .call(&operator, "calibration.due_in_bookings", json!({}))
        .await?;
    let warned = warned.as_array().expect("a list");
    assert_eq!(warned.len(), 1, "{warned:?}");
    assert_eq!(warned[0]["id"], across["id"]);
    assert_eq!(warned[0]["equipment"], "HPLC-1");
    assert_eq!(warned[0]["dueOn"], "2026-10-15");
    Ok(())
}

/// Every booking of the coming thirty days is weighed: 200 that cross nothing
/// begin at one moment, and the one after them that crosses its due day is
/// still warned of.
#[tokio::test]
async fn a_booking_behind_two_hundred_others_is_warned_of() -> Result<()> {
    let world = World::new(true).await?;
    let hplc = world.instrument("HPLC-1").await?;
    world
        .calibrated("HPLC-1", "2025-10-15", "2026-10-15", "pass")
        .await?;
    world
        .handle
        .conn()
        .query(
            "LET $who = (SELECT VALUE id FROM ONLY app_user LIMIT 1);
             FOR $at IN 0..200 {
                 LET $made = (CREATE ONLY equipment SET
                     code = 'OVEN-' + <string> $at, name = 'Oven' RETURN VALUE id);
                 CREATE equipment_booking SET equipment = $made, purpose = 'Harmless',
                     starts_at = d'2026-10-12T07:00:00Z', ends_at = d'2026-10-12T08:00:00Z',
                     booked_by = $who;
             };",
        )
        .await?
        .check()?;
    let across = world
        .book(&hplc, "2026-10-14T10:00", "2026-10-16T10:00")
        .await?;
    let coming = xlarge_module_equipment::published::coming_bookings(
        &world.handle,
        "2026-10-09T06:00:00Z".parse().expect("an instant"),
        "2026-11-08T06:00:00Z".parse().expect("an instant"),
    )
    .await?;
    let ids: std::collections::BTreeSet<&str> = coming.iter().map(|one| one.id.as_str()).collect();
    assert_eq!((coming.len(), ids.len()), (201, 201), "each of them once");
    let operator = world.as_("operator").await?;
    let warned = world
        .call(&operator, "calibration.due_in_bookings", json!({}))
        .await?;
    let warned = warned.as_array().expect("a list");
    assert_eq!(warned.len(), 1, "{warned:?}");
    assert_eq!(warned[0]["id"], across["id"]);
    Ok(())
}

/// A booking that ends half a second past midnight has begun the new day, and
/// is judged by it.
#[tokio::test]
async fn a_booking_ending_just_past_midnight_is_judged_by_the_new_day() -> Result<()> {
    let world = World::new(true).await?;
    let hplc = world.instrument("HPLC-1").await?;
    world
        .calibrated("HPLC-1", "2025-10-15", "2026-10-15", "pass")
        .await?;
    let past = world
        .book(&hplc, "2026-10-15T10:00", "2026-10-15T21:00:00.500Z")
        .await?;
    let operator = world.as_("operator").await?;
    let warned = world
        .call(&operator, "calibration.due_in_bookings", json!({}))
        .await?;
    let warned = warned.as_array().expect("a list");
    assert_eq!(warned.len(), 1, "{warned:?}");
    assert_eq!(warned[0]["id"], past["id"]);
    Ok(())
}
