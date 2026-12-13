//! Every rule this module promises (spec 118), with a test that tries to break
//! it: a personnel card read and changed by the person themself and HR alone,
//! the notes HR's; the coming week's birthdays by day, never a year; an
//! emergency contact cleared once its person has left; and one workspace's
//! cards another's never.

use serde_json::json;
use xlarge_module_employees::model::{Leaving, Linking, NewEmployee};
use xlarge_module_personnel::card;
use xlarge_module_personnel::model::{NewSchool, Photo, SchoolAt};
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
            timezone: None,
            base_currency: None,
            state: None,
        },
    )
    .await?;
    for module in ["personnel", "employees", "departments"] {
        xlarge_platform::entitlement::grant(db, key, module, None, None).await?;
    }
    let handle = db.tenant(&TenantId::parse(key)?).await?;
    identity::migrate(&handle).await?;
    xlarge_module_departments::migrate(&handle).await?;
    xlarge_module_employees::migrate(&handle).await?;
    xlarge_module_personnel::migrate(&handle).await?;
    xlarge_module_personnel::seed(&handle).await?;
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

/// A staff card, linked to the account where one is given.
async fn a_card(handle: &Handle, by: &Ctx, name: &str, of: Option<&Ctx>) -> Result<String> {
    let made = xlarge_module_employees::actions::create(
        handle,
        by.actor(),
        NewEmployee {
            name: name.into(),
            phone: None,
            position: None,
            department: None,
            manager: None,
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

struct Ready {
    db: Db,
    handle: Handle,
    owner: Ctx,
    manager: Ctx,
    ada: Ctx,
    bob: Ctx,
    ada_card: String,
    bob_card: String,
}

async fn ready() -> Result<Ready> {
    let db = Db::in_memory()
        .await?
        .with_clock(Clock::fixed("2026-10-14T09:00:00Z").expect("an instant"));
    let handle = workspace(&db, "acme").await?;
    let owner = signed_in(&db, &handle, "acme", "olga@example.com", Role::Owner).await?;
    let manager = signed_in(&db, &handle, "acme", "mia@example.com", Role::Manager).await?;
    let ada = signed_in(&db, &handle, "acme", "ada@example.com", Role::Staff).await?;
    let bob = signed_in(&db, &handle, "acme", "bob@example.com", Role::Operator).await?;
    let ada_card = a_card(&handle, &owner, "Ada Lovelace", Some(&ada)).await?;
    let bob_card = a_card(&handle, &owner, "Bob Kahn", Some(&bob)).await?;
    Ok(Ready {
        db,
        handle,
        owner,
        manager,
        ada,
        bob,
        ada_card,
        bob_card,
    })
}

fn refused_with(found: Result<impl std::fmt::Debug>, code: &str) {
    match found {
        Err(err) => assert_eq!(err.code, code, "{err:?}"),
        Ok(answer) => panic!("expected {code}, got {answer:?}"),
    }
}

#[tokio::test]
async fn a_personnel_card_is_the_person_s_and_hr_s_and_nobody_else_s() -> Result<()> {
    let world = ready().await?;
    // Her own, from her own screen: no id needed.
    let mine = card::update(
        &world.ada,
        json!({ "version": 0, "workEmail": "ada@example.com", "birthDay": "1990-10-15",
                "emergencyName": "Byron", "emergencyRelation": "Father",
                "emergencyPhone": "0555 000 00 00" }),
    )
    .await?;
    assert!(mine.shown);
    assert_eq!(mine.work_email.as_deref(), Some("ada@example.com"));
    assert_eq!(mine.emergency_name.as_deref(), Some("Byron"));
    assert_eq!(mine.version, 1);
    // Another person, whatever their role short of HR, sees nothing of it and
    // changes nothing.
    let seen = card::of_card(&world.bob, &world.ada_card).await?;
    assert!(!seen.shown);
    assert!(seen.work_email.is_none() && seen.birth_day.is_none() && seen.emergency_name.is_none());
    refused_with(
        card::update(
            &world.bob,
            json!({ "id": world.ada_card, "version": 1, "workEmail": "x@example.com" }),
        )
        .await,
        "personnel.not_yours",
    );
    // HR reads it and writes the notes, which she neither reads nor writes.
    let hr = card::update(
        &world.manager,
        json!({ "id": world.ada_card, "version": 1, "notes": "Part time on Fridays" }),
    )
    .await?;
    assert_eq!(hr.notes.as_deref(), Some("Part time on Fridays"));
    assert_eq!(hr.emergency_name.as_deref(), Some("Byron"));
    assert!(
        card::of_card(&world.ada, &world.ada_card)
            .await?
            .notes
            .is_none()
    );
    refused_with(
        card::update(&world.ada, json!({ "version": 2, "notes": "mine" })).await,
        "personnel.notes_are_hr",
    );
    // Only what is sent changes; an empty one is cleared; the version read.
    let cleared =
        card::update(&world.ada, json!({ "version": 2, "emergencyRelation": "" })).await?;
    assert!(cleared.emergency_relation.is_none());
    assert_eq!(cleared.emergency_name.as_deref(), Some("Byron"));
    refused_with(
        card::update(
            &world.ada,
            json!({ "version": 2, "workEmail": "late@example.com" }),
        )
        .await,
        "personnel.stale",
    );
    refused_with(
        card::update(
            &world.ada,
            json!({ "version": 3, "birthDay": "2030-01-01" }),
        )
        .await,
        "personnel.born_later",
    );
    refused_with(
        card::update(&world.ada, json!({ "version": 3, "salary": "1" })).await,
        "personnel.no_such_field",
    );
    // Schools, added and taken off by their place in the list.
    let one = card::add_school(
        &world.ada,
        NewSchool {
            id: None,
            version: 3,
            school: "University of London".into(),
            field: Some("Mathematics".into()),
            year: Some(2012),
        },
    )
    .await?;
    let two = card::add_school(
        &world.ada,
        NewSchool {
            id: None,
            version: one.version,
            school: "Night school".into(),
            field: None,
            year: None,
        },
    )
    .await?;
    assert_eq!(two.education.len(), 2);
    assert_eq!(two.education[1].position, 2);
    let left = card::remove_school(
        &world.ada,
        SchoolAt {
            id: None,
            version: two.version,
            position: 1,
        },
    )
    .await?;
    assert_eq!(left.education.len(), 1);
    assert_eq!(left.education[0].school.school, "Night school");
    refused_with(
        card::remove_school(
            &world.ada,
            SchoolAt {
                id: None,
                version: left.version,
                position: 2,
            },
        )
        .await,
        "personnel.no_such_school",
    );
    Ok(())
}

#[tokio::test]
async fn the_coming_week_s_birthdays_are_counted_by_day_and_never_by_year() -> Result<()> {
    let world = ready().await?;
    let born = |ctx: &Ctx, card: &str, day: &str| {
        let ctx = ctx.clone();
        let input = json!({ "id": card, "version": 0, "birthDay": day });
        async move { card::update(&ctx, input).await }
    };
    // Today, in three days and in six: three; in seven and yesterday: not.
    born(&world.owner, &world.ada_card, "1990-10-14").await?;
    born(&world.owner, &world.bob_card, "1985-10-17").await?;
    for (name, day) in [
        ("Cem Kaya", "2000-10-20"),
        ("Dan Brown", "1970-10-21"),
        ("Eve Long", "1999-10-13"),
    ] {
        let card = a_card(&world.handle, &world.owner, name, None).await?;
        born(&world.owner, &card, day).await?;
    }
    let week = card::birthdays(&world.ada).await?;
    assert_eq!(week.count, 3, "{week:?}");
    let names: Vec<&str> = week.birthdays.iter().map(|one| one.name.as_str()).collect();
    assert_eq!(names, ["Ada Lovelace", "Bob Kahn", "Cem Kaya"]);
    assert_eq!(week.birthdays[0].on, "2026-10-14");
    assert_eq!(week.birthdays[2].on, "2026-10-20");
    let text = serde_json::to_string(&week).expect("text");
    assert!(!text.contains("1990") && !text.contains("2000"), "{text}");
    Ok(())
}

#[tokio::test]
async fn a_birthday_falling_this_week_is_drawn_without_a_year() -> Result<()> {
    // The day the walk saw "1990" (2026-11-03). Born that day: in this week.
    let db = Db::in_memory()
        .await?
        .with_clock(Clock::fixed("2026-11-03T09:00:00Z").expect("an instant"));
    let handle = workspace(&db, "week").await?;
    let owner = signed_in(&db, &handle, "week", "olga@example.com", Role::Owner).await?;
    let card = a_card(&handle, &owner, "Ada Lovelace", None).await?;
    card::update(
        &owner,
        json!({ "id": card, "version": 0, "birthDay": "1990-11-03" }),
    )
    .await?;
    let week = card::birthdays(&owner).await?;
    assert_eq!(week.count, 1, "{week:?}");
    assert_eq!(week.birthdays[0].name, "Ada Lovelace");
    assert_eq!(week.birthdays[0].on, "2026-11-03");
    let text = serde_json::to_string(&week).expect("text");
    assert!(!text.contains("1990"), "{text}");
    let screen = include_str!("../surfaces/birthdays_card.toml");
    assert!(
        screen.contains("format = \"month_day\""),
        "the first screen draws the day and the month, never a year:\n{screen}"
    );
    Ok(())
}

#[tokio::test]
async fn an_emergency_contact_goes_once_its_person_has_left() -> Result<()> {
    let world = ready().await?;
    card::update(
        &world.bob,
        json!({ "version": 0, "emergencyName": "Alice", "emergencyPhone": "0555 111 11 11",
                "workEmail": "bob@example.com" }),
    )
    .await?;
    // Still here: nothing to clear.
    assert_eq!(card::tidy(&world.handle).await?, 0);
    let staff = xlarge_module_employees::actions::get(&world.handle, &world.bob_card).await?;
    xlarge_module_employees::actions::leave(
        &world.handle,
        Leaving {
            id: world.bob_card.clone(),
            version: staff.version,
            left_at: "2026-10-13".into(),
            leaving_reason: None,
        },
    )
    .await?;
    assert_eq!(card::tidy(&world.handle).await?, 1);
    let after = card::of_card(&world.manager, &world.bob_card).await?;
    assert!(after.left);
    assert!(after.emergency_name.is_none() && after.emergency_phone.is_none());
    assert_eq!(after.work_email.as_deref(), Some("bob@example.com"));
    refused_with(
        card::update(
            &world.manager,
            json!({ "id": world.bob_card, "version": after.version, "emergencyName": "Alice" }),
        )
        .await,
        "personnel.left",
    );
    assert_eq!(card::tidy(&world.handle).await?, 0);
    Ok(())
}

#[tokio::test]
async fn one_workspace_s_personnel_cards_are_another_s_never() -> Result<()> {
    let world = ready().await?;
    card::update(
        &world.ada,
        json!({ "version": 0, "workEmail": "ada@example.com" }),
    )
    .await?;
    let other = workspace(&world.db, "globex").await?;
    let stranger = signed_in(&world.db, &other, "globex", "sam@example.com", Role::Owner).await?;
    refused_with(
        card::of_card(&stranger, &world.ada_card).await,
        "personnel.no_such_card",
    );
    refused_with(
        card::update(
            &stranger,
            json!({ "id": world.ada_card, "version": 1, "workEmail": "x@example.com" }),
        )
        .await,
        "personnel.no_such_card",
    );
    assert_eq!(card::birthdays(&stranger).await?.count, 0);
    Ok(())
}

async fn a_picture(world: &Ready, name: &str, about: Option<&str>) -> Result<String> {
    let row = xlarge_platform::files::attach(
        &world.handle,
        world.owner.files(),
        world.owner.tenant(),
        world.owner.actor(),
        xlarge_platform::files::NewAttachment {
            name,
            content_type: "image/png",
            bytes: name.as_bytes().to_vec(),
            about: about.map(str::to_string),
            retention: xlarge_platform::files::Retention::Ordinary,
        },
    )
    .await?;
    Ok(row.id)
}

/// A picture already about another record is refused, and replacing a photo
/// takes the old file off this card. A write that loses the version changes
/// neither file.
#[tokio::test]
async fn a_photo_stays_with_its_card_and_leaves_the_one_it_replaced() -> Result<()> {
    let world = ready().await?;
    let bobs = format!("employees:{}", world.bob_card);
    let adas = format!("employees:{}", world.ada_card);
    let elsewhere = a_picture(&world, "bob.png", Some(&bobs)).await?;
    refused_with(
        card::set_photo(
            &world.manager,
            Photo {
                id: Some(world.ada_card.clone()),
                version: 0,
                photo: elsewhere.clone(),
            },
        )
        .await,
        "personnel.photo_belongs_elsewhere",
    );
    assert_eq!(
        xlarge_platform::files::get(&world.handle, &elsewhere)
            .await?
            .about
            .as_deref(),
        Some(bobs.as_str())
    );

    let first = a_picture(&world, "ada.png", None).await?;
    let set = card::set_photo(
        &world.manager,
        Photo {
            id: Some(world.ada_card.clone()),
            version: 0,
            photo: first.clone(),
        },
    )
    .await?;
    assert_eq!(set.photo.as_deref(), Some(first.as_str()));
    assert_eq!(
        xlarge_platform::files::get(&world.handle, &first)
            .await?
            .about
            .as_deref(),
        Some(adas.as_str())
    );

    let second = a_picture(&world, "ada-2.png", None).await?;
    let replaced = card::set_photo(
        &world.manager,
        Photo {
            id: Some(world.ada_card.clone()),
            version: set.version,
            photo: second.clone(),
        },
    )
    .await?;
    assert_eq!(replaced.photo.as_deref(), Some(second.as_str()));
    assert!(
        xlarge_platform::files::get(&world.handle, &first)
            .await?
            .about
            .is_none()
    );
    assert_eq!(
        xlarge_platform::files::get(&world.handle, &second)
            .await?
            .about
            .as_deref(),
        Some(adas.as_str())
    );

    let third = a_picture(&world, "ada-3.png", None).await?;
    refused_with(
        card::set_photo(
            &world.manager,
            Photo {
                id: Some(world.ada_card.clone()),
                version: set.version,
                photo: third.clone(),
            },
        )
        .await,
        "personnel.stale",
    );
    assert!(
        xlarge_platform::files::get(&world.handle, &third)
            .await?
            .about
            .is_none()
    );
    assert_eq!(
        card::of_card(&world.manager, &world.ada_card)
            .await?
            .photo
            .as_deref(),
        Some(second.as_str())
    );
    Ok(())
}
