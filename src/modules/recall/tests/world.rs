//! A workspace with stock, purchase, sales and manufacturing, and no vertical
//! that tests lots: what both of this crate's test binaries stand on. Each
//! binary uses part of it.
#![allow(dead_code)]

use serde_json::json;
use xlarge_module_recall::actions;
use xlarge_platform::clock::Clock;
use xlarge_platform::context::Ctx;
use xlarge_platform::db::{Db, Handle, TenantId};
use xlarge_platform::error::Result;
use xlarge_platform::files::Store;
use xlarge_platform::identity::{self, NewUser, Role};
use xlarge_platform::tenant;

const PASSWORD: &str = "a long enough password";
pub const OPENED: &str = "2026-10-22T12:00:00Z";

pub struct World {
    pub db: Db,
    pub handle: Handle,
    pub store: Store,
    /// A batch of paint, `B-7`.
    pub lot: String,
    pub lot_code: String,
    /// A reference standard's lot, `STD-1`.
    pub standard: String,
    pub manager: Ctx,
}

pub async fn signed_in(db: &Db, store: &Store, email: &str) -> Result<Ctx> {
    let grant = identity::sign_in(
        &db.tenant(&TenantId::parse("acme")?).await?,
        email,
        PASSWORD,
    )
    .await?;
    Ctx::open(db, store, "acme", &grant.token).await
}

pub async fn call(ctx: &Ctx, name: &str, input: serde_json::Value) -> Result<serde_json::Value> {
    let action = actions::definitions()
        .into_iter()
        .find(|action| action.name == name)
        .expect(name);
    (action.handler)(ctx.clone(), input).await
}

/// A customer with an address to be told at.
pub async fn customer(handle: &Handle, name: &str, email: &str) -> Result<String> {
    let made = xlarge_module_partners::actions::create(
        handle,
        serde_json::from_value(json!({ "name": name, "kind": "customer", "email": email }))
            .expect("a customer"),
    )
    .await?;
    Ok(made.id)
}

pub async fn world() -> Result<World> {
    let db = Db::in_memory()
        .await?
        .with_clock(Clock::fixed(OPENED).expect("a clock"));
    tenant::create(
        &db,
        tenant::NewTenant {
            key: "acme".into(),
            name: "acme".into(),
            timezone: Some("UTC".into()),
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
    xlarge_module_products::migrate(&handle).await?;
    xlarge_module_stock::migrate(&handle).await?;
    xlarge_module_stock::extend(&handle).await?;
    xlarge_module_stock::actions::seed_locations(&handle).await?;
    xlarge_module_sales::migrate(&handle).await?;
    xlarge_module_purchase::migrate(&handle).await?;
    xlarge_module_manufacturing::migrate(&handle).await?;
    xlarge_module_recall::migrate(&handle).await?;
    xlarge_module_recall::seed(&handle).await?;

    for sku in ["PAINT-1", "STD-1"] {
        xlarge_module_products::actions::create(
            &handle,
            serde_json::from_value(json!({ "sku": sku, "name": sku, "unit": "KG" }))
                .expect("a product"),
        )
        .await?;
        xlarge_module_stock::actions::keep_in_batches(
            &handle,
            serde_json::from_value(json!({ "sku": sku, "batches": true })).expect("batches"),
        )
        .await?;
    }
    let lot = xlarge_module_stock::actions::find_or_create_lot(
        &handle,
        serde_json::from_value(json!({ "sku": "PAINT-1", "code": "B-7" })).expect("a batch"),
    )
    .await?;
    let standard = xlarge_module_stock::actions::find_or_create_lot(
        &handle,
        serde_json::from_value(
            json!({ "sku": "STD-1", "code": "STD-1", "expiresOn": "2099-12-31" }),
        )
        .expect("a standard"),
    )
    .await?;

    let store = Store::in_memory();
    identity::create_user(
        &handle,
        NewUser {
            email: "manager@example.com".into(),
            name: "Somebody".into(),
            role: Role::Manager,
            password: Some(PASSWORD.into()),
        },
    )
    .await?;
    let manager = signed_in(&db, &store, "manager@example.com").await?;
    Ok(World {
        db,
        handle,
        store,
        lot: lot.id,
        lot_code: lot.code,
        standard: standard.id,
        manager,
    })
}
