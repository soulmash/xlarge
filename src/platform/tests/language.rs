//! A person's language and their workspace's (spec 210, Design 3): stored,
//! refused when the registry does not know the tag, set only by whom it
//! belongs to, read in the order person > workspace > device > en, carried by
//! a takeout, and absent on a workspace from before.

use xlarge_platform::context::Ctx;
use xlarge_platform::db::{Db, Handle, TenantId};
use xlarge_platform::error::Result;
use xlarge_platform::files::Store;
use xlarge_platform::identity::{self, NewUser, Role};
use xlarge_platform::language::{self, Chosen};
use xlarge_platform::registry::Registry;
use xlarge_platform::tenant::{self, NewTenant};

const PASSWORD: &str = "a long enough password";

fn registry() -> Registry {
    let mut registry = Registry::new();
    registry
        .add(xlarge_platform::actions::definitions())
        .expect("the platform's own actions");
    registry
}

async fn workspace(db: &Db, key: &str) -> Result<Handle> {
    tenant::create(
        db,
        NewTenant {
            key: key.into(),
            name: key.into(),
            timezone: None,
            base_currency: None,
            state: None,
        },
    )
    .await?;
    let handle = db.tenant(&TenantId::parse(key)?).await?;
    identity::migrate(&handle).await?;
    for (email, role) in [
        ("owner@example.com", Role::Owner),
        ("manager@example.com", Role::Manager),
        ("operator@example.com", Role::Operator),
        ("staff@example.com", Role::Staff),
    ] {
        identity::create_user(
            &handle,
            NewUser {
                email: email.into(),
                name: email.into(),
                role,
                password: Some(PASSWORD.into()),
            },
        )
        .await?;
    }
    Ok(handle)
}

async fn sign_in(db: &Db, key: &str, email: &str) -> Result<Ctx> {
    let handle = db.tenant(&TenantId::parse(key)?).await?;
    let grant = identity::sign_in(&handle, email, PASSWORD).await?;
    Ctx::open(db, &Store::in_memory(), key, &grant.token).await
}

async fn stored_language(handle: &Handle, email: &str) -> Result<Option<String>> {
    Ok(identity::get_user(handle, email).await?.language)
}

async fn workspace_language(handle: &Handle) -> Result<Option<String>> {
    let mut response = handle
        .conn()
        .query("RETURN type::record('workspace_setting', 'the').language")
        .await?;
    Ok(response.take(0)?)
}

fn device(x_xl_language: Option<&'static str>, accept: Option<&'static str>) -> http::HeaderMap {
    let mut headers = http::HeaderMap::new();
    if let Some(tag) = x_xl_language {
        headers.insert("x-xl-language", http::HeaderValue::from_static(tag));
    }
    if let Some(tags) = accept {
        headers.insert("accept-language", http::HeaderValue::from_static(tags));
    }
    headers
}

async fn answered(db: &Db, email: &str, headers: &http::HeaderMap) -> Result<String> {
    let ctx = sign_in(db, "acme", email).await?;
    Ok(language::negotiate_for(&ctx, headers).await?.tag.clone())
}

#[tokio::test]
async fn a_person_set_wins_over_the_workspace_and_the_device() -> Result<()> {
    let db = Db::in_memory().await?;
    let _handle = workspace(&db, "acme").await?;
    let registry = registry();
    let owner = sign_in(&db, "acme", "owner@example.com").await?;
    let staff = sign_in(&db, "acme", "staff@example.com").await?;
    registry
        .call(
            &owner,
            "tenant.set_language",
            serde_json::json!({ "language": "tr" }),
        )
        .await?;
    let set = registry
        .call(
            &staff,
            "auth.set_language",
            serde_json::json!({ "language": "de" }),
        )
        .await?;
    assert_eq!(set["language"], "de");
    let headers = device(Some("en"), Some("tr"));
    assert_eq!(answered(&db, "staff@example.com", &headers).await?, "de");
    assert_eq!(
        registry
            .call(&staff, "auth.language", serde_json::json!({}))
            .await?,
        serde_json::json!({ "person": "de", "workspace": "tr" })
    );
    Ok(())
}

#[tokio::test]
async fn a_workspace_set_and_a_person_unset_wins_over_the_device() -> Result<()> {
    let db = Db::in_memory().await?;
    let handle = workspace(&db, "acme").await?;
    let registry = registry();
    let owner = sign_in(&db, "acme", "owner@example.com").await?;
    let staff = sign_in(&db, "acme", "staff@example.com").await?;
    registry
        .call(
            &owner,
            "tenant.set_language",
            serde_json::json!({ "language": "de" }),
        )
        .await?;
    assert_eq!(workspace_language(&handle).await?.as_deref(), Some("de"));
    // Set and then cleared: the person follows the workspace again.
    registry
        .call(
            &staff,
            "auth.set_language",
            serde_json::json!({ "language": "tr" }),
        )
        .await?;
    let cleared = registry
        .call(
            &staff,
            "auth.set_language",
            serde_json::json!({ "language": null }),
        )
        .await?;
    assert_eq!(cleared["language"], serde_json::Value::Null);
    assert_eq!(stored_language(&handle, "staff@example.com").await?, None);
    let headers = device(Some("tr"), Some("tr"));
    assert_eq!(answered(&db, "staff@example.com", &headers).await?, "de");
    Ok(())
}

#[tokio::test]
async fn neither_set_the_device_decides_with_both_headers() -> Result<()> {
    let db = Db::in_memory().await?;
    let _handle = workspace(&db, "acme").await?;
    let registry = registry();
    let owner = sign_in(&db, "acme", "owner@example.com").await?;
    // Set and cleared, with nothing at all sent: the workspace chose nothing.
    registry
        .call(
            &owner,
            "tenant.set_language",
            serde_json::json!({ "language": "tr" }),
        )
        .await?;
    registry
        .call(&owner, "tenant.set_language", serde_json::json!({}))
        .await?;
    let email = "operator@example.com";
    assert_eq!(
        answered(&db, email, &device(Some("de"), Some("tr"))).await?,
        "de"
    );
    assert_eq!(
        answered(&db, email, &device(None, Some("tr-TR,tr;q=0.9"))).await?,
        "tr"
    );
    assert_eq!(
        answered(&db, email, &device(Some("fr"), Some("de"))).await?,
        "de"
    );
    Ok(())
}

#[tokio::test]
async fn nothing_usable_is_english() -> Result<()> {
    let db = Db::in_memory().await?;
    let _handle = workspace(&db, "acme").await?;
    let email = "operator@example.com";
    assert_eq!(answered(&db, email, &device(None, None)).await?, "en");
    assert_eq!(
        answered(&db, email, &device(Some("fr"), Some("*"))).await?,
        "en"
    );
    Ok(())
}

#[tokio::test]
async fn a_tag_the_registry_does_not_know_is_refused_when_set() -> Result<()> {
    let db = Db::in_memory().await?;
    let handle = workspace(&db, "acme").await?;
    let registry = registry();
    let owner = sign_in(&db, "acme", "owner@example.com").await?;
    for asked in ["xx", "fr", "de-CH", "english", "tr;q=1"] {
        let own = registry
            .call(
                &owner,
                "auth.set_language",
                serde_json::json!({ "language": asked }),
            )
            .await
            .expect_err(asked);
        assert_eq!(own.code, "auth.language.unknown", "{asked}");
        assert_eq!(own.field.as_deref(), Some("language"), "{asked}");
        let theirs = registry
            .call(
                &owner,
                "tenant.set_language",
                serde_json::json!({ "language": asked }),
            )
            .await
            .expect_err(asked);
        assert_eq!(theirs.code, "tenant.language.unknown", "{asked}");
    }
    assert_eq!(stored_language(&handle, "owner@example.com").await?, None);
    assert_eq!(workspace_language(&handle).await?, None);
    // A tag the registry knows is kept in its own spelling.
    registry
        .call(
            &owner,
            "auth.set_language",
            serde_json::json!({ "language": "DE" }),
        )
        .await?;
    assert_eq!(
        stored_language(&handle, "owner@example.com")
            .await?
            .as_deref(),
        Some("de")
    );
    // A write that skips the action still cannot store what is no tag.
    let skipped = handle
        .conn()
        .query("UPSERT workspace_setting:the SET language = 'not a tag!'")
        .await?
        .check();
    assert!(skipped.is_err(), "{skipped:?}");
    assert_eq!(workspace_language(&handle).await?, None);
    Ok(())
}

#[tokio::test]
async fn a_person_cannot_set_another_persons_language() -> Result<()> {
    let db = Db::in_memory().await?;
    let handle = workspace(&db, "acme").await?;
    let registry = registry();
    let owner = sign_in(&db, "acme", "owner@example.com").await?;
    let staff_id = identity::get_user(&handle, "staff@example.com").await?.id;
    for named in ["id", "user", "account", "person"] {
        let refused = registry
            .call(
                &owner,
                "auth.set_language",
                serde_json::json!({ "language": "de", named: staff_id }),
            )
            .await
            .expect_err(named);
        assert_ne!(refused.code, "action.unknown", "{named}");
    }
    assert_eq!(stored_language(&handle, "staff@example.com").await?, None);
    assert_eq!(stored_language(&handle, "owner@example.com").await?, None);
    // What the action does write is the caller's own account.
    let set = registry
        .call(
            &owner,
            "auth.set_language",
            serde_json::json!({ "language": "de" }),
        )
        .await?;
    assert_eq!(set["id"], owner.principal().user.as_str());
    assert_eq!(stored_language(&handle, "staff@example.com").await?, None);
    assert_eq!(
        stored_language(&handle, "owner@example.com")
            .await?
            .as_deref(),
        Some("de")
    );
    Ok(())
}

#[tokio::test]
async fn a_non_owner_cannot_set_the_workspace_language() -> Result<()> {
    let db = Db::in_memory().await?;
    let handle = workspace(&db, "acme").await?;
    let registry = registry();
    for email in [
        "manager@example.com",
        "operator@example.com",
        "staff@example.com",
    ] {
        let ctx = sign_in(&db, "acme", email).await?;
        let refused = registry
            .call(
                &ctx,
                "tenant.set_language",
                serde_json::json!({ "language": "de" }),
            )
            .await
            .expect_err(email);
        assert_eq!(refused.status, 403, "{email}: {}", refused.code);
        // Their own is theirs to set.
        registry
            .call(
                &ctx,
                "auth.set_language",
                serde_json::json!({ "language": "tr" }),
            )
            .await?;
    }
    assert_eq!(workspace_language(&handle).await?, None);
    let owner = sign_in(&db, "acme", "owner@example.com").await?;
    registry
        .call(
            &owner,
            "tenant.set_language",
            serde_json::json!({ "language": "de" }),
        )
        .await?;
    assert_eq!(workspace_language(&handle).await?.as_deref(), Some("de"));
    Ok(())
}

#[tokio::test]
async fn the_migration_leaves_people_and_the_workspace_without_a_language() -> Result<()> {
    let db = Db::in_memory().await?;
    let handle = workspace(&db, "acme").await?;
    // The workspace as the version before left it: no field, no table.
    handle
        .conn()
        .query(format!(
            "REMOVE FIELD language ON app_user;
             REMOVE TABLE workspace_setting;
             UPDATE type::record('{table}', 'identity') SET version = $before, fingerprint = NONE;",
            table = xlarge_platform::schema::VERSION_TABLE
        ))
        .bind(("before", identity::SCHEMA_VERSION - 1))
        .await?
        .check()?;
    assert!(identity::migrate(&handle).await?);
    assert_eq!(
        xlarge_platform::schema::current_version(&handle, "identity").await?,
        Some(identity::SCHEMA_VERSION)
    );
    for person in identity::list_users(&handle).await? {
        assert_eq!(person.language, None, "{}", person.email);
        let shown = serde_json::to_value(&person).expect("a person");
        assert!(shown.get("language").is_none(), "{shown}");
    }
    assert_eq!(workspace_language(&handle).await?, None);
    let ctx = sign_in(&db, "acme", "staff@example.com").await?;
    assert_eq!(language::chosen(&ctx).await?, Chosen::default());
    // They read as before: the device decides.
    let headers = device(Some("de"), Some("tr"));
    assert_eq!(
        language::negotiate_for(&ctx, &headers).await?.tag,
        xlarge_platform::i18n::negotiate_request(&headers).tag
    );
    // And an account from before can still be written.
    identity::create_user(
        &handle,
        NewUser {
            email: "late@example.com".into(),
            name: "Late".into(),
            role: Role::Staff,
            password: Some(PASSWORD.into()),
        },
    )
    .await?;
    Ok(())
}

#[tokio::test]
async fn a_takeout_and_a_restore_carry_both_languages() -> Result<()> {
    let db = Db::in_memory().await?;
    let store = Store::in_memory();
    let _handle = workspace(&db, "acme").await?;
    let registry = registry();
    let owner = sign_in(&db, "acme", "owner@example.com").await?;
    let staff = sign_in(&db, "acme", "staff@example.com").await?;
    registry
        .call(
            &owner,
            "tenant.set_language",
            serde_json::json!({ "language": "de" }),
        )
        .await?;
    registry
        .call(
            &staff,
            "auth.set_language",
            serde_json::json!({ "language": "tr" }),
        )
        .await?;

    let takeout = tenant::export(&db, &store, "acme").await?;
    let restored = tenant::import(&db, &store, "acme_again", "Acme again", &takeout).await?;
    let handle = db.tenant(&restored.id()?).await?;
    assert_eq!(
        stored_language(&handle, "staff@example.com")
            .await?
            .as_deref(),
        Some("tr")
    );
    assert_eq!(stored_language(&handle, "owner@example.com").await?, None);
    assert_eq!(workspace_language(&handle).await?.as_deref(), Some("de"));
    Ok(())
}
