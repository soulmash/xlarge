//! A product that lists no sessions keeps no device (spec 037, Yerly's ask
//! through the company, 2026-10-09): its people's sessions are used
//! from a browser that says what it is, and nothing about it is written. Its
//! own test binary, because the product is the process's.

use axum::http::{HeaderMap, HeaderValue};
use xlarge_door::{BoxFuture, NavItem, Product};
use xlarge_platform::db::{Db, TenantId};
use xlarge_platform::error::{AppError, Result};
use xlarge_platform::files::Store;
use xlarge_platform::identity::{self, NewUser, Role};
use xlarge_platform::manifest::ModuleManifest;
use xlarge_platform::registry::Registry;
use xlarge_platform::tenant::{self, NewTenant};

/// A product with no list of sessions.
struct Quiet;

impl Product for Quiet {
    fn registry(&self) -> Result<Registry> {
        let mut registry = Registry::new();
        registry.add(xlarge_platform::actions::definitions())?;
        Ok(registry)
    }
    fn manifests(&self) -> Result<Vec<ModuleManifest>> {
        Ok(vec![])
    }
    fn surfaces(&self) -> Vec<(&'static str, &'static str)> {
        vec![]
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
        &[]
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

#[tokio::test]
async fn a_product_that_lists_no_sessions_writes_no_device() {
    xlarge_door::install(Quiet);
    let db = Db::in_memory().await.expect("a database");
    tenant::create(
        &db,
        NewTenant {
            key: "acme".into(),
            name: "Acme".into(),
            timezone: None,
            base_currency: None,
            state: None,
        },
    )
    .await
    .expect("a workspace");
    let tenant = TenantId::parse("acme").expect("a key");
    let handle = db.tenant(&tenant).await.expect("its database");
    identity::migrate(&handle).await.expect("its people");
    identity::create_user(
        &handle,
        NewUser {
            email: "owner@example.com".into(),
            name: "Owner".into(),
            role: Role::Owner,
            password: Some("a long enough password".into()),
        },
    )
    .await
    .expect("an owner");
    let grant = identity::sign_in(&handle, "owner@example.com", "a long enough password")
        .await
        .expect("signed in");
    let api = xlarge_door::http::Api {
        db: db.clone(),
        files: Store::in_memory(),
        registry: Quiet.registry().expect("a registry"),
        served: xlarge_door::workspaces::Served::One(tenant.clone()),
        turns: xlarge_door::workspaces::Turns::default(),
        limits: xlarge_door::Limits::default(),
        client_header: None,
    };
    let mut headers = HeaderMap::new();
    headers.insert(
        "authorization",
        HeaderValue::from_str(&format!("Bearer {}", grant.token)).expect("a header"),
    );
    headers.insert(
        "user-agent",
        HeaderValue::from_static(
            "Mozilla/5.0 (iPhone; CPU iPhone OS 18_0 like Mac OS X) AppleWebKit/605.1.15 \
             (KHTML, like Gecko) Version/18.0 Mobile/15E148 Safari/604.1 marker-quiet",
        ),
    );
    for _ in 0..2 {
        assert!(
            xlarge_door::http::context_of(&api, &headers).await.is_ok(),
            "the session opens"
        );
    }
    let mut found = handle
        .conn()
        .query("SELECT VALUE device FROM session WHERE kind = 'person'")
        .await
        .expect("the sessions");
    let devices: Vec<Option<String>> = found.take(0).expect("devices");
    assert!(!devices.is_empty(), "the test found the session");
    assert!(
        devices.iter().all(Option::is_none),
        "no device was written: {devices:?}"
    );
}
