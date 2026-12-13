//! Booth types and sponsors (spec 188). A booth type keeps a price in whole
//! kuruş and a count. A sponsor keeps a level and a logo address. Rows from
//! before these tables stay.

use xlarge_module_company_events::agenda;
use xlarge_module_company_events::exhibit;
use xlarge_module_company_events::model::{NewBooth, NewEvent, NewSession, NewSponsor};
use xlarge_module_company_events::sessions;
use xlarge_platform::context::Ctx;
use xlarge_platform::db::{Db, Handle, TenantId};
use xlarge_platform::error::{AppError, Result};
use xlarge_platform::files::Store;
use xlarge_platform::identity::{self, NewUser, Role};
use xlarge_platform::tenant;

async fn workspace() -> Result<(Handle, Ctx)> {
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
    xlarge_platform::entitlement::grant(&db, "acme", "company_events", None, None).await?;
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
    let ctx = Ctx::open(&db, &Store::in_memory(), "acme", &grant.token).await?;
    Ok((handle, ctx))
}

async fn an_event(ctx: &Ctx) -> Result<String> {
    Ok(agenda::create(
        ctx,
        NewEvent {
            title: "Open day".into(),
            starts_at: Some("2026-10-20T09:00".into()),
            ends_at: Some("2026-10-20T17:00".into()),
            day: None,
            place: None,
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

#[tokio::test]
async fn a_booth_type_keeps_its_price_and_count_and_older_rows_stay() -> Result<()> {
    let (handle, manager) = workspace().await?;
    let event = an_event(&manager).await?;
    sessions::add(
        &manager,
        NewSession {
            id: event.clone(),
            title: "Opening remarks".into(),
            starts_at: "2026-10-20T09:30".into(),
            ends_at: "2026-10-20T10:15".into(),
            room: Some("Hall A".into()),
            speakers: Some("Ada".into()),
            bios: None,
            photos: None,
            tags: None,
            quiz: None,
            live: None,
        },
    )
    .await?;
    handle
        .conn()
        .query("UPDATE _schema_version:company_events SET version = 9, fingerprint = NONE;")
        .await
        .map_err(AppError::from)?
        .check()
        .map_err(AppError::from)?;
    assert!(xlarge_module_company_events::migrate(&handle).await?);
    assert_eq!(sessions::of_event(&handle, &event).await?.len(), 1);

    let booth = exhibit::add_booth(
        &manager,
        NewBooth {
            id: event.clone(),
            name: "Shell".into(),
            price_kurus: 250_000,
            count: 4,
        },
    )
    .await?;
    assert_eq!(booth.price_kurus, 250_000);
    assert_eq!(booth.count, 4);
    assert_eq!(booth.name, "Shell");

    let cheap = NewBooth {
        id: event.clone(),
        name: "Table".into(),
        price_kurus: -1,
        count: 1,
    };
    assert_eq!(
        exhibit::add_booth(&manager, cheap)
            .await
            .expect_err("a price")
            .code,
        "company_events.bad_price"
    );
    let none = NewBooth {
        id: event.clone(),
        name: "Table".into(),
        price_kurus: 0,
        count: 0,
    };
    assert_eq!(
        exhibit::add_booth(&manager, none)
            .await
            .expect_err("a count")
            .code,
        "company_events.bad_booth_count"
    );
    assert_eq!(exhibit::booths(&handle, &event).await?.len(), 1);
    Ok(())
}

#[tokio::test]
async fn a_sponsor_keeps_its_logo_and_level() -> Result<()> {
    let (handle, manager) = workspace().await?;
    let event = an_event(&manager).await?;
    let sponsor = exhibit::add_sponsor(
        &manager,
        NewSponsor {
            id: event.clone(),
            name: "Northwind".into(),
            level: "Gold".into(),
            logo: Some("https://cdn.example/logo.png".into()),
        },
    )
    .await?;
    assert_eq!(sponsor.level, "Gold");
    assert_eq!(
        sponsor.logo.as_deref(),
        Some("https://cdn.example/logo.png")
    );
    let listed = exhibit::sponsors(&handle, &event).await?;
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].name, "Northwind");

    let open = agenda::event(&manager, &event).await?;
    assert_eq!(open.sponsors[0].level, "Gold");
    Ok(())
}
