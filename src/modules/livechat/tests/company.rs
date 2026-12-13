//! Livechat people, conversations and configuration stay behind the company wall (spec 199).

use xlarge_module_livechat::chat;
use xlarge_module_livechat::model::{Opened, Opening, Rating, Said, SettingsChange};
use xlarge_module_livechat::parity::{self, Grant, NewExpertise, NewRule};
use xlarge_platform::clock::Clock;
use xlarge_platform::context::Ctx;
use xlarge_platform::db::{Db, Handle, TenantId};
use xlarge_platform::error::{AppError, Result};
use xlarge_platform::files::Store;
use xlarge_platform::identity::{self, NewUser, Role};
use xlarge_platform::page::Page;
use xlarge_platform::tenant;

const TABLES: &[&str] = &[
    "livechat_setting",
    "livechat_conversation",
    "livechat_rule",
    "livechat_tag",
    "livechat_expertise",
    "livechat_operator_skill",
    "livechat_open_gate",
];

struct World {
    handle: Handle,
    a: Ctx,
    b: Ctx,
    multi: Ctx,
    a_user: String,
    b_user: String,
}

async fn person(db: &Db, handle: &Handle, email: &str) -> Result<Ctx> {
    identity::create_user(
        handle,
        NewUser {
            email: email.into(),
            name: email.into(),
            role: Role::Owner,
            password: Some("a long enough password".into()),
        },
    )
    .await?;
    open_again(db, handle, email).await
}

async fn open_again(db: &Db, handle: &Handle, email: &str) -> Result<Ctx> {
    let grant = identity::sign_in(handle, email, "a long enough password").await?;
    Ctx::open(db, &Store::in_memory(), "acme", &grant.token).await
}

async fn ready() -> Result<World> {
    let db = Db::in_memory()
        .await?
        .with_clock(Clock::fixed("2026-11-20T09:00:00Z").expect("an instant"));
    tenant::create(
        &db,
        tenant::NewTenant {
            key: "acme".into(),
            name: "Acme".into(),
            timezone: Some("UTC".into()),
            base_currency: None,
            state: None,
        },
    )
    .await?;
    xlarge_platform::entitlement::grant(&db, "acme", "livechat", None, None).await?;
    let handle = db.tenant(&TenantId::parse("acme")?).await?;
    tenant::migrate(&db).await?;
    identity::migrate(&handle).await?;
    xlarge_module_livechat::migrate(&handle).await?;

    let owner = person(&db, &handle, "owner@example.com").await?;
    let user = owner.principal().user.clone();
    let session = owner.principal().session.clone().expect("a session");
    identity::add_company(
        &handle,
        Some(&session),
        &user,
        &["the".to_string()],
        Some("the"),
        "south",
        "South",
    )
    .await?;
    identity::set_current_company(&handle, &session, &user, "the").await?;
    let multi = open_again(&db, &handle, "owner@example.com").await?;
    person(&db, &handle, "a@example.com").await?;
    person(&db, &handle, "b@example.com").await?;
    let a_user = identity::get_user(&handle, "a@example.com").await?.id;
    let b_user = identity::get_user(&handle, "b@example.com").await?.id;
    identity::add_company_member(&handle, "the", &a_user).await?;
    identity::add_company_member(&handle, "south", &b_user).await?;
    let a = open_again(&db, &handle, "a@example.com").await?;
    let b = open_again(&db, &handle, "b@example.com").await?;
    Ok(World {
        handle,
        a,
        b,
        multi,
        a_user,
        b_user,
    })
}

async fn fill(ctx: &Ctx, operator: &str, title: &str, action: &str) -> Result<Opened> {
    chat::set_settings(
        ctx,
        SettingsChange {
            id: None,
            version: 0,
            online: Some(true),
            welcome: Some(format!("{title} welcome")),
            offline_text: Some(format!("{title} offline")),
            bot: None,
        },
    )
    .await?;
    parity::add_rule(
        ctx.handle(),
        NewRule {
            path: "/pricing".into(),
            country: String::new(),
            action: action.into(),
            position: None,
        },
    )
    .await?;
    parity::add_expertise(
        ctx.handle(),
        NewExpertise {
            name: "Shipping".into(),
        },
    )
    .await?;
    parity::grant(
        ctx.handle(),
        Grant {
            operator: operator.into(),
            expertise: "Shipping".into(),
        },
    )
    .await?;
    let opened = chat::open_for(
        ctx.handle(),
        Opening {
            name: Some(format!("{title} visitor")),
            email: Some("shared@example.com".into()),
            text: Some(format!("{title} private words")),
        },
        Some("Shipping"),
        ctx.now(),
    )
    .await?;
    chat::tag(ctx.handle(), &opened.id, "Priority").await?;
    Ok(opened)
}

#[tokio::test]
async fn one_company_cannot_read_change_route_or_report_anothers_livechat() -> Result<()> {
    let world = ready().await?;
    let a = fill(&world.a, &world.a_user, "A chat", "show").await?;
    let b = fill(&world.b, &world.b_user, "B chat", "hide").await?;

    let a_chats = chat::conversations(world.a.handle(), None, None).await?;
    assert_eq!(a_chats.len(), 1);
    assert_eq!(a_chats[0].company, "the");
    let b_chats = chat::conversations(world.b.handle(), None, None).await?;
    assert_eq!(b_chats.len(), 1);
    assert_eq!(b_chats[0].company, "south");
    assert_eq!(
        chat::conversations(world.multi.handle(), None, None)
            .await?
            .len(),
        2
    );
    assert!(chat::get(world.a.handle(), &b.id).await.is_err());
    assert_eq!(
        chat::get(world.multi.handle(), &b.id)
            .await?
            .conversation
            .company,
        "south"
    );
    assert!(
        chat::reply(
            &world.a,
            Said {
                id: b.id.clone(),
                text: "Stolen".into(),
            }
        )
        .await
        .is_err()
    );
    assert!(chat::close(&world.a, &b.id, 1).await.is_err());
    assert!(chat::tag(world.a.handle(), &b.id, "Stolen").await.is_err());
    assert!(
        chat::chat_for_token(world.a.handle(), &b.token)
            .await
            .is_err()
    );

    chat::reply(
        &world.a,
        Said {
            id: a.id.clone(),
            text: "A answer".into(),
        },
    )
    .await?;
    chat::reply(
        &world.b,
        Said {
            id: b.id.clone(),
            text: "B answer".into(),
        },
    )
    .await?;
    let a_report = chat::operator_report(world.a.handle()).await?;
    assert_eq!(a_report.len(), 1);
    assert_eq!(a_report[0].operator, world.a_user);
    assert_eq!(a_report[0].chats, 1);
    let b_report = chat::operator_report(world.b.handle()).await?;
    assert_eq!(b_report.len(), 1);
    assert_eq!(b_report[0].operator, world.b_user);
    assert_eq!(chat::operator_report(world.multi.handle()).await?.len(), 2);

    assert_eq!(
        chat::settings(world.a.handle()).await?.welcome,
        "A chat welcome"
    );
    assert_eq!(
        chat::settings(world.b.handle()).await?.welcome,
        "B chat welcome"
    );
    assert_eq!(
        parity::rules(world.a.handle(), &Page::default())
            .await?
            .rows
            .len(),
        1
    );
    assert_eq!(
        parity::rules(world.multi.handle(), &Page::default())
            .await?
            .rows
            .len(),
        2
    );
    assert_eq!(
        parity::button_for(world.a.handle(), "/pricing", "").await?,
        "show"
    );
    assert_eq!(
        parity::button_for(world.b.handle(), "/pricing", "").await?,
        "hide"
    );
    assert_eq!(
        parity::expertises(world.a.handle(), &Page::default())
            .await?
            .rows
            .len(),
        1
    );
    assert_eq!(
        parity::expertises(world.multi.handle(), &Page::default())
            .await?
            .rows
            .len(),
        2
    );
    assert_eq!(
        parity::route(world.a.handle(), "Shipping").await?,
        Some(world.a_user.clone())
    );
    assert_eq!(
        parity::route(world.b.handle(), "Shipping").await?,
        Some(world.b_user.clone())
    );

    let public = chat::chat_for_token(world.multi.handle(), &b.token).await?;
    assert_eq!(public.conversation.company, "south");
    chat::say(
        world.multi.handle(),
        &b.token,
        "Public reply",
        world.b.now(),
    )
    .await?;
    assert_eq!(
        chat::chat_for_token(world.multi.handle(), &b.token)
            .await?
            .conversation
            .company,
        "south"
    );
    let version = chat::get(world.b.handle(), &b.id)
        .await?
        .conversation
        .version;
    chat::close(&world.multi, &b.id, version).await?;
    chat::rate(
        world.multi.handle(),
        &b.token,
        Rating {
            rating: "good".into(),
            note: Some("South only".into()),
        },
        world.b.now(),
    )
    .await?;
    assert!(
        chat::chat_for_token(world.a.handle(), &b.token)
            .await
            .is_err()
    );

    let mut gates = world
        .handle
        .conn()
        .query("SELECT VALUE record::id(company) FROM livechat_open_gate")
        .await
        .map_err(AppError::from)?;
    let mut gates: Vec<String> = gates.take(0).map_err(AppError::from)?;
    gates.sort();
    assert_eq!(gates, vec!["south", "the"]);

    let reading = world.a.handle().company_read();
    for table in TABLES {
        let mut response = reading
            .conn()
            .query(format!(
                "SELECT VALUE record::id(company ?? type::record('company', 'the')) FROM {table}"
            ))
            .await
            .map_err(AppError::from)?;
        let companies: Vec<String> = response.take(0).map_err(AppError::from)?;
        if *table == "livechat_conversation" {
            assert!(companies.is_empty(), "conversation stays PERMISSIONS NONE");
        } else {
            assert!(!companies.is_empty(), "{table}");
            assert!(companies.iter().all(|company| company == "the"), "{table}");
        }
    }
    let b_rule = parity::rules(world.b.handle(), &Page::default())
        .await?
        .rows[0]
        .id
        .clone();
    reading
        .conn()
        .query("UPDATE type::record('livechat_rule', $id) SET action = 'show'")
        .bind(("id", b_rule))
        .await
        .ok();
    let mut raw_create = reading
        .conn()
        .query(
            "CREATE livechat_rule SET company = company:south,
                 path = '/stolen', country = '', action = 'show', position = 10",
        )
        .await
        .map_err(AppError::from)?
        .check()
        .map_err(AppError::from)?;
    let created: Vec<serde_json::Value> = raw_create.take(0).map_err(AppError::from)?;
    assert!(created.is_empty());
    assert_eq!(
        parity::button_for(world.b.handle(), "/pricing", "").await?,
        "hide"
    );
    Ok(())
}

#[tokio::test]
async fn old_livechat_rows_migrate_to_the_first_company() -> Result<()> {
    let world = ready().await?;
    let opened = fill(&world.a, &world.a_user, "Old chat", "show").await?;
    world
        .handle
        .conn()
        .query(
            "REMOVE FIELD IF EXISTS company ON livechat_setting;
             REMOVE FIELD IF EXISTS company ON livechat_conversation;
             REMOVE FIELD IF EXISTS company ON livechat_rule;
             REMOVE FIELD IF EXISTS company ON livechat_tag;
             REMOVE FIELD IF EXISTS company ON livechat_expertise;
             REMOVE FIELD IF EXISTS company ON livechat_operator_skill;
             REMOVE FIELD IF EXISTS company ON livechat_open_gate;
             UPDATE _schema_version:livechat SET fingerprint = NONE;",
        )
        .await
        .map_err(AppError::from)?
        .check()
        .map_err(AppError::from)?;
    xlarge_module_livechat::migrate(&world.handle).await?;
    for table in TABLES {
        let mut response = world
            .handle
            .conn()
            .query(format!("SELECT VALUE record::id(company) FROM {table}"))
            .await
            .map_err(AppError::from)?;
        let companies: Vec<String> = response.take(0).map_err(AppError::from)?;
        assert_eq!(companies, vec!["the"], "{table}");
    }
    assert_eq!(
        chat::get(world.a.handle(), &opened.id)
            .await?
            .conversation
            .company,
        "the"
    );
    assert!(chat::get(world.b.handle(), &opened.id).await.is_err());
    assert_eq!(
        chat::chat_for_token(world.a.handle(), &opened.token)
            .await?
            .conversation
            .company,
        "the"
    );
    Ok(())
}
