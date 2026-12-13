//! Faults (spec 034): anybody signed in reports one, the people who look
//! after the instruments see it, open or link its work and resolve it.
//! Through the registry, as a screen calls it, so the reporter is the session.

use serde_json::{Value, json};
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
    key: String,
    handle: Handle,
    registry: Registry,
}

impl World {
    async fn new() -> Result<Self> {
        let db = Db::in_memory().await?;
        Self::on(db, "acme").await
    }

    async fn on(db: Db, key: &str) -> Result<Self> {
        tenant::create(
            &db,
            tenant::NewTenant {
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
        xlarge_module_departments::migrate(&handle).await?;
        xlarge_module_employees::migrate(&handle).await?;
        xlarge_module_equipment::migrate(&handle).await?;
        xlarge_module_equipment::seed(&handle).await?;
        for module in ["employees", "equipment"] {
            xlarge_platform::entitlement::grant(&db, key, module, None, None).await?;
        }
        for (who, role) in [
            ("owner", Role::Owner),
            ("manager", Role::Manager),
            ("operator", Role::Operator),
            ("staff", Role::Staff),
        ] {
            identity::create_user(
                &handle,
                NewUser {
                    email: format!("{who}@{key}.test"),
                    name: who.into(),
                    role,
                    password: Some(PASSWORD.into()),
                },
            )
            .await?;
        }
        let mut registry = Registry::new();
        registry.add(xlarge_module_equipment::actions::definitions())?;
        Ok(Self {
            db,
            key: key.to_string(),
            handle,
            registry,
        })
    }

    async fn as_(&self, who: &str) -> Result<Ctx> {
        let key = &self.key;
        let grant = identity::sign_in(&self.handle, &format!("{who}@{key}.test"), PASSWORD).await?;
        Ctx::open(&self.db, &Store::in_memory(), key, &grant.token).await
    }

    async fn call(&self, ctx: &Ctx, action: &str, input: Value) -> Result<Value> {
        self.registry.call(ctx, action, input).await
    }

    async fn instrument(&self, code: &str) -> Result<Value> {
        let owner = self.as_("owner").await?;
        self.call(
            &owner,
            "equipment.create",
            json!({ "code": code, "name": code }),
        )
        .await
    }

    async fn id_of(&self, who: &str) -> Result<String> {
        let key = &self.key;
        Ok(
            identity::get_user(&self.handle, &format!("{who}@{key}.test"))
                .await?
                .id,
        )
    }
}

fn refused(outcome: Result<Value>, why: &str) -> AppError {
    match outcome {
        Ok(value) => panic!("{why}: it went through: {value}"),
        Err(err) => err,
    }
}

// invariant 921
/// Anybody signed in reports a fault, staff included; it is born reported,
/// its reporter the session; no input sets its state, request, stamp or
/// reporter; and an edit writes only what it names (invariant 921).
#[tokio::test]
async fn anybody_reports_a_fault_and_the_session_is_its_reporter() -> Result<()> {
    let world = World::new().await?;
    world.instrument("PUMP-1").await?;
    let staff = world.as_("staff").await?;
    let fault = world
        .call(
            &staff,
            "equipment.report_fault",
            json!({ "title": "It leaks", "equipment": "PUMP-1", "stopsUse": true }),
        )
        .await?;
    assert_eq!(fault["state"], "reported");
    assert_eq!(fault["severity"], "medium");
    assert_eq!(fault["stopsUse"], true);
    assert_eq!(fault["reporter"], world.id_of("staff").await?);
    for smuggled in [
        json!({ "title": "x", "state": "resolved" }),
        json!({ "title": "x", "reporter": "someone" }),
        json!({ "title": "x", "request": "r" }),
    ] {
        let err = refused(
            world.call(&staff, "equipment.report_fault", smuggled).await,
            "a key the form does not send",
        );
        assert_eq!(err.code, "action.bad_input");
    }
    // A fault written by hand in any state but reported is refused.
    let err = world
        .handle
        .guarded(
            "CREATE equipment_fault SET title = 'x', state = 'acknowledged',
                 reporter = type::record('app_user', 'nobody')",
        )
        .run()
        .await
        .err()
        .expect("born acknowledged is refused");
    assert_eq!(err.code, "equipment.fault_born_reported");
    // Staff may not triage.
    let err = refused(
        world
            .call(
                &staff,
                "equipment.acknowledge_fault",
                json!({ "id": fault["id"], "version": fault["version"] }),
            )
            .await,
        "staff triaging",
    );
    assert_eq!(err.code, "action.not_allowed");

    // An edit writes only the fields named, never the state.
    let operator = world.as_("operator").await?;
    let edited = world
        .call(
            &operator,
            "equipment.update_fault",
            json!({ "id": fault["id"], "version": fault["version"], "severity": "critical" }),
        )
        .await?;
    assert_eq!(edited["severity"], "critical");
    assert_eq!(edited["title"], "It leaks");
    assert_eq!(edited["equipment"], "PUMP-1");
    assert_eq!(edited["state"], "reported");
    let err = refused(
        world
            .call(
                &operator,
                "equipment.update_fault",
                json!({ "id": fault["id"], "version": edited["version"], "state": "resolved" }),
            )
            .await,
        "a state through the edit",
    );
    assert_eq!(err.code, "action.bad_input");
    Ok(())
}

// invariant 955 1053
/// A fault moves only along its transitions; a move from a state it has left
/// changes nothing; resolving stamps the instant once and tells the reporter;
/// a resolved fault takes no edit, link or move (invariants 955, 1053).
#[tokio::test]
async fn a_fault_moves_along_its_transitions_and_resolved_is_closed() -> Result<()> {
    let world = World::new().await?;
    world.instrument("PUMP-1").await?;
    let staff = world.as_("staff").await?;
    let operator = world.as_("operator").await?;
    let fault = world
        .call(
            &staff,
            "equipment.report_fault",
            json!({ "title": "It leaks", "equipment": "PUMP-1" }),
        )
        .await?;
    assert_eq!(fault["acknowledgeable"], true);
    assert_eq!(fault["startable"], false);

    // Reported cannot start before it is seen.
    let err = refused(
        world
            .call(
                &operator,
                "equipment.start_fault",
                json!({ "id": fault["id"], "version": fault["version"] }),
            )
            .await,
        "work begun on a fault nobody saw",
    );
    assert_eq!(err.code, "equipment.fault_cannot_move");
    let seen = world
        .call(
            &operator,
            "equipment.acknowledge_fault",
            json!({ "id": fault["id"], "version": fault["version"] }),
        )
        .await?;
    assert_eq!(seen["state"], "acknowledged");
    // Seen again from where it was: it has moved on.
    let err = refused(
        world
            .call(
                &operator,
                "equipment.acknowledge_fault",
                json!({ "id": fault["id"], "version": seen["version"] }),
            )
            .await,
        "seen twice",
    );
    assert_eq!(err.code, "equipment.fault_cannot_move");
    let begun = world
        .call(
            &operator,
            "equipment.start_fault",
            json!({ "id": fault["id"], "version": seen["version"] }),
        )
        .await?;
    assert_eq!(begun["state"], "in_progress");
    assert!(begun["resolvedAt"].is_null());

    let resolved = world
        .call(
            &operator,
            "equipment.resolve_fault",
            json!({ "id": fault["id"], "version": begun["version"], "resolution": "New seal" }),
        )
        .await?;
    assert_eq!(resolved["state"], "resolved");
    assert_eq!(resolved["resolution"], "New seal");
    assert!(resolved["resolvedAt"].is_string());
    assert_eq!(resolved["open"], false);

    // Its reporter is told.
    let told =
        xlarge_platform::notify::unread(&world.handle, &world.id_of("staff").await?, Role::Staff)
            .await?;
    assert!(
        told.iter()
            .any(|n| n.code == "equipment.notice.fault_resolved"),
        "{told:?}"
    );

    // Closed: no edit, no move, no link, whoever writes.
    for (action, input) in [
        (
            "equipment.update_fault",
            json!({ "id": fault["id"], "version": resolved["version"], "title": "Again" }),
        ),
        (
            "equipment.resolve_fault",
            json!({ "id": fault["id"], "version": resolved["version"] }),
        ),
        (
            "equipment.fault_request",
            json!({ "id": fault["id"], "version": resolved["version"] }),
        ),
    ] {
        let err = refused(
            world.call(&operator, action, input).await,
            "a change to a resolved fault",
        );
        assert_eq!(err.code, "equipment.fault_closed", "{action}");
    }
    let err = world
        .handle
        .guarded("UPDATE equipment_fault SET equipment = NONE, version = version + 1")
        .run()
        .await
        .err()
        .expect("a resolved fault changed by hand is refused");
    assert_eq!(err.code, "equipment.fault_closed");
    Ok(())
}

// invariant 938 939
/// A fault names an instrument of this workspace in use, or none; its work is
/// opened from it in one write — a corrective request with the priority its
/// severity maps to, linked, and the fault seen — or it is put with an open
/// request for its own instrument; two faults may share one request
/// (invariants 938, 939).
#[tokio::test]
async fn a_fault_and_the_work_that_fixes_it() -> Result<()> {
    let world = World::new().await?;
    world.instrument("PUMP-1").await?;
    world.instrument("PUMP-2").await?;
    let old = world.instrument("OLD-1").await?;
    let owner = world.as_("owner").await?;
    world
        .call(
            &owner,
            "equipment.archive",
            json!({ "id": old["id"], "version": old["version"] }),
        )
        .await?;
    let staff = world.as_("staff").await?;
    let operator = world.as_("operator").await?;

    let err = refused(
        world
            .call(
                &staff,
                "equipment.report_fault",
                json!({ "title": "x", "equipment": "OLD-1" }),
            )
            .await,
        "an instrument put away",
    );
    assert_eq!(err.code, "equipment.instrument_archived");
    let err = refused(
        world
            .call(
                &staff,
                "equipment.report_fault",
                json!({ "title": "x", "equipment": "NOPE" }),
            )
            .await,
        "an instrument nobody registered",
    );
    assert_eq!(err.code, "equipment.no_such_equipment");

    // A leaking tap names no instrument, and so opens no work.
    let tap = world
        .call(
            &staff,
            "equipment.report_fault",
            json!({ "title": "The tap drips", "location": "Lab 2" }),
        )
        .await?;
    assert_eq!(tap["requestable"], false);
    let err = refused(
        world
            .call(
                &operator,
                "equipment.fault_request",
                json!({ "id": tap["id"], "version": tap["version"] }),
            )
            .await,
        "work for no instrument",
    );
    assert_eq!(err.code, "equipment.fault_needs_an_instrument");

    let first = world
        .call(
            &staff,
            "equipment.report_fault",
            json!({ "title": "The pump stops", "equipment": "PUMP-1", "severity": "critical" }),
        )
        .await?;
    let opened = world
        .call(
            &operator,
            "equipment.fault_request",
            json!({ "id": first["id"], "version": first["version"] }),
        )
        .await?;
    assert_eq!(opened["state"], "acknowledged", "seen when its work opens");
    assert_eq!(opened["requestState"], "new");
    assert_eq!(opened["requestTitle"], "The pump stops");
    let request = xlarge_module_equipment::actions::request(
        &world.handle,
        opened["request"].as_str().expect("a request"),
    )
    .await?;
    assert_eq!(request.priority, "urgent");
    assert_eq!(request.kind, "corrective");
    assert_eq!(request.equipment, "PUMP-1");
    // Opened once.
    let err = refused(
        world
            .call(
                &operator,
                "equipment.fault_request",
                json!({ "id": first["id"], "version": opened["version"] }),
            )
            .await,
        "a second request",
    );
    assert_eq!(err.code, "equipment.fault_linked_already");

    // A second person reporting the same pump: put with the same work.
    let second = world
        .call(
            &staff,
            "equipment.report_fault",
            json!({ "title": "Pump is loud", "equipment": "PUMP-1" }),
        )
        .await?;
    let linked = world
        .call(
            &operator,
            "equipment.link_fault",
            json!({ "id": second["id"], "version": second["version"], "request": opened["request"] }),
        )
        .await?;
    assert_eq!(linked["request"], opened["request"]);

    // Not with another instrument's work, and not with finished work.
    let other = world
        .call(
            &staff,
            "equipment.report_fault",
            json!({ "title": "Pump two hums", "equipment": "PUMP-2" }),
        )
        .await?;
    let err = refused(
        world
            .call(
                &operator,
                "equipment.link_fault",
                json!({ "id": other["id"], "version": other["version"], "request": opened["request"] }),
            )
            .await,
        "another instrument's work",
    );
    assert_eq!(err.code, "equipment.fault_request_of_another_instrument");
    let done = world
        .call(
            &operator,
            "equipment.create_request",
            json!({ "equipment": "PUMP-2", "title": "Old job" }),
        )
        .await?;
    world
        .call(
            &operator,
            "equipment.move_request",
            json!({ "id": done["id"], "state": "cancelled" }),
        )
        .await?;
    let err = refused(
        world
            .call(
                &operator,
                "equipment.link_fault",
                json!({ "id": other["id"], "version": other["version"], "request": done["id"] }),
            )
            .await,
        "work that is over",
    );
    assert_eq!(err.code, "equipment.fault_request_closed");
    // And a linked fault does not change instrument away from its work.
    let err = refused(
        world
            .call(
                &operator,
                "equipment.update_fault",
                json!({ "id": second["id"], "version": linked["version"], "equipment": "PUMP-2" }),
            )
            .await,
        "moving a linked fault",
    );
    assert_eq!(err.code, "equipment.fault_request_of_another_instrument");
    Ok(())
}

// invariant 990
/// One workspace's faults are nobody else's: not listed, not read, and not
/// linked to the other's work (invariants 986, 987, 990).
#[tokio::test]
async fn one_workspace_s_faults_are_nobody_else_s() -> Result<()> {
    let db = Db::in_memory().await?;
    let acme = World::on(db.clone(), "acme").await?;
    let globex = World::on(db, "globex").await?;
    acme.instrument("PUMP-1").await?;
    globex.instrument("PUMP-1").await?;
    let theirs = globex
        .call(
            &globex.as_("staff").await?,
            "equipment.report_fault",
            json!({ "title": "Globex leak", "equipment": "PUMP-1" }),
        )
        .await?;
    let their_work = globex
        .call(
            &globex.as_("operator").await?,
            "equipment.create_request",
            json!({ "equipment": "PUMP-1", "title": "Globex job" }),
        )
        .await?;
    let operator = acme.as_("operator").await?;
    let listed = acme
        .call(&operator, "equipment.faults", json!({ "state": "all" }))
        .await?;
    assert_eq!(listed["rows"].as_array().map(Vec::len), Some(0));
    let err = refused(
        acme.call(&operator, "equipment.fault", json!({ "id": theirs["id"] }))
            .await,
        "another workspace's fault",
    );
    assert_eq!(err.code, "equipment.fault_not_found");
    let ours = acme
        .call(
            &acme.as_("staff").await?,
            "equipment.report_fault",
            json!({ "title": "Acme leak", "equipment": "PUMP-1" }),
        )
        .await?;
    let err = refused(
        acme.call(
            &operator,
            "equipment.link_fault",
            json!({ "id": ours["id"], "version": ours["version"], "request": their_work["id"] }),
        )
        .await,
        "another workspace's work",
    );
    assert_eq!(err.code, "equipment.request_not_found");
    Ok(())
}

/// The list is narrowed and sorted on the server: open first, critical before
/// low by rank and not by spelling, then the newest; "mine", a state, a
/// severity, an instrument and words; and it pages by cursor.
#[tokio::test]
async fn the_fault_list_sorts_by_rank_and_filters_on_the_server() -> Result<()> {
    let world = World::new().await?;
    world.instrument("PUMP-1").await?;
    world.instrument("OVEN-1").await?;
    let staff = world.as_("staff").await?;
    let operator = world.as_("operator").await?;
    let mut made = Vec::new();
    for (who, title, severity, equipment) in [
        (&staff, "Low one", "low", "PUMP-1"),
        (&operator, "Critical one", "critical", "OVEN-1"),
        (&staff, "Medium one", "medium", "PUMP-1"),
        (&staff, "High one", "high", "OVEN-1"),
    ] {
        made.push(
            world
                .call(
                    who,
                    "equipment.report_fault",
                    json!({ "title": title, "severity": severity, "equipment": equipment }),
                )
                .await?,
        );
    }
    let low = &made[0];
    world
        .call(
            &operator,
            "equipment.resolve_fault",
            json!({ "id": low["id"], "version": low["version"] }),
        )
        .await?;
    let titles = |listed: &Value| -> Vec<String> {
        listed["rows"]
            .as_array()
            .expect("rows")
            .iter()
            .map(|row| row["title"].as_str().unwrap_or_default().to_string())
            .collect()
    };
    let open = world.call(&operator, "equipment.faults", json!({})).await?;
    assert_eq!(titles(&open), ["Critical one", "High one", "Medium one"]);
    let all = world
        .call(&operator, "equipment.faults", json!({ "state": "all" }))
        .await?;
    assert_eq!(
        titles(&all),
        ["Critical one", "High one", "Medium one", "Low one"]
    );
    let mine = world
        .call(
            &staff,
            "equipment.faults",
            json!({ "state": "all", "mine": true }),
        )
        .await?;
    assert_eq!(titles(&mine), ["High one", "Medium one", "Low one"]);
    let pump = world
        .call(
            &operator,
            "equipment.faults",
            json!({ "state": "all", "equipment": "PUMP-1" }),
        )
        .await?;
    assert_eq!(titles(&pump), ["Medium one", "Low one"]);
    let high = world
        .call(&operator, "equipment.faults", json!({ "severity": "high" }))
        .await?;
    assert_eq!(titles(&high), ["High one"]);
    let words = world
        .call(&operator, "equipment.faults", json!({ "query": "crit" }))
        .await?;
    assert_eq!(titles(&words), ["Critical one"]);

    // Two at a time, by cursor, the same order and none twice.
    let first = world
        .call(
            &operator,
            "equipment.faults",
            json!({ "state": "all", "limit": 2 }),
        )
        .await?;
    assert_eq!(titles(&first), ["Critical one", "High one"]);
    let next = world
        .call(
            &operator,
            "equipment.faults",
            json!({ "state": "all", "limit": 2, "cursor": first["nextCursor"] }),
        )
        .await?;
    assert_eq!(titles(&next), ["Medium one", "Low one"]);
    let err = refused(
        world
            .call(&operator, "equipment.faults", json!({ "state": "broken" }))
            .await,
        "a state nobody has",
    );
    assert_eq!(err.code, "equipment.unknown_state");
    Ok(())
}

/// The managers are told of an open fault that stops an instrument, and of no
/// other: the declared rule finds it, once per fault.
#[tokio::test]
async fn the_managers_are_told_of_a_fault_that_stops_an_instrument() -> Result<()> {
    let world = World::new().await?;
    world.instrument("PUMP-1").await?;
    let staff = world.as_("staff").await?;
    let stops = world
        .call(
            &staff,
            "equipment.report_fault",
            json!({ "title": "Dead", "equipment": "PUMP-1", "stopsUse": true }),
        )
        .await?;
    world
        .call(
            &staff,
            "equipment.report_fault",
            json!({ "title": "Scratched", "equipment": "PUMP-1" }),
        )
        .await?;
    let rule = xlarge_platform::notify::rules(&world.handle)
        .await?
        .into_iter()
        .find(|rule| rule.key == "equipment.fault_stops_use")
        .expect("the declared rule");
    assert_eq!(rule.role.as_deref(), Some("manager"));
    let rows: Vec<Value> = world
        .handle
        .conn()
        .query(rule.query)
        .await
        .map_err(AppError::from)?
        .take(0)
        .map_err(AppError::from)?;
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert_eq!(rows[0]["id"], stops["id"]);
    assert_eq!(rows[0]["equipment"], "PUMP-1");
    Ok(())
}
