//! A workspace's plan (spec 145), and unlimited users (spec 146).
//!
//! A workspace with no plan is unchanged. Marking the ones that have none
//! keeps every module they already use. A plan does not stop the next person
//! who could sign in, and a portal session is not one of the people counted.

use xlarge_platform::context::Ctx;
use xlarge_platform::db::{Db, TenantId};
use xlarge_platform::entitlement;
use xlarge_platform::error::Result;
use xlarge_platform::files::Store;
use xlarge_platform::identity::{self, NewUser, Role};
use xlarge_platform::plan::{self, Draft};
use xlarge_platform::registry::Registry;
use xlarge_platform::tenant::{self, NewTenant};

async fn workspace(db: &Db, key: &str) -> Result<Ctx> {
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
    Ctx::open(db, &Store::in_memory(), key, &grant.token).await
}

fn actions() -> Registry {
    let mut registry = Registry::new();
    registry
        .add(xlarge_platform::actions::definitions())
        .expect("the platform's actions");
    registry
}

#[tokio::test]
async fn a_workspace_with_no_plan_is_not_limited_and_keeps_what_it_was_granted() -> Result<()> {
    let db = Db::in_memory().await?;
    let owner = workspace(&db, "acme").await?;
    entitlement::grant(&db, "acme", "partners", Some("already".into()), None).await?;
    entitlement::grant(&db, "acme", "sales", Some("already".into()), None).await?;
    assert!(plan::of(&owner.platform().await?, "acme").await?.is_none());

    let registry = actions();
    registry
        .call(
            &owner,
            "identity.invite",
            serde_json::json!({ "email": "one@example.com" }),
        )
        .await?;
    registry
        .call(
            &owner,
            "identity.invite",
            serde_json::json!({ "email": "two@example.com" }),
        )
        .await?;
    assert_eq!(plan::seats_used(owner.handle()).await?, 3);

    let before = entitlement::live(&db, "acme").await?;
    assert_eq!(plan::grandfather_missing(&db).await?, 1);
    assert_eq!(
        plan::grandfather_missing(&db).await?,
        0,
        "a second pass writes nothing"
    );
    let plan = plan::of(&owner.platform().await?, "acme")
        .await?
        .expect("a plan");
    assert_eq!(plan.plan, "ucretsiz");
    assert!(plan.grandfathered);
    assert_eq!(entitlement::live(&db, "acme").await?, before);

    // Grandfathered: the people already here are not a limit.
    registry
        .call(
            &owner,
            "identity.invite",
            serde_json::json!({ "email": "three@example.com" }),
        )
        .await?;
    Ok(())
}

#[tokio::test]
async fn a_plan_does_not_limit_people_and_a_portal_session_is_not_one() -> Result<()> {
    let db = Db::in_memory().await?;
    let owner = workspace(&db, "acme").await?;
    plan::keep(
        &db,
        "acme",
        Draft::of("standart", Some("2027-01-01".into()), None, false),
    )
    .await?;
    let registry = actions();

    // The owner is one. A portal session is not a second. Users are unlimited.
    identity::open_portal_session(owner.handle(), "customer:1").await?;
    assert_eq!(plan::seats_used(owner.handle()).await?, 1);
    let seats = plan::seats(&owner).await?;
    assert!(!seats.limited);
    assert_eq!(seats.seats, None);
    assert!(seats.plan.is_none());

    registry
        .call(
            &owner,
            "identity.invite",
            serde_json::json!({ "email": "one@example.com" }),
        )
        .await?;
    registry
        .call(
            &owner,
            "identity.invite",
            serde_json::json!({ "email": "two@example.com" }),
        )
        .await?;
    registry
        .call(
            &owner,
            "identity.invite",
            serde_json::json!({ "email": "three@example.com" }),
        )
        .await?;
    assert_eq!(plan::seats_used(owner.handle()).await?, 4);
    let seats = plan::seats(&owner).await?;
    assert_eq!(seats.used, 4);
    assert!(!seats.limited);
    Ok(())
}
