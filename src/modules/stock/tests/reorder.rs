//! Min and max (gap list C, task 11). Below the minimum the report proposes
//! enough to reach the maximum.

use rust_decimal::Decimal;
use xlarge_module_products::model::NewRecord;
use xlarge_module_stock::reorder::{self, NewRule};
use xlarge_module_stock::routes;
use xlarge_platform::clock::Clock;
use xlarge_platform::context::Ctx;
use xlarge_platform::db::{Db, Handle, TenantId};
use xlarge_platform::error::Result;
use xlarge_platform::files::Store;
use xlarge_platform::identity::{self, NewUser, Role};
use xlarge_platform::tenant;

fn d(text: &str) -> Decimal {
    Decimal::from_str_exact(text).expect("a number")
}

async fn world() -> Result<(Db, Handle, String)> {
    let db = Db::in_memory()
        .await?
        .with_clock(Clock::fixed("2026-10-02T09:00:00Z").expect("an instant"));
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
    xlarge_module_uom::migrate(&handle).await?;
    xlarge_module_uom::actions::seed(&handle).await?;
    xlarge_module_tax::migrate(&handle).await?;
    xlarge_module_tax::actions::seed(&handle).await?;
    xlarge_module_currency::migrate(&handle).await?;
    xlarge_module_currency::actions::seed(&handle).await?;
    xlarge_module_products::migrate(&handle).await?;
    xlarge_module_sales::migrate(&handle).await?;
    xlarge_module_sales::extend(&handle).await?;
    xlarge_module_stock::migrate(&handle).await?;
    xlarge_module_stock::extend(&handle).await?;
    xlarge_module_stock::actions::seed(&handle).await?;
    let keeper = identity::create_user(
        &handle,
        NewUser {
            email: "keeper@example.com".into(),
            name: "Keeper".into(),
            role: Role::Manager,
            password: Some("a long enough password".into()),
        },
    )
    .await?;
    for module in ["sales", "stock"] {
        xlarge_platform::entitlement::grant(&db, "acme", module, None, None).await?;
    }
    let grant = identity::sign_in(&handle, "keeper@example.com", "a long enough password").await?;
    let _ctx = Ctx::open(&db, &Store::in_memory(), "acme", &grant.token).await?;
    xlarge_module_products::actions::create(
        &handle,
        NewRecord {
            sku: "ACID".into(),
            name: "Sulphuric acid".into(),
            barcode: None,
            customs_code: None,
            unit: "KG".into(),
            kind: Some("stocked".into()),
        },
    )
    .await?;
    Ok((db, handle, keeper.id))
}

#[tokio::test]
async fn below_the_minimum_the_report_proposes_the_maximum() -> Result<()> {
    let (_db, handle, keeper) = world().await?;
    routes::receive_in(&handle, &keeper, "ACID", d("2"), "2026-10-02").await?;
    reorder::set_rule(
        &handle,
        NewRule {
            sku: "ACID".into(),
            min_qty: d("5"),
            max_qty: d("10"),
        },
    )
    .await?;
    let rows = reorder::report(&handle).await?;
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].sku, "ACID");
    assert_eq!(rows[0].on_hand, d("2"));
    assert_eq!(rows[0].suggested, d("8"));
    routes::receive_in(&handle, &keeper, "ACID", d("4"), "2026-10-02").await?;
    assert!(reorder::report(&handle).await?.is_empty());
    Ok(())
}
