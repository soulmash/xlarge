//! A page the test builds (spec 149). Its read is a permission the role matrix
//! gives only to the owner. The menu and the registry ask the same answer:
//! the role, a permission added on the account, or a delegation. A follow
//! open under the old list or the old delegation ends at its next pulse.

use axum::body::Body;
use axum::http::Request;
use tower::ServiceExt;
use xlarge_door::{BoxFuture, NavItem, Product};
use xlarge_platform::context::Ctx;
use xlarge_platform::db::{Db, Handle, TenantId};
use xlarge_platform::entitlement;
use xlarge_platform::error::{AppError, Result};
use xlarge_platform::files::Store;
use xlarge_platform::identity::{self, NewUser, Role};
use xlarge_platform::manifest::ModuleManifest;
use xlarge_platform::registry::{ActionDef, ActionKind, Registry};
use xlarge_platform::tenant::{self, NewTenant};

const PASSWORD: &str = "a long enough password";

const PAGE: &str = r#"
surface = "work.page"
title = "work.title.page"

[query]
action = "work.publish"

[[components]]
id = "root"
type = "Card"
title = "work.title.page"
"#;

const MANIFEST: &str = r#"
key = "work"
name = "Work"
group = "work"
edition = "community"
schema_version = 1

[[extends.nav]]
surface = "work.page"
label = "work.nav.page"
group = "work"
icon = "star"
order = 1

[[follows]]
table = "slip"
reads = ["work.read"]
"#;

struct Desk;

fn read_ok(_ctx: Ctx, _input: serde_json::Value) -> xlarge_platform::registry::ActionResult {
    Box::pin(async { Ok(serde_json::json!({ "open": true })) })
}

fn actions() -> [ActionDef; 5] {
    [
        ActionDef {
            name: "work.read",
            permission: "work.read",
            kind: ActionKind::Read,
            confirm: false,
            script_safe: false,
            summary: "A record the role may read",
            personal: &[],
            handler: read_ok,
        },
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
        ActionDef {
            name: "work.for_a_guest",
            permission: "work.guest",
            kind: ActionKind::Read,
            confirm: false,
            script_safe: false,
            summary: "A guest's own read",
            personal: &[],
            handler: read_ok,
        },
        ActionDef {
            name: "work.for_the_portal",
            permission: "work.portal",
            kind: ActionKind::Read,
            confirm: false,
            script_safe: false,
            summary: "A customer's own read",
            personal: &[],
            handler: read_ok,
        },
    ]
}

impl Product for Desk {
    fn registry(&self) -> Result<Registry> {
        let mut registry = Registry::new();
        registry.add(xlarge_door::shell::definitions())?;
        registry.add(actions())?;
        Ok(registry)
    }
    fn manifests(&self) -> Result<Vec<ModuleManifest>> {
        Ok(vec![ModuleManifest::parse(MANIFEST)?])
    }
    fn surfaces(&self) -> Vec<(&'static str, &'static str)> {
        vec![("work.page", PAGE)]
    }
    fn surface(&self, name: &str) -> Result<&'static str> {
        match name {
            "work.page" => Ok(PAGE),
            _ => Err(AppError::not_found("surface.unknown").with("surface", name)),
        }
    }
    fn dictionary(&self, _language: &str) -> Result<serde_json::Value> {
        Ok(serde_json::json!({}))
    }
    fn platform_nav(&self) -> &'static [NavItem] {
        &[]
    }
    fn groups(&self) -> &'static [(&'static str, &'static str)] {
        &[("work", "slate")]
    }
    fn records_devices(&self) -> bool {
        false
    }
    fn is_door_action(&self, _name: &str) -> bool {
        false
    }
    fn door_action<'a>(
        &'a self,
        _db: &'a Db,
        _tenant: &'a str,
        name: &'a str,
        _input: serde_json::Value,
        _token: Option<&'a str>,
        _client: &'a str,
    ) -> BoxFuture<'a, Result<serde_json::Value>> {
        Box::pin(async move { Err(AppError::not_found("action.unknown").with("action", name)) })
    }
}

struct Workspace {
    db: Db,
    handle: Handle,
    owner: String,
}

async fn workspace() -> Result<Workspace> {
    xlarge_door::install(Desk);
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
    let handle = db.tenant(&TenantId::parse("workspace")?).await?;
    identity::migrate(&handle).await?;
    handle
        .conn()
        .query("DEFINE TABLE slip SCHEMALESS; CREATE slip:one SET open = true")
        .await
        .map_err(AppError::from)?
        .check()
        .map_err(AppError::from)?;
    for (email, role) in [
        ("owner@example.com", Role::Owner),
        ("manager@example.com", Role::Manager),
        ("operator@example.com", Role::Operator),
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
    let owner = identity::get_user(&handle, "owner@example.com").await?.id;
    Ok(Workspace { db, handle, owner })
}

async fn token(db: &Db, handle: &Handle, email: &str) -> Result<String> {
    let grant = identity::sign_in(handle, email, PASSWORD).await?;
    let _ = Ctx::open(db, &Store::in_memory(), "workspace", &grant.token).await?;
    Ok(grant.token)
}

async fn open(db: &Db, token: &str) -> Result<Ctx> {
    Ctx::open(db, &Store::in_memory(), "workspace", token).await
}

async fn write(handle: &Handle, sql: &str, id: &str, owner: &str) -> Result<()> {
    handle
        .conn()
        .query(sql)
        .bind(("id", id.to_string()))
        .bind(("owner", owner.to_string()))
        .await
        .map_err(AppError::from)?
        .check()
        .map_err(AppError::from)?;
    Ok(())
}

fn shown(menu: &serde_json::Value) -> bool {
    menu["nav"].as_array().is_some_and(|nav| {
        nav.iter()
            .any(|entry| entry["screen"] == "screen:work.page")
    })
}

async fn menu(registry: &Registry, ctx: &Ctx) -> Result<serde_json::Value> {
    registry
        .call(ctx, "shell.describe", serde_json::json!({}))
        .await
}

async fn opens(registry: &Registry, ctx: &Ctx, action: &str) -> Result<bool> {
    match registry.call(ctx, action, serde_json::json!({})).await {
        Ok(answer) => {
            assert_eq!(answer["open"], true, "{action}");
            Ok(true)
        }
        Err(err) => {
            assert_ne!(err.code, "action.unknown", "{action}");
            Ok(false)
        }
    }
}

#[tokio::test]
async fn the_menu_and_the_registry_agree_on_a_page_only_the_owner_may_open() -> Result<()> {
    let workspace = workspace().await?;
    let registry = xlarge_door::registry()?;
    let manager = identity::get_user(&workspace.handle, "manager@example.com").await?;
    let token = token(&workspace.db, &workspace.handle, "manager@example.com").await?;

    let before = open(&workspace.db, &token).await?;
    assert!(!xlarge_door::shell::may_open(
        &before,
        &registry,
        "work.page"
    ));
    assert!(!shown(&menu(&registry, &before).await?));
    assert!(!opens(&registry, &before, "work.publish").await?);

    write(
        &workspace.handle,
        "UPDATE type::record('app_user', $id) SET added = ['work.publish']",
        &manager.id,
        &workspace.owner,
    )
    .await?;
    let granted = open(&workspace.db, &token).await?;
    assert_eq!(
        granted.principal().added.as_deref(),
        Some(["work.publish".to_string()].as_slice())
    );
    assert!(xlarge_door::shell::may_open(
        &granted,
        &registry,
        "work.page"
    ));
    assert!(shown(&menu(&registry, &granted).await?));
    assert!(opens(&registry, &granted, "work.publish").await?);

    write(
        &workspace.handle,
        "UPDATE type::record('app_user', $id) SET added = NONE",
        &manager.id,
        &workspace.owner,
    )
    .await?;
    let taken = open(&workspace.db, &token).await?;
    assert!(taken.principal().added.is_none());
    assert!(!xlarge_door::shell::may_open(
        &taken,
        &registry,
        "work.page"
    ));
    assert!(!shown(&menu(&registry, &taken).await?));
    assert!(!opens(&registry, &taken, "work.publish").await?);
    Ok(())
}

#[tokio::test]
async fn the_menu_and_the_registry_agree_while_a_delegation_holds() -> Result<()> {
    let workspace = workspace().await?;
    let registry = xlarge_door::registry()?;
    let manager = identity::get_user(&workspace.handle, "manager@example.com").await?;
    let token = token(&workspace.db, &workspace.handle, "manager@example.com").await?;

    let before = open(&workspace.db, &token).await?;
    assert!(!shown(&menu(&registry, &before).await?));
    assert!(!opens(&registry, &before, "work.publish").await?);
    assert!(!opens(&registry, &before, "platform.look").await?);

    write(
        &workspace.handle,
        "UPDATE type::record('app_user', $id) SET delegation = { owner: $owner }",
        &manager.id,
        &workspace.owner,
    )
    .await?;
    let holding = open(&workspace.db, &token).await?;
    assert_eq!(
        holding
            .principal()
            .delegation
            .as_ref()
            .map(|held| held.owner.as_str()),
        Some(workspace.owner.as_str())
    );
    assert!(
        holding
            .principal()
            .delegation
            .as_ref()
            .unwrap()
            .until
            .is_none()
    );
    assert!(xlarge_door::shell::may_open(
        &holding,
        &registry,
        "work.page"
    ));
    assert!(shown(&menu(&registry, &holding).await?));
    assert!(opens(&registry, &holding, "work.publish").await?);
    assert!(opens(&registry, &holding, "platform.look").await?);

    write(
        &workspace.handle,
        "UPDATE type::record('app_user', $id) SET delegation = NONE",
        &manager.id,
        &workspace.owner,
    )
    .await?;
    let recalled = open(&workspace.db, &token).await?;
    assert!(recalled.principal().delegation.is_none());
    assert!(!xlarge_door::shell::may_open(
        &recalled,
        &registry,
        "work.page"
    ));
    assert!(!shown(&menu(&registry, &recalled).await?));
    assert!(!opens(&registry, &recalled, "work.publish").await?);
    assert!(!opens(&registry, &recalled, "platform.look").await?);
    Ok(())
}

#[tokio::test]
async fn a_grant_does_not_open_what_an_owner_is_refused_or_a_closed_module() -> Result<()> {
    let workspace = workspace().await?;
    let registry = xlarge_door::registry()?;
    let manager = identity::get_user(&workspace.handle, "manager@example.com").await?;
    let operator = identity::get_user(&workspace.handle, "operator@example.com").await?;

    write(
        &workspace.handle,
        "UPDATE type::record('app_user', $id) SET added = ['work.publish'], delegation = { owner: $owner }",
        &manager.id,
        &workspace.owner,
    )
    .await?;
    let manager_token = token(&workspace.db, &workspace.handle, "manager@example.com").await?;
    let holding = open(&workspace.db, &manager_token).await?;
    for action in ["work.for_a_guest", "work.for_the_portal"] {
        let refused = registry
            .call(&holding, action, serde_json::json!({}))
            .await
            .expect_err(action);
        assert!(
            refused.code == "guest.only_for_a_guest"
                || refused.code == "portal.only_for_a_customer",
            "{action}: {}",
            refused.code
        );
    }

    identity::set_modules(
        &workspace.handle,
        "operator@example.com",
        Some(vec!["other".into()]),
    )
    .await?;
    write(
        &workspace.handle,
        "UPDATE type::record('app_user', $id) SET added = ['work.publish']",
        &operator.id,
        &workspace.owner,
    )
    .await?;
    let operator_token = token(&workspace.db, &workspace.handle, "operator@example.com").await?;
    let narrowed = open(&workspace.db, &operator_token).await?;
    assert!(!shown(&menu(&registry, &narrowed).await?));
    let refused = registry
        .call(&narrowed, "work.publish", serde_json::json!({}))
        .await
        .expect_err("a closed module");
    assert_eq!(refused.code, "entitlement.not_for_this_person");

    // A delegation is only stored on a manager, and a manager is not narrowed.
    let cannot = write(
        &workspace.handle,
        "UPDATE type::record('app_user', $id) SET modules = ['other']",
        &manager.id,
        &workspace.owner,
    )
    .await;
    assert_eq!(
        cannot.expect_err("a leader is not narrowed").code,
        "identity.leaders_are_not_narrowed"
    );
    Ok(())
}

fn door(workspace: &Workspace) -> Result<axum::Router> {
    Ok(xlarge_door::http::router(xlarge_door::http::Api {
        db: workspace.db.clone(),
        files: Store::in_memory(),
        registry: Desk.registry()?,
        served: xlarge_door::workspaces::Served::One(TenantId::parse("workspace")?),
        turns: xlarge_door::workspaces::Turns::default(),
        limits: xlarge_door::Limits::testing(),
        client_header: None,
    }))
}

async fn follow(door: &axum::Router, token: &str) -> axum::response::Response {
    door.clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/follow?record=slip:one&read=work.read")
                .header("authorization", format!("Bearer {token}"))
                .body(Body::empty())
                .expect("a request"),
        )
        .await
        .expect("an answer")
}

async fn post(door: &axum::Router, token: &str, action: &str) -> (u16, serde_json::Value) {
    let response = door
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/action")
                .header("content-type", "application/json")
                .header("authorization", format!("Bearer {token}"))
                .body(Body::from(
                    serde_json::json!({ "surfaceId": "", "action": action, "context": {} })
                        .to_string(),
                ))
                .expect("a request"),
        )
        .await
        .expect("an answer");
    let status = response.status().as_u16();
    let body = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .expect("a body");
    (
        status,
        serde_json::from_slice(&body).unwrap_or(serde_json::Value::Null),
    )
}

/// Whether a stream ends within `wait`, reading past whatever it still says.
async fn ends_within(
    body: &mut (
             impl futures::Stream<Item = std::result::Result<axum::body::Bytes, axum::Error>> + Unpin
         ),
    wait: std::time::Duration,
) -> bool {
    use futures::StreamExt;
    let until = tokio::time::Instant::now() + wait;
    // bounded: every turn waits on `until`, and past it the loop returns.
    loop {
        match tokio::time::timeout_at(until, body.next()).await {
            Ok(Some(_)) => continue,
            Ok(None) => return true,
            Err(_) => return false,
        }
    }
}

/// A follow open under the old list (spec 149). An empty list is the same as
/// none, so that write leaves the stream open. A permission on the list ends
/// it at the next pulse. The session stays, and the one opened again holds.
#[tokio::test]
async fn a_follower_is_let_go_when_the_added_list_changes() -> Result<()> {
    let workspace = workspace().await?;
    let door = door(&workspace)?;
    let manager = identity::get_user(&workspace.handle, "manager@example.com").await?;
    let token = token(&workspace.db, &workspace.handle, "manager@example.com").await?;

    let response = follow(&door, &token).await;
    assert_eq!(response.status().as_u16(), 200);
    let mut stream = response.into_body().into_data_stream();
    assert!(
        !ends_within(&mut stream, std::time::Duration::from_millis(300)).await,
        "the list has not changed"
    );

    write(
        &workspace.handle,
        "UPDATE type::record('app_user', $id) SET added = []",
        &manager.id,
        &workspace.owner,
    )
    .await?;
    assert!(
        !ends_within(&mut stream, std::time::Duration::from_millis(300)).await,
        "an empty list is the same as none"
    );

    write(
        &workspace.handle,
        "UPDATE type::record('app_user', $id) SET added = ['work.publish']",
        &manager.id,
        &workspace.owner,
    )
    .await?;
    assert!(
        ends_within(&mut stream, xlarge_platform::db::TEST_BUDGET).await,
        "the added list changed, so the stream ends"
    );

    let (status, body) = post(&door, &token, "shell.describe").await;
    assert_eq!(status, 200, "{body}");
    let again = follow(&door, &token).await;
    assert_eq!(again.status().as_u16(), 200);
    let mut again = again.into_body().into_data_stream();
    assert!(
        !ends_within(&mut again, std::time::Duration::from_millis(300)).await,
        "the one opened again is held to the list that was read"
    );
    Ok(())
}

/// A follow open under no delegation (spec 149). Giving one ends the stream
/// at the next pulse. The session stays, and the one opened again holds.
#[tokio::test]
async fn a_follower_is_let_go_when_the_delegation_changes() -> Result<()> {
    let workspace = workspace().await?;
    let door = door(&workspace)?;
    let manager = identity::get_user(&workspace.handle, "manager@example.com").await?;
    let token = token(&workspace.db, &workspace.handle, "manager@example.com").await?;

    let response = follow(&door, &token).await;
    assert_eq!(response.status().as_u16(), 200);
    let mut stream = response.into_body().into_data_stream();
    assert!(
        !ends_within(&mut stream, std::time::Duration::from_millis(300)).await,
        "no delegation has been given"
    );

    write(
        &workspace.handle,
        "UPDATE type::record('app_user', $id) SET delegation = { owner: $owner }",
        &manager.id,
        &workspace.owner,
    )
    .await?;
    assert!(
        ends_within(&mut stream, xlarge_platform::db::TEST_BUDGET).await,
        "the delegation changed, so the stream ends"
    );

    let (status, body) = post(&door, &token, "shell.describe").await;
    assert_eq!(status, 200, "{body}");
    let again = follow(&door, &token).await;
    assert_eq!(again.status().as_u16(), 200);
    let mut again = again.into_body().into_data_stream();
    assert!(
        !ends_within(&mut again, std::time::Duration::from_millis(300)).await,
        "the one opened again is held to the delegation that was read"
    );
    Ok(())
}

/// Put the workspace back under another name. What it may use lives in the
/// platform's database, so a takeout does not carry that grant; the restored
/// workspace is given the same one before anybody signs in.
async fn restored(workspace: &Workspace) -> Result<Handle> {
    let store = Store::in_memory();
    let takeout = tenant::export(&workspace.db, &store, "workspace").await?;
    let (record, not_granted) = xlarge_door::restore::restore_from(
        &Desk,
        &workspace.db,
        &store,
        "restored",
        "Restored",
        || Ok(std::io::Cursor::new(takeout.as_bytes())),
        "a test",
    )
    .await?;
    assert_eq!(record.state, "active");
    assert!(not_granted.is_empty(), "{not_granted:?}");
    entitlement::grant(&workspace.db, "restored", "work", None, None).await?;
    workspace.db.tenant(&TenantId::parse("restored")?).await
}

async fn signed_in(db: &Db, handle: &Handle, tenant: &str, email: &str) -> Result<Ctx> {
    let grant = identity::sign_in(handle, email, PASSWORD).await?;
    Ctx::open(db, &Store::in_memory(), tenant, &grant.token).await
}

/// A takeout of a workspace with a list, restored, has the same list on that
/// account, and the menu agrees (spec 149).
#[tokio::test]
async fn a_takeout_carries_the_added_permissions() -> Result<()> {
    let workspace = workspace().await?;
    let registry = xlarge_door::registry()?;
    let manager = identity::get_user(&workspace.handle, "manager@example.com").await?;
    write(
        &workspace.handle,
        "UPDATE type::record('app_user', $id) SET added = ['work.publish', 'work.read']",
        &manager.id,
        &workspace.owner,
    )
    .await?;

    let before = open(
        &workspace.db,
        &token(&workspace.db, &workspace.handle, "manager@example.com").await?,
    )
    .await?;
    assert!(shown(&menu(&registry, &before).await?));
    assert!(opens(&registry, &before, "work.publish").await?);
    assert!(!opens(&registry, &before, "platform.look").await?);

    let handle = restored(&workspace).await?;
    let carried = identity::get_user(&handle, "manager@example.com").await?;
    assert_eq!(carried.id, manager.id);
    assert_eq!(
        carried.added.as_deref(),
        Some(["work.publish".to_string(), "work.read".to_string()].as_slice())
    );
    assert!(carried.delegation.is_none());

    let again = signed_in(&workspace.db, &handle, "restored", "manager@example.com").await?;
    assert_eq!(again.principal().added, carried.added);
    assert!(again.principal().delegation.is_none());
    assert!(shown(&menu(&registry, &again).await?));
    assert!(opens(&registry, &again, "work.publish").await?);
    assert!(!opens(&registry, &again, "platform.look").await?);

    let operator = signed_in(&workspace.db, &handle, "restored", "operator@example.com").await?;
    assert!(!shown(&menu(&registry, &operator).await?));
    assert!(!opens(&registry, &operator, "work.publish").await?);
    Ok(())
}

/// A takeout with a delegation, restored, has the same delegation, and the
/// menu agrees (spec 149). An end that is still ahead is carried, not lapsed.
#[tokio::test]
async fn a_takeout_carries_the_delegation() -> Result<()> {
    let workspace = workspace().await?;
    let registry = xlarge_door::registry()?;
    let manager = identity::get_user(&workspace.handle, "manager@example.com").await?;
    write(
        &workspace.handle,
        "UPDATE type::record('app_user', $id) SET delegation = { owner: $owner, until: <datetime>'2027-06-01T15:00:00Z' }",
        &manager.id,
        &workspace.owner,
    )
    .await?;
    let until = identity::get_user(&workspace.handle, "manager@example.com")
        .await?
        .delegation
        .expect("given")
        .until
        .expect("an end");

    let before = open(
        &workspace.db,
        &token(&workspace.db, &workspace.handle, "manager@example.com").await?,
    )
    .await?;
    assert!(shown(&menu(&registry, &before).await?));
    assert!(opens(&registry, &before, "work.publish").await?);
    assert!(opens(&registry, &before, "platform.look").await?);

    let handle = restored(&workspace).await?;
    let owner = identity::get_user(&handle, "owner@example.com").await?;
    assert_eq!(owner.id, workspace.owner);
    let carried = identity::get_user(&handle, "manager@example.com").await?;
    let delegation = carried.delegation.expect("the delegation came back");
    assert_eq!(delegation.owner, owner.id);
    assert_eq!(delegation.until, Some(until));
    assert!(carried.added.is_none());

    let again = signed_in(&workspace.db, &handle, "restored", "manager@example.com").await?;
    assert_eq!(
        again
            .principal()
            .delegation
            .as_ref()
            .map(|held| held.owner.as_str()),
        Some(owner.id.as_str())
    );
    assert_eq!(
        again
            .principal()
            .delegation
            .as_ref()
            .and_then(|held| held.until),
        Some(until)
    );
    assert!(shown(&menu(&registry, &again).await?));
    assert!(opens(&registry, &again, "work.publish").await?);
    assert!(opens(&registry, &again, "platform.look").await?);

    let operator = signed_in(&workspace.db, &handle, "restored", "operator@example.com").await?;
    assert!(!shown(&menu(&registry, &operator).await?));
    assert!(!opens(&registry, &operator, "platform.look").await?);
    Ok(())
}
