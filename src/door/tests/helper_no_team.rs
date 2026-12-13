//! YerlyBot's bubble on a server whose company door is not set up (spec
//! 036): a self-hosted one, which Yerly Tech's support console does not read. Help is
//! there and writing to the team is not. Its own test binary, because whether
//! the bubble is on, and with the team or not, is the process's.

use xlarge_platform::context::Ctx;
use xlarge_platform::db::{Db, TenantId};
use xlarge_platform::files::Store;
use xlarge_platform::identity::{self, NewUser, Role};
use xlarge_platform::registry::Registry;
use xlarge_platform::tenant::{self, NewTenant};

#[tokio::test]
async fn without_the_company_door_nobody_writes_to_the_team() {
    xlarge_door::helper::open(xlarge_door::helper::Helper { team: false });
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
    let handle = db
        .tenant(&TenantId::parse("acme").expect("a key"))
        .await
        .expect("its database");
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
    let ctx = Ctx::open(&db, &Store::in_memory(), "acme", &grant.token)
        .await
        .expect("a context");

    assert_eq!(
        xlarge_door::helper::described(&ctx),
        Some(serde_json::json!({ "team": false }))
    );
    let mut registry = Registry::new();
    registry
        .add(xlarge_door::helper::definitions())
        .expect("the bubble's actions");
    for (action, input) in [
        ("support.threads", serde_json::json!({})),
        ("support.thread", serde_json::json!({ "id": "x" })),
        ("support.write", serde_json::json!({ "text": "Hello" })),
    ] {
        let refused = registry
            .call(&ctx, action, input)
            .await
            .expect_err("no team on this server");
        assert_eq!(refused.code, "helper.no_team", "{action}");
    }
}
