//! A partner opts in to the daily job, and starts off (spec 196).

use xlarge_platform::context::Ctx;
use xlarge_platform::db::{Db, TenantId};
use xlarge_platform::error::Result;
use xlarge_platform::files::Store;
use xlarge_platform::identity::{self, NewUser, Role};
use xlarge_platform::tenant;

#[tokio::test]
async fn a_partner_starts_off_and_can_opt_in() -> Result<()> {
    let db = Db::in_memory().await?;
    tenant::create(
        &db,
        tenant::NewTenant {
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
    xlarge_module_partners::migrate(&handle).await?;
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
    let _ctx = Ctx::open(&db, &Store::in_memory(), "acme", &grant.token).await?;
    let made = xlarge_module_partners::actions::create(
        &handle,
        serde_json::from_value(serde_json::json!({
            "name": "Deniz Su", "kind": "customer",
        }))
        .expect("a partner"),
    )
    .await?;
    assert!(!made.auto_post);
    let on = xlarge_module_partners::actions::set_auto_post(&handle, &made.id, made.version, true)
        .await?;
    assert!(on.auto_post);
    assert!(xlarge_module_partners::published::auto_post(&handle, &made.id).await?);
    let off =
        xlarge_module_partners::actions::set_auto_post(&handle, &on.id, on.version, false).await?;
    assert!(!off.auto_post);
    Ok(())
}
