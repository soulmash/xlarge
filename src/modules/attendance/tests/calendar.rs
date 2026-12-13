//! A resource calendar counts leave and a week with no roster (spec 178).

use rust_decimal::Decimal;
use std::str::FromStr;
use xlarge_module_attendance::calendar::{self, HoursAsked, NewLeave, Saving, SpanIn};
use xlarge_module_attendance::model::Asking;
use xlarge_module_attendance::{clock, leave, published};
use xlarge_platform::context::Ctx;
use xlarge_platform::db::{Db, Handle, TenantId};
use xlarge_platform::error::Result;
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
    let handle = db.tenant(&TenantId::parse(key)?).await?;
    identity::migrate(&handle).await?;
    xlarge_module_attendance::migrate(&handle).await?;
    xlarge_platform::entitlement::grant(db, key, "attendance", Some("for a test".into()), None)
        .await?;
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

fn decimal(text: &str) -> Decimal {
    Decimal::from_str(text).expect("a number")
}

fn office(person: Option<&str>, centre: Option<&str>, days: &[u32]) -> Saving {
    Saving {
        name: "Office".into(),
        tz: Some("Europe/Istanbul".into()),
        flexible: Some(false),
        hours_per_day: Some(decimal("8")),
        lunch_from: Some("12:00".into()),
        lunch_to: Some("13:00".into()),
        person: person.map(str::to_string),
        centre: centre.map(str::to_string),
        spans: days
            .iter()
            .map(|weekday| SpanIn {
                weekday: *weekday,
                hour_from: "08:00".into(),
                hour_to: "17:00".into(),
            })
            .collect(),
    }
}

#[tokio::test]
async fn leave_and_an_empty_roster_follow_the_persons_calendar() -> Result<()> {
    let db = Db::in_memory().await?;
    let handle = workspace(&db, "acme").await?;
    let manager = signed_in(&db, &handle, "acme", "mia@example.com", Role::Manager).await?;
    let ada = signed_in(&db, &handle, "acme", "ada@example.com", Role::Operator).await?;
    // Monday to Thursday only. Friday the 23rd is a working day on the
    // fixed week and is not one here.
    let saved = calendar::save(
        &manager,
        office(Some("ada@example.com"), None, &[1, 2, 3, 4]),
    )
    .await?;
    calendar::add_leave(
        &manager,
        NewLeave {
            calendar: saved.id.clone(),
            from: "2027-04-20T00:00".into(),
            to: "2027-04-21T00:00".into(),
        },
    )
    .await?;
    let asked = leave::ask(
        &ada,
        Asking {
            kind: "annual".into(),
            from: "2027-04-19".into(),
            to: "2027-04-23".into(),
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
    assert_eq!(
        asked.row.days,
        decimal("3"),
        "Monday, Wednesday and Thursday; Tuesday is leave and Friday is not a span"
    );
    let hours = calendar::hours_between(
        &manager,
        HoursAsked {
            from: "2027-04-19T08:00".into(),
            to: "2027-04-19T17:00".into(),
            person: Some("ada@example.com".into()),
            centre: None,
        },
    )
    .await?;
    assert_eq!(hours.hours, decimal("8"));

    db.set_clock(xlarge_platform::clock::Clock::fixed("2027-04-21T06:00:00Z").expect("a clock"));
    let shown = clock::clock(&ada).await?;
    // Wednesday 21 April 2027 is in the week of Monday the 19th. Four spans
    // of eight hours, Tuesday's leave cut out.
    assert_eq!(shown.week_planned, 3 * 8 * 60);
    Ok(())
}

#[tokio::test]
async fn a_work_centre_and_the_workspace_each_keep_their_own_calendar() -> Result<()> {
    let db = Db::in_memory().await?;
    let handle = workspace(&db, "acme").await?;
    let manager = signed_in(&db, &handle, "acme", "mia@example.com", Role::Manager).await?;
    let centre = calendar::save(&manager, office(None, Some("press-1"), &[1, 2, 3, 4, 5])).await?;
    assert_eq!(centre.centre.as_deref(), Some("press-1"));
    let found = calendar::for_centre(&handle, "press-1")
        .await?
        .expect("the centre's calendar");
    assert_eq!(found.id, centre.id);
    let both = calendar::save(
        &manager,
        office(Some("mia@example.com"), Some("press-1"), &[1]),
    )
    .await
    .expect_err("one subject");
    assert_eq!(both.code, "attendance.calendar_one_subject");

    let workspace_calendar = calendar::save(&manager, office(None, None, &[1, 2, 3])).await?;
    let (days, _) = published::working_days(&handle).await?;
    assert_eq!(
        days,
        vec![1, 2, 3],
        "the workspace calendar replaces the fixed week"
    );
    let updated = calendar::save(&manager, office(None, None, &[1])).await?;
    assert_eq!(
        updated.id, workspace_calendar.id,
        "the same calendar is written again"
    );
    let (days, _) = published::working_days(&handle).await?;
    assert_eq!(days, vec![1]);
    Ok(())
}
