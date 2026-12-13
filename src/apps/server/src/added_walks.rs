//! The connector's tool list and who may be told about a record follow the
//! account, not only the role (spec 149).

use serde_json::json;
use xlarge_platform::agents::Level;
use xlarge_platform::context::Ctx;
use xlarge_platform::db::{Db, TenantId};
use xlarge_platform::entitlement;
use xlarge_platform::error::{AppError, Result};
use xlarge_platform::files::Store;
use xlarge_platform::identity::{self, NewUser, Role};
use xlarge_platform::lending::Lent;
use xlarge_platform::manifest::LendsDecl;
use xlarge_platform::registry::{ActionDef, ActionKind, Registry};
use xlarge_platform::tenant::{self, NewTenant};

use crate::mcp::{Caller, Tools};
use crate::talk;

const PASSWORD: &str = "a long enough password";

fn read_ok(_ctx: Ctx, _input: serde_json::Value) -> xlarge_platform::registry::ActionResult {
    Box::pin(async { Ok(json!({ "open": true })) })
}

fn registry() -> Result<Registry> {
    let mut registry = Registry::new();
    registry.add([
        ActionDef {
            name: "work.publish",
            permission: "work.publish",
            kind: ActionKind::Read,
            confirm: false,
            script_safe: false,
            summary: "The page only an owner may open",
            personal: &[],
            handler: read_ok,
        },
        ActionDef {
            name: "platform.look",
            permission: "platform.admin",
            kind: ActionKind::Read,
            confirm: false,
            script_safe: false,
            summary: "A platform read an owner may run",
            personal: &[],
            handler: read_ok,
        },
    ])?;
    let depends = vec!["platform".to_string()];
    registry.lendable(
        "work",
        &depends,
        &[LendsDecl {
            name: "work.reading".into(),
            summary: "Read the page and the platform read".into(),
            actions: vec!["work.publish".into(), "platform.look".into()],
            rate: 60,
            days: 7,
        }],
    )?;
    Ok(registry)
}

async fn workspace() -> Result<(Db, xlarge_platform::db::Handle)> {
    let db = Db::in_memory().await?;
    tenant::create(
        &db,
        NewTenant {
            key: "workspace".into(),
            name: "Workspace".into(),
            timezone: None,
            base_currency: None,
            state: None,
        },
    )
    .await?;
    entitlement::grant(&db, "workspace", "work", None, None).await?;
    entitlement::grant(&db, "workspace", "identity", None, None).await?;
    entitlement::grant(&db, "workspace", "partners", None, None).await?;
    let handle = db.tenant(&TenantId::parse("workspace")?).await?;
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
    Ok((db, handle))
}

async fn session(db: &Db, email: &str) -> Result<(String, Ctx)> {
    let handle = db.tenant(&TenantId::parse("workspace")?).await?;
    let grant = identity::sign_in(&handle, email, PASSWORD).await?;
    let ctx = Ctx::open(db, &Store::in_memory(), "workspace", &grant.token).await?;
    Ok((grant.token, ctx))
}

fn connector<'a>(ctx: &'a Ctx) -> Caller<'a> {
    Caller::Connector {
        ctx,
        level: Level::Masked,
    }
}

async fn offered(tools: &Tools, ctx: &Ctx) -> Result<Vec<String>> {
    let agent = ctx.lent_to_an_agent(Lent {
        id: "one".into(),
        rights: "work.reading".into(),
    });
    let answer = tools
        .answer(
            &connector(&agent),
            &json!({"jsonrpc": "2.0", "id": 1, "method": "tools/list", "params": {}}),
        )
        .await
        .expect("a list");
    let names = answer["result"]["tools"]
        .as_array()
        .expect("tools")
        .iter()
        .filter_map(|tool| tool["name"].as_str().map(str::to_string))
        .collect();
    Ok(names)
}

#[tokio::test]
async fn a_connector_offers_the_action_the_registry_would_run() -> Result<()> {
    let (db, handle) = workspace().await?;
    let registry = registry()?;
    let tools = Tools::new(registry.clone());
    let owner = identity::get_user(&handle, "owner@example.com").await?.id;
    let operator = identity::get_user(&handle, "operator@example.com").await?;
    let manager = identity::get_user(&handle, "manager@example.com").await?;
    let (operator_token, operator_ctx) = session(&db, "operator@example.com").await?;
    let (manager_token, manager_ctx) = session(&db, "manager@example.com").await?;

    let none = offered(&tools, &operator_ctx).await?;
    assert!(!none.iter().any(|name| name == "work_publish"), "{none:?}");
    assert!(!none.iter().any(|name| name == "platform_look"), "{none:?}");
    assert!(
        registry
            .call(&operator_ctx, "work.publish", json!({}))
            .await
            .is_err()
    );

    handle
        .conn()
        .query("UPDATE type::record('app_user', $id) SET added = ['work.publish']")
        .bind(("id", operator.id.clone()))
        .await
        .map_err(AppError::from)?
        .check()
        .map_err(AppError::from)?;
    let operator_ctx = Ctx::open(&db, &Store::in_memory(), "workspace", &operator_token).await?;
    let granted = offered(&tools, &operator_ctx).await?;
    assert!(
        granted.iter().any(|name| name == "work_publish"),
        "{granted:?}"
    );
    assert!(
        !granted.iter().any(|name| name == "platform_look"),
        "{granted:?}"
    );
    assert!(
        registry
            .call(&operator_ctx, "work.publish", json!({}))
            .await?["open"]
            .as_bool()
            .unwrap_or(false)
    );

    let manager_none = offered(&tools, &manager_ctx).await?;
    assert!(
        !manager_none.iter().any(|name| name == "work_publish"),
        "{manager_none:?}"
    );
    assert!(
        !manager_none.iter().any(|name| name == "platform_look"),
        "{manager_none:?}"
    );

    handle
        .conn()
        .query("UPDATE type::record('app_user', $id) SET delegation = { owner: $owner }")
        .bind(("id", manager.id.clone()))
        .bind(("owner", owner.clone()))
        .await
        .map_err(AppError::from)?
        .check()
        .map_err(AppError::from)?;
    let manager_ctx = Ctx::open(&db, &Store::in_memory(), "workspace", &manager_token).await?;
    let holding = offered(&tools, &manager_ctx).await?;
    assert!(
        holding.iter().any(|name| name == "work_publish"),
        "{holding:?}"
    );
    assert!(
        holding.iter().any(|name| name == "platform_look"),
        "{holding:?}"
    );
    for action in ["work.publish", "platform.look"] {
        assert_eq!(
            registry.call(&manager_ctx, action, json!({})).await?["open"],
            true,
            "{action}"
        );
    }
    Ok(())
}

#[tokio::test]
async fn a_person_granted_the_read_is_among_the_readers() -> Result<()> {
    let (db, handle) = workspace().await?;
    let owner = session(&db, "owner@example.com").await?.1;
    let staff = identity::get_user(&handle, "staff@example.com").await?;

    let before = talk::readers(&owner, &["identity"]).await?;
    assert!(
        !before.iter().any(|user| user.id == staff.id),
        "a member of staff is not among the readers of the workspace"
    );

    handle
        .conn()
        .query("UPDATE type::record('app_user', $id) SET added = ['identity.read']")
        .bind(("id", staff.id.clone()))
        .await
        .map_err(AppError::from)?
        .check()
        .map_err(AppError::from)?;

    let granted = talk::readers(&owner, &["identity"]).await?;
    assert!(
        granted.iter().any(|user| user.id == staff.id),
        "the added read puts them among the readers"
    );

    identity::set_modules(&handle, "staff@example.com", Some(vec!["partners".into()])).await?;
    let narrowed = talk::readers(&owner, &["identity"]).await?;
    assert!(
        !narrowed.iter().any(|user| user.id == staff.id),
        "a closed module stays closed"
    );
    let partners = talk::readers(&owner, &["partners"]).await?;
    assert!(
        partners.iter().any(|user| user.id == staff.id),
        "the module they were left on is still open"
    );
    Ok(())
}
