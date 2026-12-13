//! YerlyBot's bubble on a server that did not turn it on (spec 036): Yerly's,
//! whose merchants use this client at plus.yerly.app. Its own test binary,
//! because whether the bubble is on is the process's, and every other test
//! that wants it turns it on.

use xlarge_platform::context::Ctx;
use xlarge_platform::db::{Db, TenantId};
use xlarge_platform::files::Store;
use xlarge_platform::identity::{self, NewUser, Role};
use xlarge_platform::registry::Registry;
use xlarge_platform::tenant::{self, NewTenant};

#[tokio::test]
async fn with_the_bubble_off_nobody_is_answered_and_the_shell_offers_none() {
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

    assert!(xlarge_door::helper::opened().is_none());
    assert!(xlarge_door::helper::described(&ctx).is_none());
    let mut registry = Registry::new();
    registry
        .add(xlarge_door::helper::definitions())
        .expect("the bubble's actions");
    // Every request the bubble sends. The console's reply is not one of them.
    for (action, input) in [
        (
            "help.home",
            serde_json::json!({ "screen": "shell.dashboard" }),
        ),
        ("help.search", serde_json::json!({ "query": "fatura" })),
        (
            "help.article",
            serde_json::json!({ "id": "platform.start" }),
        ),
        ("help.ask", serde_json::json!({ "query": "fatura" })),
        ("support.threads", serde_json::json!({})),
        ("support.thread", serde_json::json!({ "id": "x" })),
        ("support.write", serde_json::json!({ "text": "Hello" })),
    ] {
        let refused = registry
            .call(&ctx, action, input)
            .await
            .expect_err("the bubble is off");
        assert_eq!(refused.code, "helper.closed", "{action}");
    }
}
