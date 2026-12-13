//! Logged hours become an attendance work row (spec 178, C43). The row is
//! hours, not pay, and payroll does not read it.

use rust_decimal::Decimal;
use xlarge_module_attendance::entries::{self, Span};
use xlarge_module_project::model::{HoursChange, NewHours, NewProject, NewTask};
use xlarge_module_project::work;
use xlarge_platform::context::Ctx;
use xlarge_platform::db::{Db, Handle, TenantId};
use xlarge_platform::error::Result;
use xlarge_platform::files::Store;
use xlarge_platform::identity::{self, NewUser, Role};
use xlarge_platform::tenant;

async fn ready() -> Result<(Handle, Ctx)> {
    let db = Db::in_memory().await?;
    tenant::create(
        &db,
        tenant::NewTenant {
            key: "acme".into(),
            name: "acme".into(),
            timezone: Some("Europe/Istanbul".into()),
            base_currency: None,
            state: None,
        },
    )
    .await?;
    let handle = db.tenant(&TenantId::parse("acme")?).await?;
    identity::migrate(&handle).await?;
    xlarge_module_partners::migrate(&handle).await?;
    xlarge_module_uom::migrate(&handle).await?;
    xlarge_module_uom::actions::seed(&handle).await?;
    xlarge_module_products::migrate(&handle).await?;
    xlarge_module_attendance::migrate(&handle).await?;
    xlarge_module_project::migrate(&handle).await?;
    xlarge_platform::entitlement::grant(&db, "acme", "attendance", None, None).await?;
    xlarge_platform::entitlement::grant(&db, "acme", "project", None, None).await?;
    identity::create_user(
        &handle,
        NewUser {
            email: "owner@example.com".into(),
            name: "owner".into(),
            role: Role::Owner,
            password: Some("a long enough password".into()),
        },
    )
    .await?;
    let grant = identity::sign_in(&handle, "owner@example.com", "a long enough password").await?;
    let owner = Ctx::open(&db, &Store::in_memory(), "acme", &grant.token).await?;
    Ok((handle, owner))
}

fn span() -> Span {
    Span {
        person: "owner@example.com".into(),
        from: "2026-10-13".into(),
        to: "2026-10-13".into(),
    }
}

#[tokio::test]
async fn logged_hours_are_a_work_row_and_leave_when_the_line_does() -> Result<()> {
    let (_handle, owner) = ready().await?;
    let project = work::create(
        &owner,
        NewProject {
            name: "Website".into(),
            partner: None,
            manager: None,
            starts_on: None,
            deadline: None,
            note: None,
            rate: None,
            service: None,
        },
    )
    .await?;
    let task = work::add_task(
        &owner,
        NewTask {
            id: project.id,
            name: "Design".into(),
            assignee: None,
            parent: None,
            priority: None,
            planned_hours: None,
            deadline: None,
            note: None,
        },
    )
    .await?;
    let logged = work::log(
        &owner,
        NewHours {
            task: task.id,
            hours: Decimal::from(2),
            day: Some("2026-10-13".into()),
            text: None,
            person: None,
        },
    )
    .await?;
    let rows = entries::list(&owner, span()).await?;
    assert_eq!(rows.items.len(), 1);
    assert_eq!(rows.items[0].kind, "timesheet");
    assert_eq!(rows.items[0].hours, Decimal::from(2));
    assert!(!rows.overlap);
    let text = serde_json::to_value(&rows).expect("json").to_string();
    assert!(!text.contains("amount"));
    assert!(!text.contains("rate"));
    assert!(!text.contains("price"));

    work::correct(
        &owner,
        HoursChange {
            id: logged.id.clone(),
            version: logged.version,
            hours: Some(Decimal::from(4)),
            text: None,
        },
    )
    .await?;
    let rows = entries::list(&owner, span()).await?;
    assert_eq!(rows.items.len(), 1);
    assert_eq!(rows.items[0].hours, Decimal::from(4));

    let removed = work::remove(&owner, &logged.id).await?;
    assert!(removed.removed);
    let rows = entries::list(&owner, span()).await?;
    assert!(rows.items.is_empty());
    Ok(())
}

#[tokio::test]
async fn attendance_failures_roll_back_log_correct_and_remove() -> Result<()> {
    let (handle, owner) = ready().await?;
    let project = work::create(
        &owner,
        NewProject {
            name: "Atomic hours".into(),
            partner: None,
            manager: None,
            starts_on: None,
            deadline: None,
            note: None,
            rate: None,
            service: None,
        },
    )
    .await?;
    let task = work::add_task(
        &owner,
        NewTask {
            id: project.id,
            name: "Design".into(),
            assignee: None,
            parent: None,
            priority: None,
            planned_hours: None,
            deadline: None,
            note: None,
        },
    )
    .await?;
    let input = || NewHours {
        task: task.id.clone(),
        hours: Decimal::from(2),
        day: Some("2026-10-13".into()),
        text: None,
        person: None,
    };
    handle
        .conn()
        .query(
            "DEFINE EVENT OVERWRITE test_refuses_attendance_create ON TABLE work_entry
             WHEN $event = 'CREATE' THEN { THROW '{\"code\":\"test.attendance_down\"}' };",
        )
        .await?
        .check()?;
    let failed = work::log(&owner, input())
        .await
        .expect_err("the attendance insert is forced to fail");
    assert_eq!(failed.code, "test.attendance_down");
    let mut response = handle
        .conn()
        .query("SELECT VALUE record::id(id) FROM project_hours")
        .await?;
    let lines: Vec<String> = response.take(0)?;
    assert!(
        lines.is_empty(),
        "a failed attendance copy rolls back the log"
    );
    handle
        .conn()
        .query("REMOVE EVENT test_refuses_attendance_create ON TABLE work_entry;")
        .await?
        .check()?;

    let logged = work::log(&owner, input()).await?;
    handle
        .conn()
        .query(
            "DEFINE EVENT OVERWRITE test_refuses_attendance_create ON TABLE work_entry
             WHEN $event = 'CREATE' THEN { THROW '{\"code\":\"test.attendance_down\"}' };",
        )
        .await?
        .check()?;
    let failed = work::correct(
        &owner,
        HoursChange {
            id: logged.id.clone(),
            version: logged.version,
            hours: Some(Decimal::from(4)),
            text: None,
        },
    )
    .await
    .expect_err("the attendance replacement is forced to fail");
    assert_eq!(failed.code, "test.attendance_down");
    let unchanged = work::hours_row(&handle, &logged.id).await?;
    assert_eq!(unchanged.hours, Decimal::from(2));
    assert_eq!(unchanged.version, logged.version);
    handle
        .conn()
        .query("REMOVE EVENT test_refuses_attendance_create ON TABLE work_entry;")
        .await?
        .check()?;
    let corrected = work::correct(
        &owner,
        HoursChange {
            id: logged.id.clone(),
            version: logged.version,
            hours: Some(Decimal::from(4)),
            text: None,
        },
    )
    .await?;
    assert_eq!(corrected.hours, Decimal::from(4));

    handle
        .conn()
        .query(
            "DEFINE EVENT OVERWRITE test_refuses_attendance_delete ON TABLE work_entry
             WHEN $event = 'DELETE' THEN { THROW '{\"code\":\"test.attendance_down\"}' };",
        )
        .await?
        .check()?;
    let failed = work::remove(&owner, &logged.id)
        .await
        .expect_err("the attendance removal is forced to fail");
    assert_eq!(failed.code, "test.attendance_down");
    assert!(
        work::hours_row(&handle, &logged.id).await.is_ok(),
        "a failed attendance removal rolls back the project deletion"
    );
    assert_eq!(entries::list(&owner, span()).await?.items.len(), 1);
    handle
        .conn()
        .query("REMOVE EVENT test_refuses_attendance_delete ON TABLE work_entry;")
        .await?
        .check()?;
    assert!(work::remove(&owner, &logged.id).await?.removed);
    assert!(entries::list(&owner, span()).await?.items.is_empty());
    Ok(())
}
