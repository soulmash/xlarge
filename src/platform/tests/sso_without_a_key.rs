//! A server with no sealing key offers no single sign-on (spec 074), as it
//! keeps no second step: the owner is told why, and nothing is offered at the
//! door. A process of its own, because the key is said once per process.

use xlarge_platform::context::Ctx;
use xlarge_platform::db::{Db, TenantId};
use xlarge_platform::error::Result;
use xlarge_platform::files::Store;
use xlarge_platform::identity::{self, NewUser, Role};
use xlarge_platform::registry::Registry;
use xlarge_platform::second_step;
use xlarge_platform::sso;
use xlarge_platform::tenant::{self, NewTenant};

#[tokio::test]
async fn a_server_with_no_sealing_key_offers_no_single_sign_on() -> Result<()> {
    second_step::serve(second_step::Served {
        key: || None,
        everybody: || false,
        issuer: || "XL".to_string(),
    });
    sso::serve(sso::Served {
        returns_to: |tenant| Some(format!("https://{}.lab.example", tenant.as_str())),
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
    let tenant = TenantId::parse("acme")?;
    let handle = db.tenant(&tenant).await?;
    identity::migrate(&handle).await?;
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
    registry.add(sso::definitions())?;

    let shown = registry
        .call(&owner, "identity.single_sign_on", serde_json::json!({}))
        .await?;
    assert_eq!(shown["canKeepASecret"], false);
    let refused = registry
        .call(
            &owner,
            "identity.connect_single_sign_on",
            serde_json::json!({
                "issuer": "https://idp.example", "clientId": "xl", "clientSecret": "s",
                "name": "Acme", "domains": "acme.com",
            }),
        )
        .await
        .expect_err("no key to seal with");
    assert_eq!(refused.code, "identity.sso_no_key");
    assert!(sso::offered(&handle, &tenant).await?.is_none());
    Ok(())
}
