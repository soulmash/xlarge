//! Every rule this module promises (spec 120), with a test that tries to break
//! it: a training good for twelve months, its records banded and rung to the
//! person and their manager once; a certification of its own; a correction
//! replacing a record once; a badge held once, its name read through the link,
//! revoked twice without a fault; and one workspace's never another's.

use rust_decimal::Decimal;
use xlarge_module_employees::model::{Linking, NewEmployee};
use xlarge_module_trainings::courses;
use xlarge_module_trainings::model::{Awarding, NewBadge, NewRecord, NewTraining, RecordFilter};
use xlarge_platform::clock::Clock;
use xlarge_platform::context::Ctx;
use xlarge_platform::db::{Db, Handle, TenantId};
use xlarge_platform::error::{AppError, Result};
use xlarge_platform::files::Store;
use xlarge_platform::identity::{self, NewUser, Role};
use xlarge_platform::tenant;

async fn workspace(db: &Db, key: &str) -> Result<Handle> {
    tenant::create(
        db,
        tenant::NewTenant {
            key: key.into(),
            name: key.into(),
            timezone: None,
            base_currency: None,
            state: None,
        },
    )
    .await?;
    for module in ["trainings", "employees", "departments"] {
        xlarge_platform::entitlement::grant(db, key, module, None, None).await?;
    }
    let handle = db.tenant(&TenantId::parse(key)?).await?;
    identity::migrate(&handle).await?;
    xlarge_module_departments::migrate(&handle).await?;
    xlarge_module_employees::migrate(&handle).await?;
    xlarge_module_trainings::migrate(&handle).await?;
    xlarge_module_trainings::seed(&handle).await?;
    Ok(handle)
}

async fn signed_in(db: &Db, handle: &Handle, key: &str, email: &str, role: Role) -> Result<Ctx> {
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
    Ctx::open(db, &Store::in_memory(), key, &grant.token).await
}

/// A staff card, its manager and account where given.
async fn a_card(
    handle: &Handle,
    name: &str,
    manager: Option<&str>,
    of: Option<&Ctx>,
) -> Result<String> {
    let made = xlarge_module_employees::actions::create(
        handle,
        "system",
        NewEmployee {
            name: name.into(),
            phone: None,
            position: None,
            department: None,
            manager: manager.map(str::to_string),
            hired_at: Some("2020-01-01".into()),
        },
    )
    .await?;
    if let Some(person) = of {
        xlarge_module_employees::actions::link_user(
            handle,
            Linking {
                id: made.id.clone(),
                version: made.version,
                user: Some(Some(person.actor().to_string())),
            },
        )
        .await?;
    }
    Ok(made.id)
}

fn refused_with(found: Result<impl std::fmt::Debug>, code: &str) {
    match found {
        Err(err) => assert_eq!(err.code, code, "{err:?}"),
        Ok(answer) => panic!("expected {code}, got {answer:?}"),
    }
}

fn completed(card: &str, training: Option<&str>, title: Option<&str>, on: &str) -> NewRecord {
    NewRecord {
        employee: Some(card.into()),
        id: None,
        training: training.map(str::to_string),
        title: title.map(str::to_string),
        completed_on: on.into(),
        expires_on: None,
        file: None,
        corrects: None,
    }
}

async fn told(handle: &Handle, user: &str) -> Result<Vec<String>> {
    let mut found = handle
        .conn()
        .query("SELECT VALUE code FROM notification WHERE user = $user ORDER BY code")
        .bind(("user", user.to_string()))
        .await
        .map_err(AppError::from)?;
    let codes: Vec<String> = found.take(0).map_err(AppError::from)?;
    Ok(codes)
}

// invariant 494
// invariant 508
#[tokio::test]
async fn a_twelve_month_training_is_banded_and_rings_the_person_and_their_manager_once()
-> Result<()> {
    let db = Db::in_memory()
        .await?
        .with_clock(Clock::fixed("2026-10-14T09:00:00Z").expect("an instant"));
    let handle = workspace(&db, "acme").await?;
    let mia = signed_in(&db, &handle, "acme", "mia@example.com", Role::Manager).await?;
    let ada = signed_in(&db, &handle, "acme", "ada@example.com", Role::Staff).await?;
    let boss = a_card(&handle, "Mia Manager", None, Some(&mia)).await?;
    let ada_card = a_card(&handle, "Ada Lovelace", Some(&boss), Some(&ada)).await?;
    let bob_card = a_card(&handle, "Bob Kahn", Some(&boss), None).await?;
    let cem_card = a_card(&handle, "Cem Kaya", None, None).await?;
    courses::create_training(
        &mia,
        NewTraining {
            code: "fire-1".into(),
            title: "Fire safety".into(),
            kind: "statutory".into(),
            hours: Some(Decimal::from(4)),
            validity_months: Some(12),
        },
    )
    .await?;
    refused_with(
        courses::create_training(
            &mia,
            NewTraining {
                code: "FIRE-1".into(),
                title: "Again".into(),
                kind: "internal".into(),
                hours: None,
                validity_months: None,
            },
        )
        .await,
        "trainings.code_taken",
    );
    // Ada's expires in twenty days, Bob's has expired, Cem's is good.
    let ada_fire = courses::add_record(
        &mia,
        completed(&ada_card, Some("FIRE-1"), None, "2025-11-03"),
    )
    .await?;
    assert_eq!(ada_fire.row.expires_on.as_deref(), Some("2026-11-03"));
    assert_eq!(ada_fire.standing, "due");
    let bob_fire = courses::add_record(
        &mia,
        completed(&bob_card, Some("FIRE-1"), None, "2025-09-01"),
    )
    .await?;
    assert_eq!(bob_fire.standing, "expired");
    let cem_fire = courses::add_record(
        &mia,
        completed(&cem_card, Some("FIRE-1"), None, "2026-10-01"),
    )
    .await?;
    assert_eq!(cem_fire.standing, "valid");
    // A forklift card, no training's, with its own expiry ten days on.
    let mut forklift = completed(&cem_card, None, Some("Forklift licence"), "2021-10-24");
    forklift.expires_on = Some("2026-10-24".into());
    let card = courses::add_record(&mia, forklift).await?;
    assert_eq!(
        (card.row.title.as_str(), card.standing.as_str()),
        ("Forklift licence", "due")
    );
    refused_with(
        courses::add_record(
            &mia,
            completed(&cem_card, Some("FIRE-1"), Some("Both"), "2026-10-01"),
        )
        .await,
        "trainings.training_or_title",
    );
    // Due within thirty days: Ada's and the forklift card, counted, never kept.
    let due = courses::records(
        &mia,
        RecordFilter {
            standing: Some("due".into()),
            ..RecordFilter::default()
        },
    )
    .await?;
    assert_eq!(due.rows.len(), 2);
    // Newest completed first.
    let all = courses::records(&mia, RecordFilter::default()).await?;
    let days: Vec<&str> = all
        .rows
        .iter()
        .map(|one| one.row.completed_on.as_str())
        .collect();
    assert_eq!(
        days,
        ["2026-10-01", "2025-11-03", "2025-09-01", "2021-10-24"]
    );

    // The bell: Ada of hers, Mia of Ada's and of Bob's; however often it runs.
    xlarge_platform::notify::evaluate(&mia).await?;
    xlarge_platform::notify::evaluate(&mia).await?;
    assert_eq!(
        told(&handle, ada.actor()).await?,
        ["trainings.alert.expiring"]
    );
    assert_eq!(
        told(&handle, mia.actor()).await?,
        [
            "trainings.alert.expired_theirs",
            "trainings.alert.expiring_theirs"
        ]
    );
    Ok(())
}

#[tokio::test]
async fn a_record_is_corrected_by_a_new_one_once() -> Result<()> {
    let db = Db::in_memory()
        .await?
        .with_clock(Clock::fixed("2026-10-14T09:00:00Z").expect("an instant"));
    let handle = workspace(&db, "acme").await?;
    let mia = signed_in(&db, &handle, "acme", "mia@example.com", Role::Manager).await?;
    let ada = a_card(&handle, "Ada Lovelace", None, None).await?;
    let bob = a_card(&handle, "Bob Kahn", None, None).await?;
    let wrong =
        courses::add_record(&mia, completed(&ada, None, Some("First aid"), "2026-09-01")).await?;
    let mut fixing = completed(&ada, None, Some("First aid"), "2026-08-01");
    fixing.corrects = Some(wrong.row.id.clone());
    let fixed = courses::add_record(&mia, fixing.clone()).await?;
    assert_eq!(fixed.row.corrects.as_deref(), Some(wrong.row.id.as_str()));
    let old = courses::record_row(&handle, &wrong.row.id).await?;
    assert_eq!(old.replaced_by.as_deref(), Some(fixed.row.id.as_str()));
    refused_with(
        courses::add_record(&mia, fixing).await,
        "trainings.replaced_already",
    );
    let mut theirs = completed(&bob, None, Some("First aid"), "2026-08-01");
    theirs.corrects = Some(fixed.row.id.clone());
    refused_with(
        courses::add_record(&mia, theirs).await,
        "trainings.not_their_record",
    );
    // The replaced one is not listed.
    let listed = courses::records(&mia, RecordFilter::default()).await?;
    assert_eq!(listed.rows.len(), 1);
    // And the database keeps it as it was.
    let refused = handle
        .guarded("UPDATE type::record('training_record', $id) SET replaced_by = NONE;")
        .bind("id", &wrong.row.id)
        .run()
        .await
        .map(|_| ());
    refused_with(refused, "trainings.replaced_already");
    Ok(())
}

// invariant 490
// invariant 506
// invariant 548
#[tokio::test]
async fn a_badge_is_held_once_and_shows_its_name_through_the_link() -> Result<()> {
    let db = Db::in_memory().await?;
    let handle = workspace(&db, "acme").await?;
    let mia = signed_in(&db, &handle, "acme", "mia@example.com", Role::Manager).await?;
    let staff = signed_in(&db, &handle, "acme", "sam@example.com", Role::Staff).await?;
    let ada = a_card(&handle, "Ada Lovelace", None, None).await?;
    refused_with(
        courses::add_badge(
            &staff,
            NewBadge {
                name: "Hero".into(),
                icon: "star".into(),
            },
        )
        .await,
        "trainings.admin_only",
    );
    refused_with(
        courses::add_badge(
            &mia,
            NewBadge {
                name: "Hero".into(),
                icon: "unicorn".into(),
            },
        )
        .await,
        "trainings.no_such_icon",
    );
    let badges = courses::add_badge(
        &mia,
        NewBadge {
            name: "Safety champion".into(),
            icon: "shield-check".into(),
        },
    )
    .await?;
    let badge = badges[0].clone();
    let awarding = || Awarding {
        badge: badge.id.clone(),
        employee: Some(ada.clone()),
        id: None,
        note: Some("For the spill drill".into()),
    };
    let given = courses::award(&mia, awarding()).await?;
    assert_eq!(
        (given.badge_name.as_str(), given.awarded_by.as_str()),
        ("Safety champion", "mia@example.com")
    );
    refused_with(
        courses::award(&mia, awarding()).await,
        "trainings.held_already",
    );
    // Renamed, every award says the new name.
    courses::rename_badge(
        &mia,
        xlarge_module_trainings::model::At {
            id: badge.id.clone(),
            version: badge.version,
        },
        "Safety star",
    )
    .await?;
    let on_card = courses::of_card(&mia, &ada).await?;
    assert_eq!(on_card.badges.len(), 1);
    assert_eq!(on_card.badges[0].badge_name, "Safety star");
    // Revoked twice: the second changes nothing and is no fault; then it may
    // be awarded again.
    let revoked = courses::revoke(&mia, &given.id).await?;
    assert!(revoked.revoked_at.is_some());
    let again = courses::revoke(&mia, &given.id).await?;
    assert_eq!(again.revoked_at, revoked.revoked_at);
    assert!(courses::of_card(&mia, &ada).await?.badges.is_empty());
    courses::award(&mia, awarding()).await?;
    Ok(())
}

// invariant 541
// invariant 542
// invariant 989
#[tokio::test]
async fn one_workspace_s_trainings_and_badges_are_another_s_never() -> Result<()> {
    let db = Db::in_memory().await?;
    let handle = workspace(&db, "acme").await?;
    let mia = signed_in(&db, &handle, "acme", "mia@example.com", Role::Manager).await?;
    let ada = a_card(&handle, "Ada Lovelace", None, None).await?;
    courses::add_badge(
        &mia,
        NewBadge {
            name: "Hero".into(),
            icon: "star".into(),
        },
    )
    .await?;
    let record = courses::add_record(
        &mia,
        completed(&ada, None, Some("Forklift licence"), "2026-01-01"),
    )
    .await?;
    let other = workspace(&db, "globex").await?;
    let stranger = signed_in(&db, &other, "globex", "sam@example.com", Role::Owner).await?;
    assert!(courses::badges(&other).await?.is_empty());
    assert!(courses::trainings(&other).await?.is_empty());
    assert!(
        courses::records(&stranger, RecordFilter::default())
            .await?
            .rows
            .is_empty()
    );
    refused_with(
        courses::record_row(&other, &record.row.id).await,
        "trainings.no_such_record",
    );
    refused_with(
        courses::of_card(&stranger, &ada).await,
        "trainings.no_such_card",
    );
    Ok(())
}

#[tokio::test]
async fn a_validity_past_the_calendar_is_refused() -> Result<()> {
    let at = chrono::NaiveDate::from_ymd_opt(262142, 12, 15)
        .expect("a day")
        .and_hms_opt(12, 0, 0)
        .expect("a time")
        .and_utc();
    let db = Db::in_memory().await?.with_clock(Clock::Fixed(at));
    let handle = workspace(&db, "acme").await?;
    let mia = signed_in(&db, &handle, "acme", "mia@example.com", Role::Manager).await?;
    let ada = a_card(&handle, "Ada Lovelace", None, None).await?;
    courses::create_training(
        &mia,
        NewTraining {
            code: "edge".into(),
            title: "At the end of the calendar".into(),
            kind: "internal".into(),
            hours: None,
            validity_months: Some(1),
        },
    )
    .await?;
    refused_with(
        courses::add_record(&mia, completed(&ada, Some("edge"), None, "+262142-12-01")).await,
        "trainings.bad_validity",
    );
    // `records` adds the due window to today, and this clock sits on the last
    // month the calendar can name, so the count is read from the table.
    let found: Vec<String> = handle
        .conn()
        .query("SELECT VALUE id FROM training_record")
        .await
        .map_err(AppError::from)?
        .take(0)
        .map_err(AppError::from)?;
    assert!(
        found.is_empty(),
        "a date the calendar cannot hold writes no record"
    );
    Ok(())
}
