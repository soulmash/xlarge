//! Kiosk check-in and where people work (spec 178): a badge or a PIN checks a
//! person in and out with the place they were; a weekday rule and a day's own
//! row say where somebody works; the presence screen says who is in now and
//! who was expected and is absent without notice.

use chrono::Datelike;
use xlarge_module_attendance::model::{KioskStamp, NewBadge, NewLocationRule, NewWorkLocation};
use xlarge_module_attendance::{clock, kiosk, whereabouts};
use xlarge_platform::clock::Clock;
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

fn stamp(badge: Option<&str>, person: Option<&str>, pin: Option<&str>, place: &str) -> KioskStamp {
    KioskStamp {
        badge: badge.map(str::to_string),
        person: person.map(str::to_string),
        pin: pin.map(str::to_string),
        location: Some(place.into()),
    }
}

#[tokio::test]
async fn a_badge_or_a_pin_checks_in_and_out_with_the_place() -> Result<()> {
    let db = Db::in_memory().await?;
    let handle = workspace(&db, "acme").await?;
    let manager = signed_in(&db, &handle, "acme", "mia@example.com", Role::Manager).await?;
    let device = signed_in(&db, &handle, "acme", "kiosk@example.com", Role::Staff).await?;
    let ada = signed_in(&db, &handle, "acme", "ada@example.com", Role::Operator).await?;

    kiosk::set_badge(
        &manager,
        NewBadge {
            person: "ada@example.com".into(),
            badge: Some("ADA-0001".into()),
            pin: Some("4821".into()),
            active: None,
        },
    )
    .await?;

    let first = kiosk::stamp(
        &device,
        stamp(Some("ADA-0001"), None, Some("4821"), "Ankara site"),
    )
    .await?;
    assert_eq!(first["kind"], "in");
    assert_eq!(clock::clock(&ada).await?.now, "in");

    let day = kiosk::today(&device).await?;
    assert_eq!(day.len(), 1);
    assert_eq!(day[0].email, "ada@example.com");
    assert_eq!(day[0].location.as_deref(), Some("Ankara site"));

    // The same badge a second time is a check-out.
    let second = kiosk::stamp(
        &device,
        stamp(Some("ADA-0001"), None, Some("4821"), "Ankara site"),
    )
    .await?;
    assert_eq!(second["kind"], "out");
    assert_eq!(clock::clock(&ada).await?.now, "out");

    // A person and the right PIN is the other way in.
    kiosk::stamp(
        &device,
        stamp(None, Some("ada@example.com"), Some("4821"), "Home"),
    )
    .await?;
    assert_eq!(clock::clock(&ada).await?.now, "in");

    // A wrong PIN is refused and writes nothing.
    let wrong = kiosk::stamp(
        &device,
        stamp(None, Some("ada@example.com"), Some("0000"), "Home"),
    )
    .await;
    assert_eq!(
        wrong.expect_err("a wrong PIN").code,
        "attendance.kiosk_refused"
    );

    let bad = kiosk::set_badge(
        &manager,
        NewBadge {
            person: "ada@example.com".into(),
            badge: None,
            pin: Some("12".into()),
            active: None,
        },
    )
    .await;
    assert_eq!(bad.expect_err("a two-digit PIN").code, "attendance.bad_pin");
    Ok(())
}

#[tokio::test]
async fn a_weekday_rule_and_a_day_s_own_row_say_where_people_are() -> Result<()> {
    let db = Db::in_memory().await?;
    let handle = workspace(&db, "acme").await?;
    let manager = signed_in(&db, &handle, "acme", "mia@example.com", Role::Manager).await?;
    let ada = signed_in(&db, &handle, "acme", "ada@example.com", Role::Operator).await?;
    let ben = signed_in(&db, &handle, "acme", "ben@example.com", Role::Staff).await?;
    let can = signed_in(&db, &handle, "acme", "can@example.com", Role::Staff).await?;
    let weekday = i64::from(ada.today().date.weekday().number_from_monday());
    let today = ada.today().date.format("%Y-%m-%d").to_string();

    for (person, place) in [
        ("ada@example.com", "office"),
        ("ben@example.com", "home"),
        ("can@example.com", "home"),
    ] {
        whereabouts::set_rule(
            &manager,
            NewLocationRule {
                person: person.into(),
                weekday,
                location: place.into(),
                note: None,
            },
        )
        .await?;
    }

    // Ada's day is the exception: home, not the office the weekday says.
    whereabouts::set_location(
        &ada,
        NewWorkLocation {
            person: "ada@example.com".into(),
            day: Some(today.clone()),
            location: "home".into(),
            note: Some("a delivery".into()),
        },
    )
    .await?;
    // Ben is not expected today at all.
    whereabouts::set_location(
        &manager,
        NewWorkLocation {
            person: "ben@example.com".into(),
            day: Some(today.clone()),
            location: "off".into(),
            note: None,
        },
    )
    .await?;

    let rows = whereabouts::locations(&manager, Some(today.clone())).await?;
    let ada_row = rows
        .iter()
        .find(|row| row.email == "ada@example.com")
        .expect("ada");
    assert_eq!(
        (ada_row.location.as_str(), ada_row.source.as_str()),
        ("home", "day")
    );
    let ben_row = rows
        .iter()
        .find(|row| row.email == "ben@example.com")
        .expect("ben");
    assert_eq!(ben_row.location, "off");

    // Somebody who is not a manager sees only themselves.
    let mine = whereabouts::locations(&ada, Some(today.clone())).await?;
    assert_eq!(mine.len(), 1);
    assert_eq!(mine[0].email, "ada@example.com");

    clock::stamp(&ada, "in").await?;
    let presence = whereabouts::presence(&manager).await?;
    let items = presence["items"].as_array().expect("items");
    let ada_now = items
        .iter()
        .find(|row| row["email"] == "ada@example.com")
        .expect("ada");
    assert_eq!(ada_now["now"], "in");
    assert_eq!(ada_now["absentWithoutNotice"], false);
    let ben_now = items
        .iter()
        .find(|row| row["email"] == "ben@example.com")
        .expect("ben");
    assert_eq!(ben_now["absentWithoutNotice"], false, "off is not absence");
    let can_now = items
        .iter()
        .find(|row| row["email"] == "can@example.com")
        .expect("can");
    // Nobody is absent on a day off: the default week is Monday to Friday
    // (`leave.rs`), and this test runs on whatever day it is (2026-11-14,
    // a Saturday, found it).
    let a_working_day = (1..=5).contains(&weekday);
    assert_eq!(can_now["absentWithoutNotice"], a_working_day);
    assert_eq!(presence["inNow"], 1);
    assert_eq!(presence["absent"], i64::from(a_working_day));

    // A wrong place is refused on its own box.
    let bad = whereabouts::set_location(
        &ada,
        NewWorkLocation {
            person: "ada@example.com".into(),
            day: Some(today),
            location: "moon".into(),
            note: None,
        },
    )
    .await;
    assert_eq!(
        bad.expect_err("a place nobody has").code,
        "attendance.bad_location"
    );
    let _ = (ben, can);
    Ok(())
}

#[tokio::test]
async fn a_badge_that_has_a_pin_is_refused_without_it() -> Result<()> {
    let db = Db::in_memory().await?;
    let handle = workspace(&db, "acme").await?;
    let manager = signed_in(&db, &handle, "acme", "mia@example.com", Role::Manager).await?;
    let device = signed_in(&db, &handle, "acme", "kiosk@example.com", Role::Staff).await?;
    signed_in(&db, &handle, "acme", "ada@example.com", Role::Operator).await?;
    kiosk::set_badge(
        &manager,
        NewBadge {
            person: "ada@example.com".into(),
            badge: Some("ADA-0001".into()),
            pin: Some("4821".into()),
            active: None,
        },
    )
    .await?;
    let refused = kiosk::stamp(&device, stamp(Some("ADA-0001"), None, None, "Gate")).await;
    assert_eq!(
        refused.expect_err("the badge has a PIN").code,
        "attendance.kiosk_refused"
    );
    let in_ = kiosk::stamp(&device, stamp(Some("ADA-0001"), None, Some("4821"), "Gate")).await?;
    assert_eq!(in_["kind"], "in");
    Ok(())
}

#[tokio::test]
async fn a_night_shift_still_open_is_in_this_morning() -> Result<()> {
    let db = Db::in_memory()
        .await?
        .with_clock(Clock::fixed("2026-10-06T01:00:00Z").expect("an instant"));
    let handle = workspace(&db, "acme").await?;
    let manager = signed_in(&db, &handle, "acme", "mia@example.com", Role::Manager).await?;
    let ada = signed_in(&db, &handle, "acme", "ada@example.com", Role::Operator).await?;
    let today = ada.today().date.format("%Y-%m-%d").to_string();
    whereabouts::set_location(
        &ada,
        NewWorkLocation {
            person: "ada@example.com".into(),
            day: Some(today),
            location: "office".into(),
            note: None,
        },
    )
    .await?;
    handle
        .conn()
        .query(
            "CREATE clock_line SET person = type::record('app_user', $person),
                 kind = 'in', at = <datetime>'2026-10-05T20:00:00Z', day = '2026-10-05',
                 by = type::record('app_user', $person);",
        )
        .bind(("person", ada.actor().to_string()))
        .await
        .map_err(xlarge_platform::error::AppError::from)?
        .check()
        .map_err(xlarge_platform::error::AppError::from)?;
    let presence = whereabouts::presence(&manager).await?;
    let items = presence["items"].as_array().expect("items");
    let ada_now = items
        .iter()
        .find(|row| row["email"] == "ada@example.com")
        .expect("ada");
    assert_eq!(ada_now["now"], "in");
    assert_eq!(ada_now["absentWithoutNotice"], false);
    Ok(())
}
