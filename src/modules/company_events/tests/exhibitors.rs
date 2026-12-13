//! An exhibitor's description, website, booth and public page (spec 190).

use xlarge_module_company_events::agenda;
use xlarge_module_company_events::booths;
use xlarge_module_company_events::exhibit;
use xlarge_module_company_events::model::{
    ExhibitorChange, NewBooth, NewBoothSpot, NewEvent, NewSponsor,
};
use xlarge_platform::context::Ctx;
use xlarge_platform::db::{Db, Handle, TenantId};
use xlarge_platform::error::{AppError, Result};
use xlarge_platform::files::Store;
use xlarge_platform::identity::{self, NewUser, Role};
use xlarge_platform::tenant;

async fn workspace(db: &Db) -> Result<(Handle, Ctx)> {
    tenant::create(
        db,
        tenant::NewTenant {
            key: "acme".into(),
            name: "Acme".into(),
            timezone: Some("Europe/Istanbul".into()),
            base_currency: Some("TRY".into()),
            state: None,
        },
    )
    .await?;
    xlarge_platform::entitlement::grant(db, "acme", "company_events", None, None).await?;
    let handle = db.tenant(&TenantId::parse("acme")?).await?;
    identity::migrate(&handle).await?;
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
    let ctx = Ctx::open(db, &Store::in_memory(), "acme", &grant.token).await?;
    Ok((handle, ctx))
}

fn meeting(title: &str) -> NewEvent {
    NewEvent {
        title: title.into(),
        starts_at: Some("2027-06-01T09:30".into()),
        ends_at: Some("2027-06-01T17:00".into()),
        day: None,
        place: Some("Hall".into()),
        note: None,
        audience: None,
        department: None,
        team: None,
        event_type: None,
    }
}

async fn spot(ctx: &Ctx, event: &str, name: &str) -> Result<String> {
    let kind = exhibit::add_booth(
        ctx,
        NewBooth {
            id: event.to_string(),
            name: format!("Shell {name}"),
            price_kurus: 0,
            count: 1,
        },
    )
    .await?;
    let made = booths::add_spot(
        ctx,
        NewBoothSpot {
            id: event.to_string(),
            booth_type: kind.id,
            name: name.to_string(),
        },
    )
    .await?;
    Ok(made.id)
}

#[tokio::test]
async fn an_exhibitor_has_a_description_a_link_a_booth_and_a_public_page() -> Result<()> {
    let db = Db::in_memory().await?;
    let (handle, manager) = workspace(&db).await?;
    let event = agenda::create(&manager, meeting("Open day")).await?;
    let other = agenda::create(&manager, meeting("Other day")).await?;
    let sponsor = exhibit::add_sponsor(
        &manager,
        NewSponsor {
            id: event.row.id.clone(),
            name: "Northwind".into(),
            level: "Gold".into(),
            logo: None,
        },
    )
    .await?;
    let own = spot(&manager, &event.row.id, "A1").await?;
    let foreign = spot(&manager, &other.row.id, "B1").await?;

    let refused = exhibit::describe(
        &manager,
        ExhibitorChange {
            id: event.row.id.clone(),
            sponsor: sponsor.id.clone(),
            description: Some("Tools for the bench.".into()),
            website: Some("https://northwind.example".into()),
            booth: Some(foreign),
        },
    )
    .await;
    assert_eq!(
        refused.expect_err("another event's booth").code,
        "company_events.booth_not_on_event"
    );
    let bare = exhibit::describe(
        &manager,
        ExhibitorChange {
            id: event.row.id.clone(),
            sponsor: sponsor.id.clone(),
            description: None,
            website: Some("northwind.example".into()),
            booth: None,
        },
    )
    .await;
    assert_eq!(
        bare.expect_err("not a link").code,
        "company_events.bad_website"
    );

    let written = exhibit::describe(
        &manager,
        ExhibitorChange {
            id: event.row.id.clone(),
            sponsor: sponsor.id.clone(),
            description: Some("Tools for the bench.".into()),
            website: Some("https://northwind.example".into()),
            booth: Some(own.clone()),
        },
    )
    .await?;
    assert_eq!(written.description.as_deref(), Some("Tools for the bench."));
    assert_eq!(
        written.website.as_deref(),
        Some("https://northwind.example")
    );
    assert_eq!(written.booth.as_deref(), Some(own.as_str()));

    let page = exhibit::card(&handle, &event.row.id, &sponsor.id)
        .await?
        .expect("the page");
    assert_eq!(page.booth.as_deref(), Some("A1"));
    let html = exhibit::card_html("en", &page);
    assert!(html.contains("Northwind"), "{html}");
    assert!(html.contains("Tools for the bench."), "{html}");
    assert!(
        html.contains("href=\"https://northwind.example\""),
        "{html}"
    );
    assert!(html.contains("Booth A1"), "{html}");
    let turkish = exhibit::card_html("tr", &page);
    assert!(turkish.contains("Stand A1"), "{turkish}");
    let german = exhibit::card_html("de", &page);
    assert!(german.contains("Stand A1"), "{german}");

    let list = exhibit::index(&handle, &event.row.id)
        .await?
        .expect("the list");
    let listed = exhibit::index_html("en", &list);
    assert!(listed.contains("Exhibitors"), "{listed}");
    assert!(
        listed.contains(&format!(
            "/events/{}/exhibitors/{}",
            event.row.id, sponsor.id
        )),
        "{listed}"
    );
    assert!(exhibit::index_html("tr", &list).contains("Katılımcılar"));
    assert!(exhibit::index_html("de", &list).contains("Aussteller"));

    let elsewhere = spot(&manager, &other.row.id, "C1").await?;
    let raw = handle
        .conn()
        .query(
            "UPDATE type::record('event_sponsor', $id) SET
                 booth = type::record('event_booth', $booth)",
        )
        .bind(("id", sponsor.id.clone()))
        .bind(("booth", elsewhere))
        .await
        .map_err(AppError::from)?
        .check()
        .expect_err("the booth is on another event")
        .to_string();
    assert!(raw.contains("company_events.booth_not_on_event"), "{raw}");
    Ok(())
}

#[tokio::test]
async fn an_older_sponsor_is_kept_when_the_exhibitor_page_arrives() -> Result<()> {
    let db = Db::in_memory().await?;
    let (handle, manager) = workspace(&db).await?;
    let event = agenda::create(&manager, meeting("Open day")).await?;
    let sponsor = exhibit::add_sponsor(
        &manager,
        NewSponsor {
            id: event.row.id.clone(),
            name: "Northwind".into(),
            level: "Gold".into(),
            logo: Some("https://cdn.example/logo.png".into()),
        },
    )
    .await?;
    handle
        .conn()
        .query("UPDATE _schema_version:company_events SET version = 16, fingerprint = NONE;")
        .await
        .map_err(AppError::from)?
        .check()
        .map_err(AppError::from)?;
    assert!(
        xlarge_module_company_events::migrate(&handle).await?,
        "an older workspace is brought forward"
    );
    let still = exhibit::sponsors(&handle, &event.row.id).await?;
    assert_eq!(still.len(), 1);
    assert_eq!(still[0].id, sponsor.id);
    assert_eq!(still[0].name, "Northwind");
    assert_eq!(
        still[0].logo.as_deref(),
        Some("https://cdn.example/logo.png")
    );
    assert_eq!(still[0].description, None);
    assert_eq!(still[0].website, None);
    assert_eq!(still[0].booth, None);
    Ok(())
}
