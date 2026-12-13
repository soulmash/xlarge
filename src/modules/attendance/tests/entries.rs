//! Work rows (spec 178, C43): a shift, approved leave and logged hours become
//! a day, a type and hours, and an overlap is marked. Nothing here is pay.

use rust_decimal::Decimal;
use xlarge_module_attendance::calendar::{self, Saving, SpanIn};
use xlarge_module_attendance::entries::{self, Span};
use xlarge_module_attendance::model::{Asking, At, NewShift, Putting};
use xlarge_module_attendance::{leave, roster};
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

fn span(person: &str, from: &str, to: &str) -> Span {
    Span {
        person: person.into(),
        from: from.into(),
        to: to.into(),
    }
}

#[tokio::test]
async fn a_shift_and_leave_overlap_and_logged_hours_stay_a_row() -> Result<()> {
    let schema = xlarge_module_attendance::SCHEMA;
    let start = schema
        .find("DEFINE TABLE OVERWRITE work_entry")
        .expect("the work row table");
    let end = schema[start..]
        .find("-- recompute")
        .map(|at| start + at)
        .unwrap_or(schema.len());
    let slice = &schema[start..end];
    assert!(slice.contains("PERMISSIONS FOR select FULL"));
    let lower = slice.to_ascii_lowercase();
    assert!(!lower.contains("amount"));
    assert!(!lower.contains("rate"));
    assert!(!lower.contains("price"));
    assert!(
        serde_json::from_value::<Span>(serde_json::json!({
            "person": "ada@example.com",
            "from": "2026-10-13",
            "to": "2026-10-13",
            "amount": "1",
        }))
        .is_err(),
        "a work row span has no amount"
    );

    let db = Db::in_memory().await?;
    let handle = workspace(&db, "acme").await?;
    let owner = signed_in(&db, &handle, "acme", "ada@example.com", Role::Owner).await?;
    let staff = signed_in(&db, &handle, "acme", "sam@example.com", Role::Staff).await?;

    let shift = roster::add_shift(
        &owner,
        NewShift {
            name: "Morning".into(),
            starts: "09:00".into(),
            ends: "17:00".into(),
        },
    )
    .await?;
    for day in ["2026-10-13", "2026-10-14"] {
        roster::put_on(
            &owner,
            Putting {
                person: "ada@example.com".into(),
                day: day.into(),
                shift: shift.id.clone(),
            },
        )
        .await?;
    }
    let asked = leave::ask(
        &owner,
        Asking {
            kind: "unpaid".into(),
            from: "2026-10-13".into(),
            to: "2026-10-13".into(),
            unit: Some("hour".into()),
            from_time: Some("09:00".into()),
            to_time: Some("12:00".into()),
            half_first: None,
            half_last: None,
            note: None,
            delegate: None,
        },
    )
    .await?;
    leave::approve(
        &owner,
        At {
            id: asked.row.id,
            version: asked.row.version,
        },
    )
    .await?;

    let listed =
        entries::refresh(&owner, span("ada@example.com", "2026-10-13", "2026-10-14")).await?;
    let tuesday: Vec<_> = listed
        .items
        .iter()
        .filter(|row| row.day == "2026-10-13")
        .collect();
    assert_eq!(tuesday.len(), 2);
    assert!(tuesday.iter().all(|row| row.overlap));
    assert!(listed.overlap);
    let shift_row = tuesday
        .iter()
        .find(|row| row.kind == "shift")
        .expect("shift");
    let leave_row = tuesday
        .iter()
        .find(|row| row.kind == "leave")
        .expect("leave");
    assert_eq!(shift_row.hours, Decimal::from(8));
    assert_eq!(leave_row.hours, Decimal::from(3));
    assert_eq!(shift_row.starts.as_deref(), Some("09:00"));
    assert_eq!(leave_row.ends.as_deref(), Some("12:00"));
    let wednesday = listed
        .items
        .iter()
        .find(|row| row.day == "2026-10-14")
        .expect("the next day");
    assert_eq!(wednesday.kind, "shift");
    assert!(!wednesday.overlap);
    let text = serde_json::to_value(&listed).expect("json").to_string();
    assert!(!text.contains("amount"));
    assert!(!text.contains("rate"));
    assert!(!text.contains("price"));

    let refused = entries::list(&staff, span("ada@example.com", "2026-10-13", "2026-10-13")).await;
    assert_eq!(
        refused.expect_err("another person").code,
        "attendance.not_that_person"
    );
    let bad = entries::list(&owner, span("ada@example.com", "2026-10-14", "2026-10-13")).await;
    assert_eq!(
        bad.expect_err("a backwards span").code,
        "attendance.bad_range"
    );

    xlarge_module_attendance::published::note_work_hours(
        &handle,
        "h1",
        "ada@example.com",
        "2026-10-13",
        "2",
    )
    .await?;
    let again =
        entries::refresh(&owner, span("ada@example.com", "2026-10-13", "2026-10-13")).await?;
    let logged: Vec<_> = again
        .items
        .iter()
        .filter(|row| row.kind == "timesheet")
        .collect();
    assert_eq!(logged.len(), 1);
    assert_eq!(logged[0].hours, Decimal::from(2));
    assert_eq!(logged[0].source, "hours:h1");
    assert!(
        again
            .items
            .iter()
            .any(|row| row.kind == "shift" && row.overlap)
    );

    xlarge_module_attendance::published::note_work_hours(
        &handle,
        "h1",
        "ada@example.com",
        "2026-10-13",
        "4",
    )
    .await?;
    let corrected =
        entries::list(&owner, span("ada@example.com", "2026-10-13", "2026-10-13")).await?;
    let logged = corrected
        .items
        .iter()
        .find(|row| row.kind == "timesheet")
        .expect("still one row");
    assert_eq!(logged.hours, Decimal::from(4));

    xlarge_module_attendance::published::forget_work_hours(&handle, "h1").await?;
    let gone = entries::list(&owner, span("ada@example.com", "2026-10-13", "2026-10-13")).await?;
    assert!(gone.items.iter().all(|row| row.kind != "timesheet"));
    assert!(gone.items.iter().any(|row| row.kind == "shift"));
    assert!(gone.items.iter().any(|row| row.kind == "leave"));
    Ok(())
}

#[tokio::test]
async fn leave_rows_follow_the_persons_calendar() -> Result<()> {
    let db = Db::in_memory().await?;
    let handle = workspace(&db, "acme").await?;
    let manager = signed_in(&db, &handle, "acme", "mia@example.com", Role::Manager).await?;
    let ada = signed_in(&db, &handle, "acme", "ada@example.com", Role::Operator).await?;
    // Monday to Saturday. The workspace week stops on Friday.
    calendar::save(
        &manager,
        Saving {
            name: "Office".into(),
            tz: Some("Europe/Istanbul".into()),
            flexible: Some(false),
            hours_per_day: Some(Decimal::from(8)),
            lunch_from: None,
            lunch_to: None,
            person: Some("ada@example.com".into()),
            centre: None,
            spans: [1, 2, 3, 4, 5, 6]
                .into_iter()
                .map(|weekday| SpanIn {
                    weekday,
                    hour_from: "08:00".into(),
                    hour_to: "16:00".into(),
                })
                .collect(),
        },
    )
    .await?;
    let asked = leave::ask(
        &ada,
        Asking {
            kind: "unpaid".into(),
            from: "2027-05-07".into(),
            to: "2027-05-10".into(),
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
    assert_eq!(asked.row.days, Decimal::from(3), "Friday, Saturday, Monday");
    leave::approve(
        &manager,
        At {
            id: asked.row.id,
            version: asked.row.version,
        },
    )
    .await?;
    let listed = entries::refresh(&manager, span(ada.actor(), "2027-05-07", "2027-05-10")).await?;
    let days: Vec<_> = listed
        .items
        .iter()
        .filter(|row| row.kind == "leave")
        .map(|row| row.day.as_str())
        .collect();
    assert_eq!(days, ["2027-05-07", "2027-05-08", "2027-05-10"]);
    Ok(())
}
