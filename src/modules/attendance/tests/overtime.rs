//! Overtime (spec 178, C41) and leave on the timesheet (C56): a day and a week
//! past their thresholds at the workspace's multiplier, the hours payroll
//! takes as extra, and an approved leave written to the work rows as it is
//! decided.

use chrono::{DateTime, Utc};
use rust_decimal::Decimal;
use xlarge_module_attendance::model::{Asking, At, Shortening};
use xlarge_module_attendance::overtime::{self, Asked, ToLeave};
use xlarge_module_attendance::{actions, entries, hooks, leave};
use xlarge_platform::context::Ctx;
use xlarge_platform::db::{Db, Handle, TenantId};
use xlarge_platform::error::Result;
use xlarge_platform::files::Store;
use xlarge_platform::identity::{self, NewUser, Role};
use xlarge_platform::registry::Registry;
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
    let handle = db.tenant(&TenantId::parse(key)?).await?;
    identity::migrate(&handle).await?;
    xlarge_module_attendance::migrate(&handle).await?;
    xlarge_module_attendance::seed(&handle).await?;
    xlarge_platform::entitlement::grant(db, key, "attendance", None, None).await?;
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

/// A closed day of work: in at `from` and out at `to`, both on `day`.
async fn worked(handle: &Handle, person: &str, day: &str, from: &str, to: &str) -> Result<()> {
    for (kind, time) in [("in", from), ("out", to)] {
        let at = format!("{day}T{time}:00Z");
        handle
            .conn()
            .query(
                "CREATE clock_line SET person = type::record('app_user', $person),
                     kind = $kind, at = <datetime>$at, day = $day,
                     by = type::record('app_user', $person);",
            )
            .bind(("person", person.to_string()))
            .bind(("kind", kind))
            .bind(("at", at))
            .bind(("day", day.to_string()))
            .await
            .map_err(xlarge_platform::error::AppError::from)?;
    }
    Ok(())
}

fn after() -> DateTime<Utc> {
    "2026-10-12T00:00:00Z".parse().expect("an instant")
}

async fn punch(handle: &Handle, person: &str, day: &str, time: &str, kind: &str) -> Result<()> {
    let at = format!("{day}T{time}:00Z");
    handle
        .conn()
        .query(
            "CREATE clock_line SET person = type::record('app_user', $person),
                 kind = $kind, at = <datetime>$at, day = $day,
                 by = type::record('app_user', $person);",
        )
        .bind(("person", person.to_string()))
        .bind(("kind", kind))
        .bind(("at", at))
        .bind(("day", day.to_string()))
        .await
        .map_err(xlarge_platform::error::AppError::from)?;
    Ok(())
}

#[tokio::test]
async fn a_week_over_forty_five_hours_is_overtime_at_time_and_a_half() -> Result<()> {
    let db = Db::in_memory().await?;
    let handle = workspace(&db, "acme").await?;
    let manager = signed_in(&db, &handle, "acme", "mia@example.com", Role::Manager).await?;
    let person = manager.actor().to_string();
    // Six eight-hour days: forty-eight hours, three over the week.
    for day in [
        "2026-10-05",
        "2026-10-06",
        "2026-10-07",
        "2026-10-08",
        "2026-10-09",
        "2026-10-10",
    ] {
        worked(&handle, &person, day, "08:00", "16:00").await?;
    }
    let found = overtime::of_person(&handle, &person, "2026-10-05", "2026-10-10", after()).await?;
    assert_eq!(found.daily_minutes, 0);
    assert_eq!(found.weekly_minutes, 180);
    assert_eq!(found.total_minutes, 180);
    assert_eq!(found.hours, Decimal::from(3));
    assert_eq!(found.multiplier, Decimal::new(15, 1));

    let rule = overtime::rule(&handle).await?;
    assert_eq!(rule.weekly_minutes, 45 * 60);
    assert_eq!(rule.daily_minutes, 8 * 60);
    Ok(())
}

#[tokio::test]
async fn a_long_day_is_counted_once_and_the_rule_is_the_workspace_s() -> Result<()> {
    let db = Db::in_memory().await?;
    let handle = workspace(&db, "acme").await?;
    let manager = signed_in(&db, &handle, "acme", "mia@example.com", Role::Manager).await?;
    let person = manager.actor().to_string();
    for day in ["2026-10-05", "2026-10-06", "2026-10-07", "2026-10-08"] {
        worked(&handle, &person, day, "08:00", "15:00").await?;
    }
    // A ten-hour Friday: two hours past the day, and the week stays under 45.
    worked(&handle, &person, "2026-10-09", "08:00", "18:00").await?;
    let found = overtime::of_person(&handle, &person, "2026-10-05", "2026-10-09", after()).await?;
    assert_eq!(found.daily_minutes, 120);
    assert_eq!(found.weekly_minutes, 0);

    overtime::set_rule(
        &handle,
        overtime::SetRule {
            daily_minutes: Some(600),
            weekly_minutes: Some(45 * 60),
            multiplier: Some(Decimal::new(2, 0)),
        },
    )
    .await?;
    let again = overtime::of_person(&handle, &person, "2026-10-05", "2026-10-09", after()).await?;
    assert_eq!(again.total_minutes, 0, "ten hours is this workspace's day");
    assert_eq!(again.multiplier, Decimal::from(2));
    Ok(())
}

#[tokio::test]
async fn overtime_becomes_hours_of_compensatory_leave_on_request() -> Result<()> {
    let db = Db::in_memory().await?;
    let handle = workspace(&db, "acme").await?;
    let manager = signed_in(&db, &handle, "acme", "mia@example.com", Role::Manager).await?;
    let person = manager.actor().to_string();
    for day in [
        "2026-10-05",
        "2026-10-06",
        "2026-10-07",
        "2026-10-08",
        "2026-10-09",
        "2026-10-10",
    ] {
        worked(&handle, &person, day, "08:00", "16:00").await?;
    }
    let turned = overtime::turn_into_leave(
        &manager,
        ToLeave {
            person: None,
            from: "2026-10-05".into(),
            to: "2026-10-10".into(),
            year: Some(2026),
        },
    )
    .await?;
    assert_eq!(turned["hours"], "3");
    assert_eq!(turned["days"], "0.375");
    assert_eq!(turned["type"], "compensatory");

    let mut response = handle
        .conn()
        .query(
            "SELECT hours, days FROM type::record('leave_allocation', [$person, 'compensatory', 2026])",
        )
        .bind(("person", person))
        .await
        .map_err(xlarge_platform::error::AppError::from)?;
    let kept: Option<serde_json::Value> = response
        .take(0)
        .map_err(xlarge_platform::error::AppError::from)?;
    let kept = kept.expect("the allocation");
    assert_eq!(kept["hours"], "3");
    assert_eq!(kept["days"], "0.375");
    Ok(())
}

#[tokio::test]
async fn an_approved_leave_is_on_the_timesheet_without_a_second_act() -> Result<()> {
    let db = Db::in_memory().await?;
    let handle = workspace(&db, "acme").await?;
    let manager = signed_in(&db, &handle, "acme", "mia@example.com", Role::Manager).await?;
    let person = signed_in(&db, &handle, "acme", "ada@example.com", Role::Operator).await?;
    let mut registry = Registry::new();
    registry.add(actions::definitions())?;
    registry.add_hooks(hooks::definitions())?;

    let asked = leave::ask(
        &person,
        Asking {
            kind: "unpaid".into(),
            from: "2027-05-03".into(),
            to: "2027-05-07".into(),
            unit: None,
            from_time: None,
            to_time: None,
            half_first: None,
            half_last: None,
            note: None,
            delegate: None,
        },
    )
    .await?;
    registry
        .call(
            &manager,
            "attendance.approve",
            serde_json::json!({ "id": asked.row.id, "version": asked.row.version }),
        )
        .await?;

    let rows = entries::list(
        &manager,
        entries::Span {
            person: person.actor().to_string(),
            from: "2027-05-03".into(),
            to: "2027-05-07".into(),
        },
    )
    .await?;
    let leave_rows: Vec<_> = rows
        .items
        .iter()
        .filter(|row| row.kind == "leave")
        .collect();
    assert_eq!(leave_rows.len(), 5, "Monday to Friday");
    assert!(leave_rows.iter().all(|row| row.hours == Decimal::from(8)));
    Ok(())
}

#[tokio::test]
async fn withdrawing_or_shortening_a_leave_drops_the_days_given_back() -> Result<()> {
    let db = Db::in_memory().await?;
    let handle = workspace(&db, "acme").await?;
    let manager = signed_in(&db, &handle, "acme", "mia@example.com", Role::Manager).await?;
    let person = signed_in(&db, &handle, "acme", "ada@example.com", Role::Operator).await?;
    let mut registry = Registry::new();
    registry.add(actions::definitions())?;
    registry.add_hooks(hooks::definitions())?;

    let asked = leave::ask(
        &person,
        Asking {
            kind: "unpaid".into(),
            from: "2027-05-03".into(),
            to: "2027-05-07".into(),
            unit: None,
            from_time: None,
            to_time: None,
            half_first: None,
            half_last: None,
            note: None,
            delegate: None,
        },
    )
    .await?;
    registry
        .call(
            &manager,
            "attendance.approve",
            serde_json::json!({ "id": asked.row.id, "version": asked.row.version }),
        )
        .await?;
    let approved = leave::leave(&manager, &asked.row.id).await?;
    leave::withdraw(
        &person,
        At {
            id: approved.row.id,
            version: approved.row.version,
        },
    )
    .await?;
    let gone = entries::list(
        &manager,
        entries::Span {
            person: person.actor().to_string(),
            from: "2027-05-03".into(),
            to: "2027-05-07".into(),
        },
    )
    .await?;
    assert!(
        gone.items.iter().all(|row| row.kind != "leave"),
        "a withdrawn leave leaves no day: {gone:?}"
    );

    let longer = leave::ask(
        &person,
        Asking {
            kind: "unpaid".into(),
            from: "2027-05-10".into(),
            to: "2027-05-14".into(),
            unit: None,
            from_time: None,
            to_time: None,
            half_first: None,
            half_last: None,
            note: None,
            delegate: None,
        },
    )
    .await?;
    registry
        .call(
            &manager,
            "attendance.approve",
            serde_json::json!({ "id": longer.row.id, "version": longer.row.version }),
        )
        .await?;
    let approved = leave::leave(&manager, &longer.row.id).await?;
    leave::shorten(
        &person,
        Shortening {
            id: approved.row.id,
            version: approved.row.version,
            to: "2027-05-12".into(),
        },
    )
    .await?;
    let kept = entries::list(
        &manager,
        entries::Span {
            person: person.actor().to_string(),
            from: "2027-05-10".into(),
            to: "2027-05-14".into(),
        },
    )
    .await?;
    let days: Vec<_> = kept
        .items
        .iter()
        .filter(|row| row.kind == "leave")
        .map(|row| row.day.as_str())
        .collect();
    assert_eq!(days, ["2027-05-10", "2027-05-11", "2027-05-12"]);
    Ok(())
}

#[tokio::test]
async fn the_signed_in_person_asks_for_their_own_overtime() -> Result<()> {
    let db = Db::in_memory().await?;
    let handle = workspace(&db, "acme").await?;
    let manager = signed_in(&db, &handle, "acme", "mia@example.com", Role::Manager).await?;
    let person = manager.actor().to_string();
    for day in ["2026-10-05", "2026-10-06"] {
        worked(&handle, &person, day, "08:00", "18:00").await?;
    }
    let found = overtime::overtime(
        &manager,
        Asked {
            person: None,
            from: "2026-10-05".into(),
            to: "2026-10-06".into(),
        },
    )
    .await?;
    assert_eq!(found.daily_minutes, 240);
    Ok(())
}

#[tokio::test]
async fn a_night_shift_is_one_span_and_an_open_line_stops_at_the_end_of_its_day() -> Result<()> {
    let db = Db::in_memory().await?;
    let handle = workspace(&db, "acme").await?;
    let manager = signed_in(&db, &handle, "acme", "mia@example.com", Role::Manager).await?;
    let person = manager.actor().to_string();
    // Monday 20:00 to Tuesday 08:00 is twelve hours, four past the day.
    punch(&handle, &person, "2026-10-05", "20:00", "in").await?;
    punch(&handle, &person, "2026-10-06", "08:00", "out").await?;
    let night = overtime::of_person(&handle, &person, "2026-10-05", "2026-10-11", after()).await?;
    assert_eq!(night.daily_minutes, 240);
    assert_eq!(night.weekly_minutes, 0);

    let open = manager.actor().to_string();
    // A second person is not available; the same person clocks in later in the
    // week and never out. The payroll instant is the Monday after.
    punch(&handle, &open, "2026-10-07", "08:00", "in").await?;
    let forgotten =
        overtime::of_person(&handle, &open, "2026-10-05", "2026-10-11", after()).await?;
    // The night's four hours, plus the open Wednesday counted to midnight
    // (sixteen hours, eight of them overtime). Not until the payroll run.
    assert_eq!(forgotten.daily_minutes, 240 + 480);
    assert_eq!(forgotten.weekly_minutes, 0);
    Ok(())
}
