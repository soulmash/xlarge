//! Buying credits through the payment engine (spec 192, the `iap` row): a
//! package has one price in whole kuruş, a done payment fills the wallet once,
//! and a package nobody names is refused.

use xlarge_module_payment::credits::{self, Buy};
use xlarge_platform::clock::Clock;
use xlarge_platform::context::Ctx;
use xlarge_platform::db::{Db, Handle, TenantId};
use xlarge_platform::error::Result;
use xlarge_platform::files::Store;
use xlarge_platform::identity::{self, NewUser, Role};
use xlarge_platform::tenant;

async fn ready() -> Result<(Handle, Ctx)> {
    let db = Db::in_memory()
        .await?
        .with_clock(Clock::fixed("2026-11-17T09:00:00Z").expect("an instant"));
    tenant::create(
        &db,
        tenant::NewTenant {
            key: "acme".into(),
            name: "Acme".into(),
            timezone: Some("UTC".into()),
            base_currency: Some("TRY".into()),
            state: None,
        },
    )
    .await?;
    let handle = db.tenant(&TenantId::parse("acme")?).await?;
    identity::migrate(&handle).await?;
    xlarge_platform::plan::keep(
        &db,
        "acme",
        xlarge_platform::plan::Draft {
            plan: "standart".into(),
            paid_until: None,
            kept_app: None,
            grandfathered: false,
            trial_started: Some("2026-01-01".into()),
            trial_ends: Some("2099-01-01".into()),
            language: Some("en".into()),
            readonly_until: None,
            warned_23: false,
            warned_28: false,
        },
    )
    .await?;
    xlarge_module_partners::migrate(&handle).await?;
    xlarge_module_payment::migrate(&handle).await?;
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
    let ctx = Ctx::open(&db, &Store::in_memory(), "acme", &grant.token).await?;
    Ok((handle, ctx))
}

async fn demo_on(handle: &Handle) -> Result<()> {
    handle
        .conn()
        .query(
            "CREATE type::record('payment_provider', 'demo') SET kind = 'demo',
                 enabled = true, live = false;",
        )
        .await
        .map_err(xlarge_platform::AppError::from)?
        .check()
        .map_err(xlarge_platform::AppError::from)?;
    Ok(())
}

#[test]
fn a_package_is_paid_once_and_the_wallet_is_filled_once() -> Result<()> {
    // Demo collects at once and reads the process-wide answer queue.
    let _hold = crate::pay::hold_demo_script();
    xlarge_module_payment::engine::clear_script();
    let ran = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("a runtime")
        .block_on(package_paid_once());
    xlarge_module_payment::engine::clear_script();
    ran
}

async fn package_paid_once() -> Result<()> {
    let (handle, ctx) = ready().await?;
    demo_on(&handle).await?;
    let bought = credits::buy(
        &ctx,
        Buy {
            credits: 100,
            provider: "demo".into(),
        },
    )
    .await?;
    assert_eq!(bought.state, "done");
    assert_eq!(bought.purchase.state, "paid");
    assert_eq!(
        xlarge_module_partners::credits::wallet(&handle).await?.left,
        100
    );
    // The package is fixed; a second action on the same purchase adds nothing.
    xlarge_module_partners::credits::settle_purchase(&handle, &bought.purchase.id).await?;
    assert_eq!(
        xlarge_module_partners::credits::wallet(&handle).await?.left,
        100
    );
    let shown = credits::shown(&ctx).await?;
    assert_eq!(shown.left, 100);
    assert_eq!(shown.purchases.len(), 1);
    assert!(!shown.entries.is_empty());
    Ok(())
}

#[tokio::test]
async fn a_package_nobody_names_is_refused() -> Result<()> {
    let (handle, ctx) = ready().await?;
    demo_on(&handle).await?;
    assert_eq!(
        credits::buy(
            &ctx,
            Buy {
                credits: 7,
                provider: "demo".into(),
            },
        )
        .await
        .expect_err("no package")
        .code,
        "payment.credit_package"
    );
    assert_eq!(
        xlarge_module_partners::credits::wallet(&handle).await?.left,
        0
    );
    Ok(())
}
