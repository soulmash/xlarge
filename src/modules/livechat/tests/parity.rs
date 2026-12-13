//! Rules, tags and expertise (spec 197). The longest page wins, a country
//! beats a blank rule of the same length, a tag stays on the conversation,
//! and a chat goes to the matching operator with the fewest open chats.

use chrono::Utc;
use xlarge_module_livechat::chat;
use xlarge_module_livechat::model::{Opening, SettingsChange};
use xlarge_module_livechat::parity::{self, Grant, NewExpertise, NewRule, Rule};
use xlarge_platform::clock::Clock;
use xlarge_platform::context::Ctx;
use xlarge_platform::db::{Db, Handle, TenantId};
use xlarge_platform::error::Result;
use xlarge_platform::files::Store;
use xlarge_platform::identity::{self, NewUser, Role};
use xlarge_platform::talk;

fn rule(path: &str, country: &str, action: &str, position: i64) -> Rule {
    Rule {
        id: path.to_string() + country,
        path: path.to_string(),
        country: country.to_string(),
        action: action.to_string(),
        position,
    }
}

#[test]
fn the_longest_page_wins_and_a_country_beats_a_blank_rule() {
    let rules = vec![
        rule("/", "", "show", 10),
        rule("/pricing", "", "notify", 10),
        rule("/pricing", "DE", "hide", 20),
        rule("/pricing/pro", "", "open", 30),
    ];
    assert_eq!(parity::decide(&rules, "/pricing", "DE"), "hide");
    assert_eq!(parity::decide(&rules, "/pricing", "tr"), "notify");
    assert_eq!(parity::decide(&rules, "/pricing/pro", "DE"), "open");
    assert_eq!(parity::decide(&rules, "/other", "DE"), "show");
    assert_eq!(parity::decide(&rules, "/pricing-extra", "DE"), "show");
    assert!(!parity::path_matches("/pricing", "/pricing-extra"));
}

async fn workspace(db: &Db) -> Result<Handle> {
    xlarge_platform::tenant::create(
        db,
        xlarge_platform::tenant::NewTenant {
            key: "acme".into(),
            name: "Acme".into(),
            timezone: Some("UTC".into()),
            base_currency: None,
            state: None,
        },
    )
    .await?;
    xlarge_platform::entitlement::grant(db, "acme", "livechat", None, None).await?;
    let handle = db.tenant(&TenantId::parse("acme")?).await?;
    xlarge_platform::tenant::migrate(db).await?;
    identity::migrate(&handle).await?;
    xlarge_module_livechat::migrate(&handle).await?;
    Ok(handle)
}

async fn owner(db: &Db, handle: &Handle) -> Result<(Ctx, String)> {
    let user = identity::create_user(
        handle,
        NewUser {
            email: "olga@example.com".into(),
            name: "Olga".into(),
            role: Role::Owner,
            password: Some("a long enough password".into()),
        },
    )
    .await?;
    let grant = identity::sign_in(handle, "olga@example.com", "a long enough password").await?;
    let ctx = Ctx::open(db, &Store::in_memory(), "acme", &grant.token).await?;
    Ok((ctx, user.id))
}

fn refused(found: Result<impl std::fmt::Debug>, code: &str) {
    match found {
        Err(err) => assert_eq!(err.code, code, "{err:?}"),
        Ok(answer) => panic!("expected {code}, got {answer:?}"),
    }
}

#[tokio::test]
async fn a_rule_a_tag_and_the_least_busy_expert_are_kept() -> Result<()> {
    let db = Db::in_memory()
        .await?
        .with_clock(Clock::fixed("2026-11-17T10:00:00Z").expect("an instant"));
    let handle = workspace(&db).await?;
    let (owner, olga) = owner(&db, &handle).await?;
    chat::set_settings(
        &owner,
        SettingsChange {
            id: None,
            version: 0,
            online: Some(true),
            welcome: None,
            offline_text: None,
            bot: None,
        },
    )
    .await?;

    refused(
        parity::add_rule(
            &handle,
            NewRule {
                path: "pricing".into(),
                country: String::new(),
                action: "hide".into(),
                position: None,
            },
        )
        .await,
        "livechat.bad_path",
    );
    parity::add_rule(
        &handle,
        NewRule {
            path: "/pricing".into(),
            country: String::new(),
            action: "notify".into(),
            position: Some(10),
        },
    )
    .await?;
    parity::add_rule(
        &handle,
        NewRule {
            path: "/pricing".into(),
            country: "de".into(),
            action: "hide".into(),
            position: None,
        },
    )
    .await?;
    assert_eq!(parity::button_for(&handle, "/pricing", "DE").await?, "hide");
    assert_eq!(
        parity::button_for(&handle, "/pricing", "TR").await?,
        "notify"
    );
    assert_eq!(parity::button_for(&handle, "/about", "").await?, "show");

    let opened = chat::open(
        &handle,
        Opening {
            name: Some("Ayse".into()),
            email: Some("ayse@example.com".into()),
            text: None,
        },
        Utc::now(),
    )
    .await?;
    let tagged = chat::tag(&handle, &opened.id, "Billing").await?;
    assert_eq!(tagged.conversation.tags, vec!["Billing".to_string()]);
    let again = chat::tag(&handle, &opened.id, "billing").await?;
    assert_eq!(again.conversation.tags, vec!["Billing".to_string()]);

    let burak = identity::create_user(
        &handle,
        NewUser {
            email: "burak@example.com".into(),
            name: "Burak".into(),
            role: Role::Staff,
            password: Some("a long enough password".into()),
        },
    )
    .await?;
    parity::add_expertise(
        &handle,
        NewExpertise {
            name: "Shipping".into(),
        },
    )
    .await?;
    for operator in [&olga, &burak.id] {
        parity::grant(
            &handle,
            Grant {
                operator: operator.clone(),
                expertise: "shipping".into(),
            },
        )
        .await?;
    }
    let (first_id, second_id) = if olga < burak.id {
        (olga.clone(), burak.id.clone())
    } else {
        (burak.id.clone(), olga.clone())
    };
    let first = chat::open_for(
        &handle,
        Opening {
            name: Some("First".into()),
            email: None,
            text: None,
        },
        Some("Shipping"),
        Utc::now(),
    )
    .await?;
    let second = chat::open_for(
        &handle,
        Opening {
            name: Some("Second".into()),
            email: None,
            text: None,
        },
        Some("Shipping"),
        Utc::now(),
    )
    .await?;
    let plain = chat::open_for(
        &handle,
        Opening {
            name: Some("Plain".into()),
            email: None,
            text: None,
        },
        Some("Nobody"),
        Utc::now(),
    )
    .await?;
    assert_eq!(routed(&handle, &first.id).await?, Some(first_id.clone()));
    assert_eq!(routed(&handle, &second.id).await?, Some(second_id));
    assert_eq!(routed(&handle, &plain.id).await?, None);
    let channel = channel_of(&handle, &first.id).await?;
    let members = talk::members(&handle, &channel).await?;
    assert!(
        members.iter().any(|member| member.id == first_id),
        "{members:?}"
    );
    Ok(())
}

/// A rule that sorts after the first page still decides the button.
#[tokio::test]
async fn the_button_reads_every_rule() -> Result<()> {
    let db = Db::in_memory()
        .await?
        .with_clock(Clock::fixed("2026-11-17T10:00:00Z").expect("an instant"));
    let handle = workspace(&db).await?;
    for n in 0..200 {
        parity::add_rule(
            &handle,
            NewRule {
                path: format!("/pad/{n:03}"),
                country: String::new(),
                action: "notify".into(),
                position: Some(0),
            },
        )
        .await?;
    }
    parity::add_rule(
        &handle,
        NewRule {
            path: "/shop".into(),
            country: String::new(),
            action: "hide".into(),
            position: Some(10),
        },
    )
    .await?;
    assert_eq!(parity::button_for(&handle, "/shop", "TR").await?, "hide");
    Ok(())
}

/// An operator who is not an account is refused, and no skill is stored.
#[tokio::test]
async fn a_grant_names_an_account() -> Result<()> {
    let db = Db::in_memory()
        .await?
        .with_clock(Clock::fixed("2026-11-17T10:00:00Z").expect("an instant"));
    let handle = workspace(&db).await?;
    refused(
        parity::grant(
            &handle,
            Grant {
                operator: "nobody".into(),
                expertise: "Shipping".into(),
            },
        )
        .await,
        "livechat.no_such_operator",
    );
    let mut found = handle
        .conn()
        .query("SELECT id FROM livechat_operator_skill")
        .await
        .map_err(xlarge_platform::error::AppError::from)?;
    let rows: Vec<serde_json::Value> = found
        .take(0)
        .map_err(xlarge_platform::error::AppError::from)?;
    assert!(rows.is_empty(), "{rows:?}");
    Ok(())
}

async fn routed(handle: &Handle, id: &str) -> Result<Option<String>> {
    let mut found = handle
        .conn()
        .query(
            "SELECT routed ?? NONE AS routed
             FROM type::record('livechat_conversation', $id)",
        )
        .bind(("id", id.to_string()))
        .await
        .map_err(xlarge_platform::error::AppError::from)?;
    let rows: Vec<serde_json::Value> = found
        .take(0)
        .map_err(xlarge_platform::error::AppError::from)?;
    Ok(rows
        .first()
        .and_then(|row| row["routed"].as_str().map(str::to_string)))
}

async fn channel_of(handle: &Handle, id: &str) -> Result<String> {
    let mut found = handle
        .conn()
        .query(
            "SELECT VALUE record::id(channel)
             FROM type::record('livechat_conversation', $id)",
        )
        .bind(("id", id.to_string()))
        .await
        .map_err(xlarge_platform::error::AppError::from)?;
    let ids: Vec<String> = found
        .take(0)
        .map_err(xlarge_platform::error::AppError::from)?;
    Ok(ids.into_iter().next().unwrap_or_default())
}
