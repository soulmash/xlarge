//! Sessions on an event (spec 188): a time, a room, the speakers, and a
//! course code when the quiz is that course. A row from before the table
//! existed stays, and the agenda is added after the bring-forward.

use xlarge_module_company_events::agenda;
use xlarge_module_company_events::model::{NewEvent, NewSession, NewTicketType, Registering};
use xlarge_module_company_events::sessions;
use xlarge_module_company_events::tickets;
use xlarge_platform::context::Ctx;
use xlarge_platform::db::{Db, Handle, TenantId};
use xlarge_platform::error::{AppError, Result};
use xlarge_platform::files::Store;
use xlarge_platform::identity::{self, NewUser, Role};
use xlarge_platform::registry::Registry;
use xlarge_platform::tenant;

async fn workspace() -> Result<(Db, Handle, Ctx)> {
    let db = Db::in_memory().await?;
    tenant::create(
        &db,
        tenant::NewTenant {
            key: "acme".into(),
            name: "Acme".into(),
            timezone: Some("Europe/Istanbul".into()),
            base_currency: None,
            state: None,
        },
    )
    .await?;
    for module in ["company_events", "teams", "employees", "departments"] {
        xlarge_platform::entitlement::grant(&db, "acme", module, None, None).await?;
    }
    let handle = db.tenant(&TenantId::parse("acme")?).await?;
    identity::migrate(&handle).await?;
    xlarge_module_departments::migrate(&handle).await?;
    xlarge_module_employees::migrate(&handle).await?;
    xlarge_module_teams::migrate(&handle).await?;
    xlarge_module_company_events::migrate(&handle).await?;
    identity::create_user(
        &handle,
        NewUser {
            email: "mia@example.com".into(),
            name: "Mia".into(),
            role: Role::Manager,
            password: Some("a long enough password".into()),
        },
    )
    .await?;
    let grant = identity::sign_in(&handle, "mia@example.com", "a long enough password").await?;
    let ctx = Ctx::open(&db, &Store::in_memory(), "acme", &grant.token).await?;
    Ok((db, handle, ctx))
}

async fn an_event(ctx: &Ctx) -> Result<String> {
    Ok(agenda::create(
        ctx,
        NewEvent {
            title: "Open day".into(),
            starts_at: Some("2026-10-20T09:00".into()),
            ends_at: Some("2026-10-20T17:00".into()),
            day: None,
            place: Some("Room 2".into()),
            note: None,
            audience: None,
            department: None,
            team: None,
            event_type: None,
        },
    )
    .await?
    .row
    .id)
}

fn talk(event: &str, quiz: Option<&str>) -> NewSession {
    NewSession {
        id: event.into(),
        title: "Opening remarks".into(),
        starts_at: "2026-10-20T09:30".into(),
        ends_at: "2026-10-20T10:15".into(),
        room: Some("Hall A".into()),
        speakers: Some("Ada, Can".into()),
        bios: None,
        photos: None,
        tags: None,
        quiz: quiz.map(str::to_string),
        live: None,
    }
}

#[tokio::test]
async fn a_session_keeps_its_time_room_speakers_and_the_rows_from_before() -> Result<()> {
    let (_db, handle, manager) = workspace().await?;
    let event = an_event(&manager).await?;
    let free = tickets::create_ticket_type(
        &manager,
        &event,
        NewTicketType {
            name: "Guest".into(),
            price_kurus: 0,
            seat_limit: 5,
            sale_from: None,
            sale_until: None,
        },
    )
    .await?;
    let one = tickets::register(
        &handle,
        Registering {
            ticket: free.id,
            name: "Ada".into(),
            email: "ada@example.com".into(),
        },
    )
    .await?;
    let code = one.ticket_code.clone().expect("a code");

    handle
        .conn()
        .query("UPDATE _schema_version:company_events SET version = 8, fingerprint = NONE;")
        .await
        .map_err(AppError::from)?
        .check()
        .map_err(AppError::from)?;
    assert!(xlarge_module_company_events::migrate(&handle).await?);
    let kept = tickets::registration(&handle, &one.id).await?;
    assert_eq!(kept.state, "confirmed");
    assert_eq!(kept.ticket_code.as_deref(), Some(code.as_str()));
    assert!(sessions::of_event(&handle, &event).await?.is_empty());

    let added = sessions::add(&manager, talk(&event, Some("safety"))).await?;
    assert_eq!(added.row.title, "Opening remarks");
    assert_eq!(added.row.room.as_deref(), Some("Hall A"));
    assert_eq!(added.row.speakers, ["Ada", "Can"]);
    assert_eq!(added.row.quiz.as_deref(), Some("SAFETY"));
    assert_eq!(added.when, "2026-10-20 09:30 – 10:15 Europe/Istanbul");
    assert_eq!(added.who, "Ada, Can");
    assert!(added.row.ends_at > added.row.starts_at);

    let listed = sessions::of_event(&handle, &event).await?;
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].id, added.row.id);
    let open = agenda::event(&manager, &event).await?;
    assert_eq!(open.sessions.len(), 1);
    assert_eq!(open.sessions[0].row.speakers, ["Ada", "Can"]);

    let mut registry = Registry::new();
    registry.add(xlarge_module_company_events::actions::definitions())?;
    let said = registry
        .call(
            &manager,
            "company_events.add_session",
            serde_json::json!({
                "id": event,
                "title": "Coffee",
                "startsAt": "2026-10-20T10:30",
                "endsAt": "2026-10-20T10:50",
                "room": "Hall A",
                "speakers": "Bea",
            }),
        )
        .await?;
    assert_eq!(said["title"], "Coffee");
    assert_eq!(said["quiz"], serde_json::Value::Null);
    assert_eq!(said["speakers"][0], "Bea");
    assert_eq!(sessions::of_event(&handle, &event).await?.len(), 2);
    Ok(())
}

#[tokio::test]
async fn a_session_that_ends_first_or_names_a_bad_quiz_is_refused() -> Result<()> {
    let (_db, handle, manager) = workspace().await?;
    let event = an_event(&manager).await?;
    let mut backwards = talk(&event, None);
    backwards.ends_at = "2026-10-20T09:00".into();
    let refused = sessions::add(&manager, backwards)
        .await
        .expect_err("it ends before it starts");
    assert_eq!(refused.code, "company_events.ends_before_it_starts");

    let mut quiz = talk(&event, Some("not a code"));
    quiz.starts_at = "2026-10-20T11:00".into();
    quiz.ends_at = "2026-10-20T11:30".into();
    let refused = sessions::add(&manager, quiz)
        .await
        .expect_err("a quiz code has no spaces");
    assert_eq!(refused.code, "company_events.bad_quiz_code");
    assert!(sessions::of_event(&handle, &event).await?.is_empty());

    agenda::update(
        &manager,
        xlarge_module_company_events::model::EventChange {
            id: event.clone(),
            version: 1,
            title: None,
            place: None,
            note: None,
            state: Some("done".into()),
        },
    )
    .await?;
    let refused = sessions::add(&manager, talk(&event, None))
        .await
        .expect_err("a finished event takes no new session");
    assert_eq!(refused.code, "company_events.session_while_planned");
    Ok(())
}

/// A live link is an address the visitor can open. It is not a broadcast.
/// A row from before the field existed keeps an empty link, and one longer
/// than 500 characters is refused.
#[tokio::test]
async fn a_live_link_is_stored_and_a_long_one_is_refused() -> Result<()> {
    let (_db, handle, manager) = workspace().await?;
    let event = an_event(&manager).await?;
    let earlier = sessions::add(&manager, talk(&event, None)).await?;
    assert!(earlier.row.live.is_none());

    handle
        .conn()
        .query("UPDATE _schema_version:company_events SET version = 10, fingerprint = NONE;")
        .await
        .map_err(AppError::from)?
        .check()
        .map_err(AppError::from)?;
    assert!(xlarge_module_company_events::migrate(&handle).await?);
    let kept = sessions::of_event(&handle, &event).await?;
    assert_eq!(kept.len(), 1);
    assert!(kept[0].live.is_none());

    let mut linked = talk(&event, None);
    linked.starts_at = "2026-10-20T11:00".into();
    linked.ends_at = "2026-10-20T11:30".into();
    linked.live = Some("https://meet.example/room".into());
    let added = sessions::add(&manager, linked).await?;
    assert_eq!(added.row.live.as_deref(), Some("https://meet.example/room"));

    let mut plain = talk(&event, None);
    plain.starts_at = "2026-10-20T12:00".into();
    plain.ends_at = "2026-10-20T12:30".into();
    plain.live = Some("meet.example/room".into());
    let stored = sessions::add(&manager, plain).await?;
    assert_eq!(stored.row.live.as_deref(), Some("meet.example/room"));

    let mut long = talk(&event, None);
    long.starts_at = "2026-10-20T13:00".into();
    long.ends_at = "2026-10-20T13:30".into();
    long.live = Some(format!("https://meet.example/{}", "a".repeat(500)));
    let refused = sessions::add(&manager, long)
        .await
        .expect_err("a live link is at most 500 characters");
    assert_eq!(refused.code, "company_events.bad_live_link");
    assert_eq!(sessions::of_event(&handle, &event).await?.len(), 3);
    Ok(())
}

/// A speaker's biography and photo, and the track's tags (spec 190). A session
/// that only names people keeps those names and no speaker row. A row from
/// before the fields keeps its names, an empty tag list and no card.
#[tokio::test]
async fn a_speaker_keeps_a_biography_a_photo_and_the_track_its_tags() -> Result<()> {
    let (_db, handle, manager) = workspace().await?;
    let event = an_event(&manager).await?;
    let plain = sessions::add(&manager, talk(&event, None)).await?;
    assert!(plain.row.cards.is_empty());
    assert!(plain.row.tags.is_empty());
    assert_eq!(plain.tags_line, "");

    handle
        .conn()
        .query("UPDATE _schema_version:company_events SET version = 17, fingerprint = NONE;")
        .await
        .map_err(AppError::from)?
        .check()
        .map_err(AppError::from)?;
    assert!(xlarge_module_company_events::migrate(&handle).await?);
    let kept = sessions::of_event(&handle, &event).await?;
    assert_eq!(kept.len(), 1);
    assert_eq!(kept[0].speakers, ["Ada", "Can"]);
    assert!(kept[0].cards.is_empty());
    assert!(kept[0].tags.is_empty());

    let mut rich = talk(&event, None);
    rich.starts_at = "2026-10-20T11:00".into();
    rich.ends_at = "2026-10-20T11:30".into();
    rich.bios = Some("Wrote the notes\n---\nLeads the lab".into());
    rich.photos = Some("https://cdn.example/ada.png, https://cdn.example/can.png".into());
    rich.tags = Some("Safety, Opening".into());
    let added = sessions::add(&manager, rich).await?;
    assert_eq!(added.row.tags, ["Safety", "Opening"]);
    assert_eq!(added.tags_line, "Safety, Opening");
    assert_eq!(added.row.cards.len(), 2);
    assert_eq!(added.row.cards[0].name, "Ada");
    assert_eq!(added.row.cards[0].bio.as_deref(), Some("Wrote the notes"));
    assert_eq!(
        added.row.cards[0].photo.as_deref(),
        Some("https://cdn.example/ada.png")
    );
    assert_eq!(added.row.cards[1].bio.as_deref(), Some("Leads the lab"));
    assert_eq!(added.row.speakers, ["Ada", "Can"]);

    let mut mismatch = talk(&event, None);
    mismatch.starts_at = "2026-10-20T12:00".into();
    mismatch.ends_at = "2026-10-20T12:30".into();
    mismatch.bios = Some("Only Ada".into());
    let refused = sessions::add(&manager, mismatch)
        .await
        .expect_err("one biography does not cover two speakers");
    assert_eq!(refused.code, "company_events.speaker_bio_count");

    let mut photo = talk(&event, None);
    photo.speakers = Some("Ada".into());
    photo.starts_at = "2026-10-20T13:00".into();
    photo.ends_at = "2026-10-20T13:30".into();
    photo.photos = Some("cdn.example/ada.png".into());
    let refused = sessions::add(&manager, photo)
        .await
        .expect_err("a photo is an http address");
    assert_eq!(refused.code, "company_events.bad_speaker_photo");

    let mut twice = talk(&event, None);
    twice.speakers = Some("Ada".into());
    twice.starts_at = "2026-10-20T14:00".into();
    twice.ends_at = "2026-10-20T14:30".into();
    twice.tags = Some("Safety, Safety".into());
    let refused = sessions::add(&manager, twice)
        .await
        .expect_err("a tag is named once");
    assert_eq!(refused.code, "company_events.tag_twice");
    assert_eq!(sessions::of_event(&handle, &event).await?.len(), 2);
    Ok(())
}
