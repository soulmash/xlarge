//! A signed-in request through the door is answered in the person's own
//! language, then the workspace's, then the device's, then English (spec 210,
//! Design 3). The product's one action answers the language its context was
//! given, which is what every module that writes words reads.
//!
//! A binary of its own, because a process serves one product.

use axum::body::Body;
use axum::http::Request;
use tower::ServiceExt;
use xlarge_door::{BoxFuture, NavItem, Product};
use xlarge_platform::context::Ctx;
use xlarge_platform::db::{Db, TenantId};
use xlarge_platform::entitlement;
use xlarge_platform::error::{AppError, Result};
use xlarge_platform::files::Store;
use xlarge_platform::identity::{self, NewUser, Role};
use xlarge_platform::manifest::ModuleManifest;
use xlarge_platform::registry::{ActionDef, ActionKind, Registry};
use xlarge_platform::tenant::{self, NewTenant};

const PASSWORD: &str = "a long enough password";

const MANIFEST: &str = r#"
key = "work"
name = "Work"
group = "work"
edition = "community"
schema_version = 1
"#;

struct Desk;

fn words(ctx: Ctx, _input: serde_json::Value) -> xlarge_platform::registry::ActionResult {
    Box::pin(async move { Ok(serde_json::json!({ "spokenIn": ctx.language() })) })
}

impl Product for Desk {
    fn registry(&self) -> Result<Registry> {
        let mut registry = Registry::new();
        registry.add(xlarge_door::shell::definitions())?;
        registry.add([ActionDef {
            name: "work.words",
            permission: "work.read",
            kind: ActionKind::Read,
            confirm: false,
            script_safe: false,
            summary: "The language this request was answered in",
            personal: &[],
            handler: words,
        }])?;
        Ok(registry)
    }
    fn manifests(&self) -> Result<Vec<ModuleManifest>> {
        Ok(vec![ModuleManifest::parse(MANIFEST)?])
    }
    fn surfaces(&self) -> Vec<(&'static str, &'static str)> {
        Vec::new()
    }
    fn surface(&self, name: &str) -> Result<&'static str> {
        Err(AppError::not_found("surface.unknown").with("surface", name))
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

/// The first `spokenIn` anywhere in the door's answer.
fn spoken_in(answer: &serde_json::Value) -> Option<String> {
    match answer {
        serde_json::Value::Object(map) => map
            .get("spokenIn")
            .and_then(|value| value.as_str().map(str::to_string))
            .or_else(|| map.values().find_map(spoken_in)),
        serde_json::Value::Array(items) => items.iter().find_map(spoken_in),
        _ => None,
    }
}

async fn asked(
    door: &axum::Router,
    token: &str,
    x_xl_language: Option<&str>,
    accept: Option<&str>,
) -> String {
    let mut request = Request::builder()
        .method("POST")
        .uri("/api/v1/action")
        .header("content-type", "application/json")
        .header("authorization", format!("Bearer {token}"));
    if let Some(tag) = x_xl_language {
        request = request.header("x-xl-language", tag);
    }
    if let Some(tags) = accept {
        request = request.header("accept-language", tags);
    }
    let response = door
        .clone()
        .oneshot(
            request
                .body(Body::from(
                    serde_json::json!({ "surfaceId": "", "action": "work.words", "context": {} })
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
    let answer: serde_json::Value = serde_json::from_slice(&body).unwrap_or_default();
    assert_eq!(status, 200, "{answer}");
    spoken_in(&answer).unwrap_or_else(|| panic!("no language in {answer}"))
}

#[tokio::test]
async fn a_signed_in_request_is_answered_person_then_workspace_then_device_then_english()
-> Result<()> {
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
    for (email, role) in [
        ("owner@example.com", Role::Owner),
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
    let owner = identity::sign_in(&handle, "owner@example.com", PASSWORD)
        .await?
        .token;
    let staff = identity::sign_in(&handle, "staff@example.com", PASSWORD)
        .await?
        .token;
    let door = xlarge_door::http::router(xlarge_door::http::Api {
        db: db.clone(),
        files: Store::in_memory(),
        registry: Desk.registry()?,
        served: xlarge_door::workspaces::Served::One(TenantId::parse("workspace")?),
        turns: xlarge_door::workspaces::Turns::default(),
        limits: xlarge_door::Limits::testing(),
        client_header: None,
    });

    // Nothing chosen: the device, x-xl-language first, then English.
    assert_eq!(asked(&door, &staff, Some("de"), Some("tr")).await, "de");
    assert_eq!(
        asked(&door, &staff, None, Some("tr-TR,tr;q=0.9")).await,
        "tr"
    );
    assert_eq!(asked(&door, &staff, None, None).await, "en");

    // The owner chooses the workspace's: it comes before the device.
    let owner_ctx = Ctx::open(&db, &Store::in_memory(), "workspace", &owner).await?;
    xlarge_platform::language::set_workspace(&owner_ctx, Some("tr")).await?;
    assert_eq!(asked(&door, &staff, Some("de"), Some("de")).await, "tr");

    // The person chooses their own: it comes before both.
    let staff_ctx = Ctx::open(&db, &Store::in_memory(), "workspace", &staff).await?;
    xlarge_platform::language::set_own(&staff_ctx, Some("de")).await?;
    assert_eq!(asked(&door, &staff, Some("en"), Some("tr")).await, "de");
    // Another person's choice is not the owner's.
    assert_eq!(asked(&door, &owner, Some("en"), None).await, "tr");

    // Cleared, each in turn: the workspace's again, then the device's.
    xlarge_platform::language::set_own(&staff_ctx, None).await?;
    assert_eq!(asked(&door, &staff, Some("en"), None).await, "tr");
    xlarge_platform::language::set_workspace(&owner_ctx, None).await?;
    assert_eq!(asked(&door, &staff, Some("en"), Some("tr")).await, "en");
    Ok(())
}
