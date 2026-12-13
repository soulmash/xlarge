//! A server with no sealing key offers no WhatsApp connection (spec 175), as
//! it offers no single sign-on. A process of its own, because the key is
//! said once per process.

use xlarge_module_crm::whatsapp;
use xlarge_platform::context::Ctx;
use xlarge_platform::db::{Db, TenantId};
use xlarge_platform::error::Result;
use xlarge_platform::files::Store;
use xlarge_platform::identity::{self, NewUser, Role};
use xlarge_platform::registry::Registry;
use xlarge_platform::second_step;
use xlarge_platform::tenant::{self, NewTenant};

#[tokio::test]
async fn a_server_with_no_sealing_key_offers_no_whatsapp_connection() -> Result<()> {
    second_step::serve(second_step::Served {
        key: || None,
        everybody: || false,
        issuer: || "XL".to_string(),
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
    xlarge_platform::entitlement::grant(&db, "acme", "crm", Some("for a test".into()), None)
        .await?;
    xlarge_module_partners::migrate(&handle).await?;
    xlarge_module_crm::migrate(&handle).await?;
    identity::create_user(
        &handle,
        NewUser {
            email: "owner@acme.com".into(),
            name: "Owner".into(),
            role: Role::Owner,
            password: Some("a long enough password".into()),
        },
    )
    .await?;
    let grant = identity::sign_in(&handle, "owner@acme.com", "a long enough password").await?;
    let owner = Ctx::open(&db, &Store::in_memory(), "acme", &grant.token).await?;
    let mut registry = Registry::new();
    registry.add(xlarge_module_crm::actions::definitions())?;

    let shown = registry
        .call(&owner, "crm.whatsapp", serde_json::json!({}))
        .await?;
    assert_eq!(shown["canKeepASecret"], false);
    assert_eq!(shown["open"], false);
    assert!(whatsapp::connection(&handle).await?.is_none());
    let refused = registry
        .call(
            &owner,
            "crm.set_whatsapp",
            serde_json::json!({
                "open": true,
                "publicUrl": "https://acme.example",
                "phoneNumberId": "123456789012345",
                "accessToken": "token",
                "appSecret": "secret",
                "verifyToken": "verify",
            }),
        )
        .await
        .expect_err("no key to seal with");
    assert_eq!(refused.code, "crm.whatsapp_no_key");
    assert!(whatsapp::connection(&handle).await?.is_none());
    Ok(())
}
