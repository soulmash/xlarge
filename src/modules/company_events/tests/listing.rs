//! The public event list (spec 190).

use xlarge_module_company_events::agenda;
use xlarge_module_company_events::listing::{self, PublicEvent};
use xlarge_module_company_events::model::{
    Cancelling, EventChange, NewEvent, NewTicketType, Registering,
};
use xlarge_module_company_events::tickets;
use xlarge_platform::clock::Clock;
use xlarge_platform::context::Ctx;
use xlarge_platform::db::{Db, Handle, TenantId};
use xlarge_platform::error::Result;
use xlarge_platform::files::Store;
use xlarge_platform::identity::{self, NewUser, Role};
use xlarge_platform::tenant;

/// After the finished 2020 event and before the 2027 ones, so the list is a
/// fact about the fixture and not about the day the test runs.
const FIXED_NOW: &str = "2026-12-01T09:00:00Z";

async fn fresh() -> Result<Db> {
    Ok(Db::in_memory()
        .await?
        .with_clock(Clock::fixed(FIXED_NOW).expect("an instant")))
}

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
    for module in ["company_events", "teams", "employees", "departments"] {
        xlarge_platform::entitlement::grant(db, key, module, None, None).await?;
    }
    let handle = db.tenant(&TenantId::parse(key)?).await?;
    identity::migrate(&handle).await?;
    xlarge_module_departments::migrate(&handle).await?;
    xlarge_module_employees::migrate(&handle).await?;
    xlarge_module_teams::migrate(&handle).await?;
    xlarge_module_company_events::migrate(&handle).await?;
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

fn meeting(title: &str, start: &str, end: &str, place: Option<&str>) -> NewEvent {
    NewEvent {
        title: title.into(),
        starts_at: Some(start.into()),
        ends_at: Some(end.into()),
        day: None,
        place: place.map(str::to_string),
        note: None,
        audience: None,
        department: None,
        team: None,
        event_type: None,
    }
}

async fn stage(ctx: &Ctx, id: &str, version: i64, state: &str) -> Result<i64> {
    let moved = agenda::update(
        ctx,
        EventChange {
            id: id.into(),
            version,
            title: None,
            place: None,
            note: None,
            state: Some(state.into()),
        },
    )
    .await?;
    Ok(moved.row.version)
}

#[tokio::test]
async fn the_public_list_shows_announced_upcoming_events_with_seats_left() -> Result<()> {
    let db = fresh().await?;
    let handle = workspace(&db, "acme").await?;
    let manager = signed_in(&db, &handle, "acme", "mia@example.com", Role::Manager).await?;

    let open = agenda::create(
        &manager,
        meeting(
            "Open day <hall>",
            "2027-06-01T09:30",
            "2027-06-01T17:00",
            Some("Room 2"),
        ),
    )
    .await?;
    let free = tickets::create_ticket_type(
        &manager,
        &open.row.id,
        NewTicketType {
            name: "Day".into(),
            price_kurus: 0,
            seat_limit: 3,
            sale_from: None,
            sale_until: None,
        },
    )
    .await?;
    let paid = tickets::create_ticket_type(
        &manager,
        &open.row.id,
        NewTicketType {
            name: "Paid".into(),
            price_kurus: 1500,
            seat_limit: 1,
            sale_from: None,
            sale_until: None,
        },
    )
    .await?;
    tickets::register(
        &handle,
        Registering {
            ticket: free.id.clone(),
            name: "Ada".into(),
            email: "ada@example.com".into(),
        },
    )
    .await?;
    tickets::register(
        &handle,
        Registering {
            ticket: paid.id.clone(),
            name: "Bea".into(),
            email: "bea@example.com".into(),
        },
    )
    .await?;
    // The paid ticket's only seat is held, so the next person waits and
    // takes no further seat.
    tickets::register(
        &handle,
        Registering {
            ticket: paid.id,
            name: "Cem".into(),
            email: "cem@example.com".into(),
        },
    )
    .await?;
    stage(&manager, &open.row.id, open.row.version, "announced").await?;

    let booked = agenda::create(
        &manager,
        meeting(
            "Still booked",
            "2027-07-01T09:30",
            "2027-07-01T11:00",
            Some("Room 3"),
        ),
    )
    .await?;
    stage(&manager, &booked.row.id, booked.row.version, "booked").await?;

    let finished = agenda::create(
        &manager,
        meeting(
            "Already over",
            "2020-01-02T09:30",
            "2020-01-02T11:00",
            Some("Room 1"),
        ),
    )
    .await?;
    stage(
        &manager,
        &finished.row.id,
        finished.row.version,
        "announced",
    )
    .await?;

    let done = agenda::create(
        &manager,
        meeting("Marked done", "2027-08-01T09:30", "2027-08-01T11:00", None),
    )
    .await?;
    let announced = stage(&manager, &done.row.id, done.row.version, "announced").await?;
    stage(&manager, &done.row.id, announced, "done").await?;

    let dropped = agenda::create(
        &manager,
        meeting(
            "Called off",
            "2027-09-01T09:30",
            "2027-09-01T11:00",
            Some("Room 4"),
        ),
    )
    .await?;
    agenda::cancel(
        &manager,
        Cancelling {
            id: dropped.row.id,
            version: dropped.row.version,
            reason: "The room is closed.".into(),
        },
    )
    .await?;

    let rows = listing::upcoming(&handle).await?;
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert_eq!(rows[0].id, open.row.id);
    assert_eq!(rows[0].title, "Open day <hall>");
    assert_eq!(rows[0].day, "2027-06-01");
    assert_eq!(rows[0].place.as_deref(), Some("Room 2"));
    // Three free seats, one taken, plus one paid seat held: two left.
    // The person waiting on the paid ticket holds nothing.
    assert_eq!(rows[0].seats_left, 2);

    let page = listing::list_html("en", &rows);
    assert!(
        page.contains(&format!("href=\"/events/{}\"", open.row.id)),
        "{page}"
    );
    assert!(page.contains("Open day &lt;hall&gt;"), "{page}");
    assert!(page.contains("2027-06-01"), "{page}");
    assert!(page.contains("Room 2"), "{page}");
    assert!(page.contains("Seats left"), "{page}");
    assert!(page.contains(">2<"), "{page}");
    assert!(!page.contains("Still booked"), "{page}");
    assert!(!page.contains("Already over"), "{page}");
    assert!(!page.contains("Marked done"), "{page}");
    assert!(!page.contains("Called off"), "{page}");

    let turkish = listing::list_html("tr", &rows);
    assert!(turkish.contains("Etkinlikler"), "{turkish}");
    assert!(turkish.contains("Kalan yer"), "{turkish}");
    assert!(turkish.contains("Tarih"), "{turkish}");
    assert!(turkish.contains("Yer"), "{turkish}");
    let german = listing::list_html("de", &rows);
    assert!(german.contains("Veranstaltungen"), "{german}");
    assert!(german.contains("Freie Plätze"), "{german}");
    assert!(german.contains("Datum"), "{german}");
    assert!(german.contains("Ort"), "{german}");
    Ok(())
}

#[tokio::test]
async fn a_department_or_team_event_stays_off_the_public_list() -> Result<()> {
    let db = fresh().await?;
    let handle = workspace(&db, "acme").await?;
    let manager = signed_in(&db, &handle, "acme", "mia@example.com", Role::Manager).await?;
    let department = xlarge_module_departments::actions::create(
        &handle,
        xlarge_module_departments::model::NewRecord {
            code: "LAB".into(),
            name: "Laboratory".into(),
            description: None,
        },
    )
    .await?;
    let team = xlarge_module_teams::teams::create(
        &manager,
        serde_json::from_value(serde_json::json!({
            "name": "Night shift",
            "lead": "mia@example.com",
            "members": ["mia@example.com"],
        }))
        .expect("a team"),
    )
    .await?;

    let open = agenda::create(
        &manager,
        meeting(
            "Open day",
            "2027-06-01T09:30",
            "2027-06-01T17:00",
            Some("Hall"),
        ),
    )
    .await?;
    stage(&manager, &open.row.id, open.row.version, "announced").await?;

    let for_lab = agenda::create(
        &manager,
        NewEvent {
            audience: Some("department".into()),
            department: Some(department.id),
            ..meeting(
                "Lab briefing",
                "2027-06-02T09:30",
                "2027-06-02T11:00",
                Some("Lab"),
            )
        },
    )
    .await?;
    stage(&manager, &for_lab.row.id, for_lab.row.version, "announced").await?;

    let for_shift = agenda::create(
        &manager,
        NewEvent {
            audience: Some("team".into()),
            team: Some(team.id),
            ..meeting(
                "Shift briefing",
                "2027-06-03T09:30",
                "2027-06-03T11:00",
                Some("Floor"),
            )
        },
    )
    .await?;
    stage(
        &manager,
        &for_shift.row.id,
        for_shift.row.version,
        "announced",
    )
    .await?;

    let rows = listing::upcoming(&handle).await?;
    assert_eq!(
        rows.iter()
            .map(|row| row.title.as_str())
            .collect::<Vec<_>>(),
        vec!["Open day"]
    );
    let page = listing::list_html("en", &rows);
    assert!(!page.contains("Lab briefing"), "{page}");
    assert!(!page.contains("Shift briefing"), "{page}");
    Ok(())
}

#[test]
fn an_empty_list_says_so_in_each_language() {
    let english = listing::list_html("en", &[]);
    assert!(english.contains("No upcoming events."), "{english}");
    assert!(!english.contains("href=\"/events/"), "{english}");
    let turkish = listing::list_html("tr", &[]);
    assert!(turkish.contains("Yaklaşan etkinlik yok."), "{turkish}");
    let german = listing::list_html("de", &[]);
    assert!(
        german.contains("Keine kommenden Veranstaltungen."),
        "{german}"
    );

    let page = listing::list_html(
        "en",
        &[PublicEvent {
            id: "one".into(),
            title: "Briefing".into(),
            day: "2027-06-01".into(),
            place: None,
            seats_left: 0,
        }],
    );
    assert!(page.contains("Not set"), "{page}");
    assert!(page.contains("href=\"/events/one\""), "{page}");
}
