//! Calendar events (spec 178, B43): a repeat, an iCalendar file, and an
//! invitation accepted or declined. No amount is stored.

use xlarge_module_meetings::calendar::{
    self, Answering, EventChange, IcsFile, NewEvent, Reminder, Window,
};
use xlarge_platform::clock::Clock;
use xlarge_platform::context::Ctx;
use xlarge_platform::db::{Db, Handle, TenantId};
use xlarge_platform::error::Result;
use xlarge_platform::files::Store;
use xlarge_platform::identity::{self, NewUser, Role};
use xlarge_platform::tenant;

async fn workspace(db: &Db) -> Result<Handle> {
    workspace_in(db, "UTC").await
}

async fn workspace_in(db: &Db, timezone: &str) -> Result<Handle> {
    tenant::create(
        db,
        tenant::NewTenant {
            key: "acme".into(),
            name: "acme".into(),
            timezone: Some(timezone.into()),
            base_currency: None,
            state: None,
        },
    )
    .await?;
    xlarge_platform::entitlement::grant(db, "acme", "meetings", None, None).await?;
    let handle = db.tenant(&TenantId::parse("acme")?).await?;
    identity::migrate(&handle).await?;
    xlarge_module_meetings::migrate(&handle).await?;
    Ok(handle)
}

async fn signed_in(db: &Db, handle: &Handle, email: &str, role: Role) -> Result<Ctx> {
    identity::create_user(
        handle,
        NewUser {
            email: email.into(),
            name: email.into(),
            role,
            password: Some("a long enough password".into()),
        },
    )
    .await?;
    let grant = identity::sign_in(handle, email, "a long enough password").await?;
    Ctx::open(db, &Store::in_memory(), "acme", &grant.token).await
}

#[tokio::test]
async fn a_weekly_event_exports_imports_and_is_accepted() -> Result<()> {
    let schema = xlarge_module_meetings::SCHEMA;
    let start = schema
        .find("DEFINE TABLE OVERWRITE calendar_event")
        .expect("the event table");
    let slice = &schema[start..];
    assert!(slice.contains("PERMISSIONS FOR select FULL"));
    assert!(slice.contains("DEFINE TABLE OVERWRITE calendar_invite"));
    let lower = slice.to_ascii_lowercase();
    assert!(!lower.contains("amount"));
    assert!(!lower.contains("price"));

    let db = Db::in_memory().await?;
    let handle = workspace(&db).await?;
    let owner = signed_in(&db, &handle, "ada@example.com", Role::Owner).await?;
    let guest = signed_in(&db, &handle, "sam@example.com", Role::Staff).await?;

    let made = calendar::add(
        &owner,
        NewEvent {
            title: "Standup".into(),
            starts_at: "2026-10-13T09:00:00Z".into(),
            ends_at: "2026-10-13T09:30:00Z".into(),
            rrule: Some("FREQ=WEEKLY;COUNT=3".into()),
            people: vec!["sam@example.com".into(), "ada@example.com".into()],
            reminders: Vec::new(),
        },
    )
    .await?;
    assert_eq!(
        made.rrule.as_deref(),
        Some("FREQ=WEEKLY;INTERVAL=1;COUNT=3")
    );

    let listed = calendar::events(
        &owner,
        Window {
            from: "2026-10-13".into(),
            to: "2026-10-27".into(),
        },
    )
    .await?;
    assert_eq!(listed.len(), 3);
    assert_eq!(listed[0].day, "2026-10-13");
    assert_eq!(listed[1].day, "2026-10-20");
    assert_eq!(listed[2].day, "2026-10-27");
    assert!(listed.iter().all(|row| row.id == made.id));

    let bad = calendar::add(
        &owner,
        NewEvent {
            title: "Yearly".into(),
            starts_at: "2026-10-13T09:00:00Z".into(),
            ends_at: "2026-10-13T10:00:00Z".into(),
            rrule: Some("FREQ=YEARLY".into()),
            people: Vec::new(),
            reminders: Vec::new(),
        },
    )
    .await;
    assert_eq!(bad.expect_err("yearly").code, "meetings.bad_rrule");

    let unanswered = calendar::answer(
        &owner,
        Answering {
            event: made.id.clone(),
            answer: "accepted".into(),
        },
    )
    .await;
    assert_eq!(
        unanswered.expect_err("the organiser is not invited").code,
        "meetings.not_invited"
    );
    let answered = calendar::answer(
        &guest,
        Answering {
            event: made.id.clone(),
            answer: "accepted".into(),
        },
    )
    .await?;
    assert_eq!(answered.answer, "accepted");

    let file = calendar::export_ics(&owner, &made.id).await?;
    assert!(file.text.contains("RRULE:FREQ=WEEKLY;INTERVAL=1;COUNT=3"));
    assert!(file.text.contains("SUMMARY:Standup"));
    assert!(file.text.contains("PARTSTAT=ACCEPTED"));
    assert!(file.text.contains("mailto:sam@example.com"));
    assert!(!file.text.to_ascii_lowercase().contains("amount"));

    let imported = calendar::import_ics(
        &owner,
        IcsFile {
            text: "BEGIN:VCALENDAR\r\nBEGIN:VEVENT\r\nSUMMARY:Planning\r\nDTSTART:20261102T090000Z\r\nDTEND:20261102T100000Z\r\nRRULE:FREQ=DAILY;INTERVAL=1;COUNT=2\r\nATTENDEE:mailto:sam@example.com\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n".into(),
        },
    )
    .await?;
    assert_eq!(imported.items.len(), 1);
    assert_eq!(
        imported.items[0].rrule.as_deref(),
        Some("FREQ=DAILY;INTERVAL=1;COUNT=2")
    );
    let days = calendar::events(
        &guest,
        Window {
            from: "2026-11-02".into(),
            to: "2026-11-03".into(),
        },
    )
    .await?;
    assert_eq!(days.len(), 2);
    let declined = calendar::answer(
        &guest,
        Answering {
            event: imported.items[0].id.clone(),
            answer: "declined".into(),
        },
    )
    .await?;
    assert_eq!(declined.answer, "declined");
    let again = calendar::export_ics(&owner, &imported.items[0].id).await?;
    assert!(again.text.contains("PARTSTAT=DECLINED"));
    Ok(())
}

async fn notices(handle: &Handle, title: &str, who: Option<&str>) -> Result<i64> {
    let query = match who {
        Some(_) => {
            "SELECT VALUE count() FROM notification
             WHERE params.title = $title AND user = $who
             GROUP ALL"
        }
        None => "SELECT VALUE count() FROM notification WHERE params.title = $title GROUP ALL",
    };
    let mut response = handle
        .conn()
        .query(query)
        .bind(("title", title.to_string()))
        .bind(("who", who.unwrap_or_default().to_string()))
        .await
        .map_err(xlarge_platform::error::AppError::from)?;
    let count: Option<i64> = response
        .take(0)
        .map_err(xlarge_platform::error::AppError::from)?;
    Ok(count.unwrap_or(0))
}

async fn mailed(handle: &Handle, address: &str) -> Result<i64> {
    let mut response = handle
        .conn()
        .query(
            "SELECT VALUE count() FROM mail
             WHERE kind = 'meetings.reminder' AND address = $address GROUP ALL",
        )
        .bind(("address", address.to_string()))
        .await
        .map_err(xlarge_platform::error::AppError::from)?;
    let count: Option<i64> = response
        .take(0)
        .map_err(xlarge_platform::error::AppError::from)?;
    Ok(count.unwrap_or(0))
}

#[tokio::test]
async fn a_reminder_is_sent_once_to_the_organiser_and_the_guests_who_did_not_decline() -> Result<()>
{
    let db = Db::in_memory()
        .await?
        .with_clock(Clock::fixed("2026-10-13T08:30:00Z").expect("a clock"));
    let handle = workspace(&db).await?;
    let owner = signed_in(&db, &handle, "ada@example.com", Role::Owner).await?;
    let guest = signed_in(&db, &handle, "sam@example.com", Role::Staff).await?;
    let away = signed_in(&db, &handle, "lee@example.com", Role::Staff).await?;

    // It runs from the job seed, once, every minute.
    xlarge_module_meetings::seed(&handle).await?;
    let job = xlarge_platform::jobs::get(&handle, "meetings.send_reminders")
        .await?
        .expect("the reminder job");
    assert_eq!(job.action, "meetings.send_reminders");
    assert_eq!(job.every_seconds, Some(60));

    let made = calendar::add(
        &owner,
        NewEvent {
            title: "Planning".into(),
            starts_at: "2026-10-13T10:00:00Z".into(),
            ends_at: "2026-10-13T11:00:00Z".into(),
            rrule: None,
            people: vec!["sam@example.com".into(), "lee@example.com".into()],
            reminders: vec![Reminder {
                minutes: 30,
                notification: true,
                mail: true,
            }],
        },
    )
    .await?;
    calendar::answer(
        &guest,
        Answering {
            event: made.id.clone(),
            answer: "accepted".into(),
        },
    )
    .await?;
    calendar::answer(
        &away,
        Answering {
            event: made.id.clone(),
            answer: "declined".into(),
        },
    )
    .await?;

    // Half past eight is before half past nine: nothing is due.
    assert_eq!(calendar::send_due(&owner).await?, 0);
    db.set_clock(Clock::fixed("2026-10-13T09:31:00Z").expect("a clock"));
    let sent = calendar::send_due(&owner).await?;
    assert_eq!(sent, 4, "the organiser and the guest, by bell and by mail");
    assert_eq!(
        notices(&handle, "Planning", Some(&owner.principal().user)).await?,
        1
    );
    assert_eq!(
        notices(&handle, "Planning", Some(&guest.principal().user)).await?,
        1
    );
    // Never for a guest who declined: neither the bell nor the mail.
    assert_eq!(
        notices(&handle, "Planning", Some(&away.principal().user)).await?,
        0
    );
    assert_eq!(mailed(&handle, "lee@example.com").await?, 0);
    assert_eq!(mailed(&handle, "ada@example.com").await?, 1);
    assert_eq!(mailed(&handle, "sam@example.com").await?, 1);
    // A second pass at the same minute sends nothing again.
    assert_eq!(calendar::send_due(&owner).await?, 0);

    // Each repeat carries its own reminder.
    calendar::add(
        &owner,
        NewEvent {
            title: "Weekly".into(),
            starts_at: "2026-10-13T10:00:00Z".into(),
            ends_at: "2026-10-13T10:30:00Z".into(),
            rrule: Some("FREQ=WEEKLY;COUNT=2".into()),
            people: Vec::new(),
            reminders: vec![Reminder {
                minutes: 10,
                notification: true,
                mail: false,
            }],
        },
    )
    .await?;
    db.set_clock(Clock::fixed("2026-10-13T09:51:00Z").expect("a clock"));
    assert_eq!(calendar::send_due(&owner).await?, 1);
    db.set_clock(Clock::fixed("2026-10-20T09:51:00Z").expect("a clock"));
    assert_eq!(calendar::send_due(&owner).await?, 1);
    assert_eq!(
        notices(&handle, "Weekly", Some(&owner.principal().user)).await?,
        2,
        "one for each repeat"
    );

    // A moved event moves its reminders: the old minute sends nothing, the
    // new one does.
    let moved = calendar::add(
        &owner,
        NewEvent {
            title: "Moved".into(),
            starts_at: "2026-10-21T10:00:00Z".into(),
            ends_at: "2026-10-21T11:00:00Z".into(),
            rrule: None,
            people: Vec::new(),
            reminders: vec![Reminder {
                minutes: 60,
                notification: true,
                mail: false,
            }],
        },
    )
    .await?;
    db.set_clock(Clock::fixed("2026-10-21T08:31:00Z").expect("a clock"));
    calendar::update(
        &owner,
        EventChange {
            id: moved.id.clone(),
            version: 1,
            title: None,
            starts_at: Some("2026-10-21T12:00:00Z".into()),
            ends_at: Some("2026-10-21T13:00:00Z".into()),
            rrule: None,
            reminders: None,
        },
    )
    .await?;
    // The old reminder, at nine, is gone; the new one, at eleven, is not yet.
    db.set_clock(Clock::fixed("2026-10-21T09:31:00Z").expect("a clock"));
    assert_eq!(calendar::send_due(&owner).await?, 0);
    db.set_clock(Clock::fixed("2026-10-21T11:01:00Z").expect("a clock"));
    assert_eq!(calendar::send_due(&owner).await?, 1);
    assert_eq!(
        notices(&handle, "Moved", Some(&owner.principal().user)).await?,
        1
    );

    // A reminder nobody asked for is refused, not guessed at.
    let bad = calendar::add(
        &owner,
        NewEvent {
            title: "Nowhere".into(),
            starts_at: "2026-10-22T10:00:00Z".into(),
            ends_at: "2026-10-22T11:00:00Z".into(),
            rrule: None,
            people: Vec::new(),
            reminders: vec![Reminder {
                minutes: 5,
                notification: false,
                mail: false,
            }],
        },
    )
    .await;
    assert_eq!(bad.expect_err("nowhere").code, "meetings.bad_reminder");
    Ok(())
}

async fn title_on(ctx: &Ctx, day: &str) -> Result<String> {
    let rows = calendar::events(
        ctx,
        Window {
            from: day.into(),
            to: day.into(),
        },
    )
    .await?;
    Ok(rows.into_iter().next().expect("an event").title)
}

fn change(id: &str, version: i64, title: &str) -> EventChange {
    EventChange {
        id: id.to_string(),
        version,
        title: Some(title.to_string()),
        starts_at: None,
        ends_at: None,
        rrule: None,
        reminders: None,
    }
}

/// Someone who did not organise the event cannot change it, and a second
/// write at the same version does not land.
#[tokio::test]
async fn only_the_organiser_changes_an_event_and_only_at_its_version() -> Result<()> {
    let db = Db::in_memory().await?;
    let handle = workspace(&db).await?;
    let owner = signed_in(&db, &handle, "ada@example.com", Role::Owner).await?;
    let other = signed_in(&db, &handle, "bey@example.com", Role::Manager).await?;
    let made = calendar::add(
        &owner,
        NewEvent {
            title: "Plan".into(),
            starts_at: "2026-10-13T09:00:00Z".into(),
            ends_at: "2026-10-13T10:00:00Z".into(),
            rrule: None,
            people: Vec::new(),
            reminders: Vec::new(),
        },
    )
    .await?;
    assert_eq!(
        calendar::update(&other, change(&made.id, 1, "Taken"))
            .await
            .expect_err("not the organiser")
            .code,
        "meetings.not_yours"
    );
    assert_eq!(title_on(&owner, "2026-10-13").await?, "Plan");
    assert_eq!(
        calendar::update(&owner, change(&made.id, 0, "Early"))
            .await
            .expect_err("an old version")
            .code,
        "meetings.stale"
    );
    assert_eq!(title_on(&owner, "2026-10-13").await?, "Plan");
    calendar::update(&owner, change(&made.id, 1, "Later")).await?;
    assert_eq!(title_on(&owner, "2026-10-13").await?, "Later");
    assert_eq!(
        calendar::update(&owner, change(&made.id, 1, "Again"))
            .await
            .expect_err("the version already used")
            .code,
        "meetings.stale"
    );
    assert_eq!(title_on(&owner, "2026-10-13").await?, "Later");
    Ok(())
}

/// A job that was stopped across the start still sends the reminder that
/// came due before the start. It is sent once.
#[tokio::test]
async fn a_reminder_still_goes_out_when_the_job_was_stopped_across_the_start() -> Result<()> {
    let db = Db::in_memory()
        .await?
        .with_clock(Clock::fixed("2026-10-13T08:30:00Z").expect("a clock"));
    let handle = workspace(&db).await?;
    let owner = signed_in(&db, &handle, "ada@example.com", Role::Owner).await?;
    calendar::add(
        &owner,
        NewEvent {
            title: "Late".into(),
            starts_at: "2026-10-13T10:00:00Z".into(),
            ends_at: "2026-10-13T11:00:00Z".into(),
            rrule: None,
            people: Vec::new(),
            reminders: vec![Reminder {
                minutes: 30,
                notification: true,
                mail: false,
            }],
        },
    )
    .await?;
    // Half past nine was the reminder. The job did not run until five past ten.
    db.set_clock(Clock::fixed("2026-10-13T10:05:00Z").expect("a clock"));
    assert_eq!(calendar::send_due(&owner).await?, 1);
    assert_eq!(
        notices(&handle, "Late", Some(&owner.principal().user)).await?,
        1
    );
    assert_eq!(calendar::send_due(&owner).await?, 0);
    // One that is not due yet is not sent just because another one was late.
    calendar::add(
        &owner,
        NewEvent {
            title: "Tomorrow".into(),
            starts_at: "2026-10-14T10:00:00Z".into(),
            ends_at: "2026-10-14T11:00:00Z".into(),
            rrule: None,
            people: Vec::new(),
            reminders: vec![Reminder {
                minutes: 30,
                notification: true,
                mail: false,
            }],
        },
    )
    .await?;
    assert_eq!(calendar::send_due(&owner).await?, 0);
    Ok(())
}

/// A monthly event is still on its month a year after it was made, and its
/// reminder still goes out: a month is a calendar month, not four weeks.
#[tokio::test]
async fn a_monthly_event_and_its_reminder_still_come_a_year_later() -> Result<()> {
    let db = Db::in_memory().await?;
    let handle = workspace_in(&db, "Europe/Istanbul").await?;
    let owner = signed_in(&db, &handle, "ada@example.com", Role::Owner).await?;
    let made = calendar::add(
        &owner,
        NewEvent {
            title: "Month start".into(),
            starts_at: "2026-01-01T09:00:00".into(),
            ends_at: "2026-01-01T10:00:00".into(),
            rrule: Some("FREQ=MONTHLY".into()),
            people: Vec::new(),
            reminders: vec![Reminder {
                minutes: 30,
                notification: true,
                mail: false,
            }],
        },
    )
    .await?;
    assert_eq!(made.rrule.as_deref(), Some("FREQ=MONTHLY;INTERVAL=1"));

    // The thirteenth occurrence, January 2027, is still on its month, at the
    // same nine in the morning in Istanbul.
    let later = calendar::events(
        &owner,
        Window {
            from: "2027-01-01".into(),
            to: "2027-01-31".into(),
        },
    )
    .await?;
    assert_eq!(
        later.len(),
        1,
        "the monthly event is on its month a year later"
    );
    assert_eq!(later[0].day, "2027-01-01");
    assert_eq!(later[0].starts_at, "2027-01-01T06:00:00+00:00");

    // The fourteenth, February 2027, still carries its reminder.
    db.set_clock(Clock::fixed("2027-02-01T05:31:00Z").expect("a clock"));
    assert_eq!(
        calendar::send_due(&owner).await?,
        1,
        "the reminder of a monthly occurrence a year later"
    );
    assert_eq!(
        notices(&handle, "Month start", Some(&owner.principal().user)).await?,
        1
    );
    Ok(())
}

/// A monthly event keeps its local clock when the clocks change, and is still
/// on its month: its fourteenth occurrence is an hour later in UTC.
#[tokio::test]
async fn a_monthly_event_keeps_its_local_clock_across_daylight_saving() -> Result<()> {
    let db = Db::in_memory().await?;
    let handle = workspace_in(&db, "Europe/Berlin").await?;
    let owner = signed_in(&db, &handle, "ada@example.com", Role::Owner).await?;
    calendar::add(
        &owner,
        NewEvent {
            title: "Monthly".into(),
            starts_at: "2025-10-01T09:00:00".into(),
            ends_at: "2025-10-01T10:00:00".into(),
            rrule: Some("FREQ=MONTHLY".into()),
            people: Vec::new(),
            reminders: Vec::new(),
        },
    )
    .await?;

    // October was summer time (07:00 UTC here); November 2026 is winter time
    // (08:00 UTC), at the same nine in the morning.
    let later = calendar::events(
        &owner,
        Window {
            from: "2026-11-01".into(),
            to: "2026-11-30".into(),
        },
    )
    .await?;
    assert_eq!(later.len(), 1, "the monthly event is still on its month");
    assert_eq!(later[0].day, "2026-11-01");
    assert_eq!(later[0].starts_at, "2026-11-01T08:00:00+00:00");
    Ok(())
}

/// A closed account gets no reminder, neither by the bell nor by mail, even
/// though it was invited while its account was open. The organiser still gets
/// theirs.
#[tokio::test]
async fn a_closed_account_gets_no_reminder_by_bell_or_mail() -> Result<()> {
    let db = Db::in_memory()
        .await?
        .with_clock(Clock::fixed("2026-10-13T08:30:00Z").expect("a clock"));
    let handle = workspace(&db).await?;
    let owner = signed_in(&db, &handle, "ada@example.com", Role::Owner).await?;
    let guest = signed_in(&db, &handle, "sam@example.com", Role::Staff).await?;

    let made = calendar::add(
        &owner,
        NewEvent {
            title: "Planning".into(),
            starts_at: "2026-10-13T10:00:00Z".into(),
            ends_at: "2026-10-13T11:00:00Z".into(),
            rrule: None,
            people: vec!["sam@example.com".into()],
            reminders: vec![Reminder {
                minutes: 30,
                notification: true,
                mail: true,
            }],
        },
    )
    .await?;
    calendar::answer(
        &guest,
        Answering {
            event: made.id.clone(),
            answer: "accepted".into(),
        },
    )
    .await?;

    // The account is closed after the invitation.
    identity::set_state(&handle, "sam@example.com", identity::UserState::Disabled).await?;

    db.set_clock(Clock::fixed("2026-10-13T09:31:00Z").expect("a clock"));
    let sent = calendar::send_due(&owner).await?;
    assert_eq!(sent, 2, "only the organiser, by bell and by mail");
    assert_eq!(
        notices(&handle, "Planning", Some(&owner.principal().user)).await?,
        1
    );
    assert_eq!(
        notices(&handle, "Planning", Some(&guest.principal().user)).await?,
        0,
        "a closed account gets no reminder bell"
    );
    assert_eq!(mailed(&handle, "ada@example.com").await?, 1);
    assert_eq!(
        mailed(&handle, "sam@example.com").await?,
        0,
        "a closed account gets no reminder mail"
    );
    Ok(())
}
