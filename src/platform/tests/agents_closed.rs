//! A server started with cloud providers closed (spec 033): the hosted
//! service until its privacy page and agreement say what happens then. No
//! cloud model can be registered; a local one still can.

use std::sync::Arc;

use xlarge_platform::agents::{self, LocalModel, Settings, Shape};
use xlarge_platform::context::Ctx;
use xlarge_platform::db::{Db, TenantId};
use xlarge_platform::error::Result;
use xlarge_platform::files::Store;
use xlarge_platform::identity::{self, NewUser, Role};
use xlarge_platform::registry::Registry;
use xlarge_platform::second_step::Key;
use xlarge_platform::tenant::{self, NewTenant};

#[tokio::test]
async fn on_a_server_with_cloud_models_closed_none_is_registered() -> Result<()> {
    agents::configure(Settings {
        sealing: Some(Arc::new(Key::generate())),
        cloud_closed: true,
        local: vec![LocalModel {
            name: "in-the-building".into(),
            base_url: "http://ollama:11434/v1".into(),
            shape: Shape::Openai,
        }],
        company: None,
    });
    let db = Db::in_memory().await?;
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
    .await?;
    let handle = db.tenant(&TenantId::parse("acme")?).await?;
    identity::migrate(&handle).await?;
    identity::create_user(
        &handle,
        NewUser {
            email: "owner@example.com".into(),
            name: "Owner".into(),
            role: Role::Owner,
            password: Some("a long enough password".into()),
        },
    )
    .await?;
    let grant = identity::sign_in(&handle, "owner@example.com", "a long enough password").await?;
    let owner = Ctx::open(&db, &Store::in_memory(), "acme", &grant.token).await?;
    let mut registry = Registry::new();
    registry.add(agents::definitions())?;

    let shown = registry
        .call(&owner, "agents.model", serde_json::json!({}))
        .await?;
    assert_eq!(shown["cloudClosed"], true);
    let refused = registry
        .call(
            &owner,
            "agents.set_model",
            serde_json::json!({ "place": "cloud", "shape": "anthropic", "model": "a-model", "apiKey": format!("sk-test-{}", xlarge_platform::ids::new_id()) }),
        )
        .await
        .expect_err("closed");
    assert_eq!(refused.code, "agents.cloud_closed");
    let shown = registry
        .call(
            &owner,
            "agents.set_model",
            serde_json::json!({ "place": "local", "endpoint": "in-the-building", "model": "qwen" }),
        )
        .await?;
    assert_eq!(shown["model"]["place"], "local");
    // A local model is still reached.
    assert!(agents::provider_for(owner.handle()).await.is_ok());

    // A cloud model registered before the server was closed — a restore, or
    // a setting changed — is not called.
    owner
        .handle()
        .conn()
        .query("UPDATE type::record('agent_model', 'the') SET place = 'cloud', endpoint = 'https://api.anthropic.com', shape = 'anthropic'")
        .await
        .map_err(xlarge_platform::error::AppError::from)?
        .check()
        .map_err(xlarge_platform::error::AppError::from)?;
    let refused = agents::provider_for(owner.handle())
        .await
        .err()
        .expect("not called");
    assert_eq!(refused.code, "agents.cloud_closed");
    Ok(())
}
