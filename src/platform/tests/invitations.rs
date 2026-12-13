//! An invitation goes out by mail from a real workspace, a handful an hour —
//! never from the demo's sandboxes, whose visitors are all owners, and not
//! past the hourly allowance (the phase-3 audit).

use xlarge_platform::context::Ctx;
use xlarge_platform::db::{Db, TenantId};
use xlarge_platform::error::Result;
use xlarge_platform::files::Store;
use xlarge_platform::identity::{self, NewUser, Role};
use xlarge_platform::registry::Registry;
use xlarge_platform::tenant;

async fn owner_of(db: &Db, key: &str) -> Result<Ctx> {
    tenant::create(
        db,
        tenant::NewTenant {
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

#[tokio::test]
async fn invitations_are_mailed_a_handful_an_hour_and_never_from_a_sandbox() -> Result<()> {
    let db = Db::in_memory().await?;
    let owner = owner_of(&db, "acme").await?;
    assert!(xlarge_platform::actions::may_mail_an_invitation(&owner).await?);

    let mut registry = Registry::new();
    registry.add(xlarge_platform::actions::definitions())?;
    for n in 0..20 {
        registry
            .call(
                &owner,
                "identity.invite",
                serde_json::json!({ "email": format!("colleague{n}@example.com") }),
            )
            .await?;
    }
    assert!(
        !xlarge_platform::actions::may_mail_an_invitation(&owner).await?,
        "a twenty-first invitation in an hour would be mailed"
    );

    let visitor = owner_of(&db, "demo_0a1b2c3d4e5f").await?;
    tenant::expire_at(
        &db,
        "demo_0a1b2c3d4e5f",
        chrono::Utc::now() + chrono::Duration::hours(24),
    )
    .await?;
    assert!(
        !xlarge_platform::actions::may_mail_an_invitation(&visitor).await?,
        "a sandbox would mail an invitation"
    );
    Ok(())
}
