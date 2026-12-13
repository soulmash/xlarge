//! The rules that only exist at the door: who may do what, what a caller may
//! not smuggle in, and the hourly run the seed schedules.

use serde_json::{Value, json};
use xlarge_platform::clock::Clock;
use xlarge_platform::context::Ctx;
use xlarge_platform::db::{Db, Handle, TenantId};
use xlarge_platform::error::{AppError, Result};
use xlarge_platform::files::Store;
use xlarge_platform::identity::{self, NewUser, Role};
use xlarge_platform::registry::Registry;
use xlarge_platform::{audit, jobs, tenant};

struct World {
    db: Db,
    handle: Handle,
    registry: Registry,
}

impl World {
    async fn new(clock: Clock, timezone: &str) -> Result<Self> {
        let db = Db::in_memory().await?.with_clock(clock);
        tenant::create(
            &db,
            tenant::NewTenant {
                key: "acme".into(),
                name: "Acme".into(),
                timezone: Some(timezone.into()),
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
        for module in ["employees", "equipment"] {
            xlarge_platform::entitlement::grant(
                &db,
                "acme",
                module,
                Some("for a test".into()),
                None,
            )
            .await?;
        }
        for (email, role) in [
            ("owner@acme.test", Role::Owner),
            ("operator@acme.test", Role::Operator),
            ("staff@acme.test", Role::Staff),
        ] {
            identity::create_user(
                &handle,
                NewUser {
                    email: email.into(),
                    name: format!("{role:?}"),
                    role,
                    password: Some("a long enough password".into()),
                },
            )
            .await?;
        }
        let mut registry = Registry::new();
        registry.add(xlarge_module_equipment::actions::definitions())?;
        Ok(Self {
            db,
            handle,
            registry,
        })
    }

    async fn as_(&self, who: &str) -> Result<Ctx> {
        let grant = identity::sign_in(
            &self.handle,
            &format!("{who}@acme.test"),
            "a long enough password",
        )
        .await?;
        Ctx::open(&self.db, &Store::in_memory(), "acme", &grant.token).await
    }

    async fn call(&self, ctx: &Ctx, action: &str, input: Value) -> Result<Value> {
        self.registry.call(ctx, action, input).await
    }
}

async fn requests(handle: &Handle) -> Result<i64> {
    let n: Option<i64> = handle
        .conn()
        .query("RETURN count(SELECT id FROM maintenance_request)")
        .await
        .map_err(AppError::from)?
        .take(0)
        .map_err(AppError::from)?;
    Ok(n.unwrap_or(0))
}

#[tokio::test]
async fn a_work_center_sent_to_equipment_is_refused_and_leaves_nothing_in_the_chain() -> Result<()>
{
    let world = World::new(Clock::System, "Europe/Istanbul").await?;
    let owner = world.as_("owner").await?;
    let err = world
        .call(
            &owner,
            "equipment.create",
            json!({"code": "BAL-1", "name": "Balance", "workCenter": "WC-9"}),
        )
        .await
        .expect_err("a work centre");
    assert_eq!(err.code, "action.bad_input");
    world
        .call(
            &owner,
            "equipment.create",
            json!({"code": "BAL-1", "name": "Balance"}),
        )
        .await?;
    let made = world
        .call(
            &owner,
            "equipment.create_request",
            json!({"equipment": "BAL-1", "title": "Fix"}),
        )
        .await?;
    let err = world
        .call(
            &owner,
            "equipment.update_request",
            json!({"id": made["id"], "version": made["version"], "state": "done"}),
        )
        .await
        .expect_err("a state through the general update");
    assert_eq!(err.code, "action.bad_input");
    let chain = audit::all(&world.handle).await?;
    assert!(
        !chain.iter().any(|e| e.action == "equipment.update_request"),
        "a refused write is not recorded"
    );
    assert!(!format!("{chain:?}").contains("WC-9"));
    Ok(())
}

#[tokio::test]
async fn staff_may_read_the_register_and_change_nothing() -> Result<()> {
    let world = World::new(Clock::System, "Europe/Istanbul").await?;
    let staff = world.as_("staff").await?;
    for action in ["equipment.list", "equipment.requests", "equipment.plans"] {
        world.call(&staff, action, json!({})).await?;
    }
    let err = world
        .call(
            &staff,
            "equipment.create",
            json!({"code": "BAL-1", "name": "Balance"}),
        )
        .await
        .expect_err("staff registering");
    assert_eq!(err.code, "action.not_allowed");
    let operator = world.as_("operator").await?;
    world
        .call(
            &operator,
            "equipment.create",
            json!({"code": "BAL-1", "name": "Balance"}),
        )
        .await?;
    Ok(())
}

/// `seed` declares the hourly run — outside `seed::once`, so a later build can
/// retime it — and the run raises a due plan once, as the machine. A second run
/// raises nothing.
#[tokio::test]
async fn the_hourly_run_the_seed_schedules_raises_a_due_plan_once() -> Result<()> {
    let world = World::new(
        Clock::fixed("2026-09-18T09:00:00Z").expect("an instant"),
        "Europe/Istanbul",
    )
    .await?;
    let owner = world.as_("owner").await?;
    world
        .call(
            &owner,
            "equipment.create",
            json!({"code": "BAL-1", "name": "Balance"}),
        )
        .await?;
    world
        .call(
            &owner,
            "equipment.create_plan",
            json!({"equipment": "BAL-1", "title": "Service", "intervalDays": 90,
                   "nextDueOn": "2026-09-15"}),
        )
        .await?;
    let machine = Ctx::system(&world.db, &Store::in_memory(), "acme").await?;
    for _ in 0..2 {
        jobs::run_now(&world.handle, "equipment.raise_due_requests").await?;
        jobs::tick(&machine, &world.registry, "Europe/Istanbul", "runner-1").await?;
    }
    assert_eq!(requests(&world.handle).await?, 1);
    let entry = audit::all(&world.handle)
        .await?
        .into_iter()
        .find(|e| e.action == "equipment.raise_due_requests")
        .expect("the run is in the chain");
    assert_eq!(entry.kind, "system");
    Ok(())
}

/// 21:30 UTC on the 16th is the 17th in Istanbul and still the 16th in UTC:
/// a plan due on the 17th is raised in one and not the other.
#[tokio::test]
async fn a_plan_due_today_is_raised_on_the_workspace_s_day_not_the_server_s() -> Result<()> {
    for (timezone, raised) in [("Europe/Istanbul", 1), ("UTC", 0)] {
        let world = World::new(
            Clock::fixed("2026-09-16T21:30:00Z").expect("an instant"),
            timezone,
        )
        .await?;
        let owner = world.as_("owner").await?;
        world
            .call(
                &owner,
                "equipment.create",
                json!({"code": "BAL-1", "name": "Balance"}),
            )
            .await?;
        world
            .call(
                &owner,
                "equipment.create_plan",
                json!({"equipment": "BAL-1", "title": "Service", "intervalDays": 90,
                       "nextDueOn": "2026-09-17"}),
            )
            .await?;
        let run = world
            .call(&owner, "equipment.raise_due_requests", json!({}))
            .await?;
        assert_eq!(run["raised"], raised, "{timezone}");
        let err = world
            .call(
                &owner,
                "equipment.raise_due_requests",
                json!({"onDay": "2030-01-01"}),
            )
            .await
            .expect_err("a caller naming the day");
        assert_eq!(err.code, "action.bad_input");
    }
    Ok(())
}
