//! Cost and reliability (spec 034): a request's cost, the rollup with the
//! tree below an instrument, and the figures worked out when asked.

use chrono::{DateTime, Duration, Utc};
use rust_decimal::Decimal;
use serde_json::json;
use xlarge_module_equipment::model::{Costing, Moving, NewEquipment, NewRequest};
use xlarge_module_equipment::{actions, reliability};
use xlarge_platform::db::{Db, Handle, TenantId};
use xlarge_platform::error::Result;
use xlarge_platform::identity::{self, NewUser, Role};

fn from<T: serde::de::DeserializeOwned>(payload: serde_json::Value) -> T {
    serde_json::from_value(payload).expect("a payload a client could have sent")
}

fn n(text: &str) -> Decimal {
    text.parse().expect("a number")
}

fn at(hour: i64) -> DateTime<Utc> {
    DateTime::parse_from_rfc3339("2026-09-01T00:00:00Z")
        .expect("a time")
        .with_timezone(&Utc)
        + Duration::hours(hour)
}

async fn ready() -> Result<(Handle, String)> {
    let db = Db::in_memory().await?;
    let handle = db.tenant(&TenantId::parse("acme")?).await?;
    identity::migrate(&handle).await?;
    xlarge_module_departments::migrate(&handle).await?;
    xlarge_module_employees::migrate(&handle).await?;
    xlarge_module_equipment::migrate(&handle).await?;
    xlarge_module_equipment::seed(&handle).await?;
    let me = identity::create_user(
        &handle,
        NewUser {
            email: "tech@acme.test".into(),
            name: "Tech".into(),
            role: Role::Operator,
            password: None,
        },
    )
    .await?;
    Ok((handle, me.id))
}

/// The hand-worked case: a 100-hour window with failures from hour 10 to 14
/// and from 50 to 56 gives MTBF 45 h, MTTR 5 h and availability 90 %; two at
/// once are one stretch; one begun before the window counts its part.
#[test]
fn the_figures_match_the_hand_worked_case() {
    let (start, end) = (at(0), at(100));
    let down = reliability::merged(vec![(at(50), at(56)), (at(10), at(14))], start, end);
    let (failures, down_hours, mttr, mtbf, availability) = reliability::figures(&down, start, end);
    assert_eq!(failures, 2);
    assert_eq!(down_hours, n("10"));
    assert_eq!(mttr, Some(n("5")));
    assert_eq!(mtbf, Some(n("45")));
    assert_eq!(availability, n("90"));

    let overlapping = reliability::merged(vec![(at(10), at(14)), (at(12), at(20))], start, end);
    assert_eq!(overlapping, vec![(at(10), at(20))]);
    let before = reliability::merged(vec![(at(-5), at(3))], start, end);
    assert_eq!(before, vec![(at(0), at(3))]);
    let (failures, _, mttr, mtbf, availability) = reliability::figures(&[], start, end);
    assert_eq!(
        (failures, mttr, mtbf, availability),
        (0, None, None, n("100"))
    );
}

/// A cost is a base-currency decimal, never negative, refused on new and
/// cancelled work; the rollup counts a request with no cost, adds nothing for
/// it, and adds the parts below an instrument (invariant 756).
// invariant 756
#[tokio::test]
async fn a_cost_is_for_work_under_way_or_done_and_the_rollup_reads_the_tree() -> Result<()> {
    let (handle, _) = ready().await?;
    let pump = actions::create(
        &handle,
        from::<NewEquipment>(json!({ "code": "PUMP", "name": "Pump" })),
    )
    .await?;
    let seal = actions::create(
        &handle,
        from::<NewEquipment>(json!({ "code": "SEAL", "name": "Seal", "parent": "PUMP" })),
    )
    .await?;
    let ask =
        |code: &str, title: &str| from::<NewRequest>(json!({ "equipment": code, "title": title }));
    let on_pump = actions::create_request(&handle, ask("PUMP", "Pump job")).await?;
    let on_seal = actions::create_request(&handle, ask("SEAL", "Seal job")).await?;
    let free = actions::create_request(&handle, ask("SEAL", "Seal look")).await?;
    let cancelled = actions::create_request(&handle, ask("SEAL", "Never done")).await?;

    let cost = |id: &str, version: i64, amount: serde_json::Value| {
        from::<Costing>(json!({ "id": id, "version": version, "cost": amount }))
    };
    let err = reliability::set_cost(&handle, cost(&on_pump.id, on_pump.version, json!("100")))
        .await
        .expect_err("cost on new work");
    assert_eq!(err.code, "equipment.cost_not_now");
    let today = "2026-10-08";
    let on_pump = actions::move_request(
        &handle,
        from::<Moving>(json!({ "id": on_pump.id, "state": "in_progress" })),
        today,
    )
    .await?;
    let on_seal = actions::move_request(
        &handle,
        from::<Moving>(json!({ "id": on_seal.id, "state": "in_progress" })),
        today,
    )
    .await?;
    let err = reliability::set_cost(&handle, cost(&on_pump.id, on_pump.version, json!("-1")))
        .await
        .expect_err("a negative cost");
    assert_eq!(err.code, "equipment.cost_negative");
    assert_eq!(
        reliability::set_cost(&handle, cost(&on_pump.id, on_pump.version, json!("100,50")))
            .await?
            .cost,
        Some(n("100.50"))
    );
    let on_seal = actions::move_request(
        &handle,
        from::<Moving>(json!({ "id": on_seal.id, "state": "done" })),
        today,
    )
    .await?;
    reliability::set_cost(&handle, cost(&on_seal.id, on_seal.version, json!("49.50"))).await?;
    let cancelled = actions::move_request(
        &handle,
        from::<Moving>(json!({ "id": cancelled.id, "state": "cancelled" })),
        today,
    )
    .await?;
    let err = reliability::set_cost(&handle, cost(&cancelled.id, cancelled.version, json!("5")))
        .await
        .expect_err("cost on cancelled work");
    assert_eq!(err.code, "equipment.cost_not_now");
    let _ = free;

    let lines = reliability::lines(&handle, at(0), at(100), None, None, None).await?;
    let line = |code: &str| {
        lines
            .iter()
            .find(|l| l.code == code)
            .expect("a line")
            .clone()
    };
    let (p, s) = (line("PUMP"), line("SEAL"));
    assert_eq!((p.requests, p.cost), (1, n("100.50")));
    assert_eq!(
        (s.requests, s.cost),
        (3, n("49.50")),
        "a request with no cost counts and adds nothing"
    );
    assert_eq!((p.requests_with_parts, p.cost_with_parts), (4, n("150.00")));
    assert_eq!((s.requests_with_parts, s.cost_with_parts), (3, n("49.50")));
    let _ = (pump, seal);
    Ok(())
}

/// Two people read the same version. The first cost stands; the second write,
/// still naming that version, changes nothing.
#[tokio::test]
async fn a_second_cost_at_the_version_already_written_changes_nothing() -> Result<()> {
    let (handle, _) = ready().await?;
    actions::create(
        &handle,
        from::<NewEquipment>(json!({ "code": "PUMP", "name": "Pump" })),
    )
    .await?;
    let request = actions::create_request(
        &handle,
        from::<NewRequest>(json!({ "equipment": "PUMP", "title": "Pump job" })),
    )
    .await?;
    let moved = actions::move_request(
        &handle,
        from::<Moving>(json!({ "id": request.id, "state": "in_progress" })),
        "2026-10-08",
    )
    .await?;
    let first = reliability::set_cost(
        &handle,
        from::<Costing>(json!({
            "id": request.id,
            "version": moved.version,
            "cost": "10"
        })),
    )
    .await?;
    assert_eq!(first.cost, Some(n("10")));
    let err = reliability::set_cost(
        &handle,
        from::<Costing>(json!({
            "id": request.id,
            "version": moved.version,
            "cost": "99"
        })),
    )
    .await
    .expect_err("a cost at the version already written");
    assert_eq!(err.code, "equipment.stale");
    let still = actions::request(&handle, &request.id).await?;
    assert_eq!(still.cost, Some(n("10")));
    assert_eq!(still.version, first.version);
    Ok(())
}

/// The failures come from faults that stop an instrument, read when asked:
/// one resolved inside the window, one still open counted to its end, and a
/// fault that did not stop it counting nothing.
#[tokio::test]
async fn reliability_reads_the_faults_that_stop_an_instrument() -> Result<()> {
    let (handle, me) = ready().await?;
    actions::create(
        &handle,
        from::<NewEquipment>(json!({ "code": "OVEN", "name": "Oven" })),
    )
    .await?;
    let fault = |stops: bool, from: DateTime<Utc>, to: Option<DateTime<Utc>>| {
        let handle = handle.clone();
        let me = me.clone();
        async move {
            let mut committed = handle
                .guarded(
                    "LET $f = (CREATE equipment_fault SET title = 'x', stops_use = $stops,
                         equipment = (SELECT VALUE id FROM equipment WHERE code = 'OVEN')[0],
                         reporter = type::record('app_user', $me),
                         created_at = <datetime> $from RETURN AFTER)[0];
                     IF ($to ?? NONE) != NONE {
                         UPDATE $f.id SET state = 'resolved', resolved_at = <datetime> $to,
                             version = version + 1;
                     };
                     RETURN record::id($f.id);",
                )
                .bind("stops", stops)
                .bind("me", me)
                .bind("from", from.to_rfc3339())
                .bind("to", to.map(|t| t.to_rfc3339()))
                .run()
                .await?;
            let id: Option<String> = committed.answer()?;
            Ok::<_, xlarge_platform::error::AppError>(id)
        }
    };
    fault(true, at(10), Some(at(14))).await?;
    fault(true, at(90), None).await?;
    fault(false, at(20), Some(at(80))).await?;
    let lines = reliability::lines(&handle, at(0), at(100), None, None, None).await?;
    let oven = &lines[0];
    assert_eq!(oven.failures, 2);
    assert_eq!(oven.down_hours, n("14"));
    assert_eq!(oven.mttr_hours, Some(n("7")));
    assert_eq!(oven.mtbf_hours, Some(n("43")));
    assert_eq!(oven.availability, n("86"));
    Ok(())
}
