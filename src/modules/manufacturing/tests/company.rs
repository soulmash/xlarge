//! Manufacturing configuration and orders stay inside their company (spec 199).

use rust_decimal::Decimal;
use serde_json::json;
use xlarge_module_manufacturing::making;
use xlarge_module_manufacturing::model::{At, Completing, NewOrder, OrderFilter};
use xlarge_module_stock::warehouses::{self, NewWarehouse};
use xlarge_platform::context::Ctx;
use xlarge_platform::db::{Db, Handle, TenantId};
use xlarge_platform::error::{AppError, Result};
use xlarge_platform::files::Store;
use xlarge_platform::identity::{self, NewUser, Role};
use xlarge_platform::page::Page;
use xlarge_platform::tenant;

struct World {
    _db: Db,
    handle: Handle,
    a: Ctx,
    b: Ctx,
    multi: Ctx,
}

struct Filled {
    centre: String,
    bill: String,
    order: String,
}

async fn open_again(db: &Db, handle: &Handle, email: &str) -> Result<Ctx> {
    let grant = identity::sign_in(handle, email, "a long enough password").await?;
    Ctx::open(db, &Store::in_memory(), "acme", &grant.token).await
}

async fn person(db: &Db, handle: &Handle, email: &str) -> Result<Ctx> {
    identity::create_user(
        handle,
        NewUser {
            email: email.into(),
            name: email.into(),
            role: Role::Owner,
            password: Some("a long enough password".into()),
        },
    )
    .await?;
    open_again(db, handle, email).await
}

async fn ready() -> Result<World> {
    let db = Db::in_memory().await?;
    tenant::create(
        &db,
        tenant::NewTenant {
            key: "acme".into(),
            name: "Acme".into(),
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
    xlarge_module_stock::actions::seed(&handle).await?;
    xlarge_module_manufacturing::migrate(&handle).await?;
    xlarge_module_products::actions::create(
        &handle,
        serde_json::from_value(json!({ "sku": "WIDGET", "name": "Widget", "unit": "PCS" }))
            .expect("a product"),
    )
    .await?;
    let owner = person(&db, &handle, "owner@example.com").await?;
    let owner_id = owner.principal().user.clone();
    let session = owner.principal().session.clone().expect("a session");
    identity::add_company(
        &handle,
        Some(&session),
        &owner_id,
        &["the".to_string()],
        Some("the"),
        "south",
        "South",
    )
    .await?;
    identity::set_current_company(&handle, &session, &owner_id, "the").await?;
    let multi = open_again(&db, &handle, "owner@example.com").await?;
    let a = person(&db, &handle, "a@example.com").await?;
    let b = person(&db, &handle, "b@example.com").await?;
    identity::add_company_member(&handle, "the", &a.principal().user).await?;
    identity::add_company_member(&handle, "south", &b.principal().user).await?;
    let b = open_again(&db, &handle, "b@example.com").await?;
    warehouses::add_warehouse(
        b.handle(),
        NewWarehouse {
            code: "SOUTH".into(),
            name: "South depot".into(),
            address: None,
            receipt_steps: None,
            delivery_steps: None,
            quality_on_receipt: None,
        },
    )
    .await?;
    let a = open_again(&db, &handle, "a@example.com").await?;
    Ok(World {
        _db: db,
        handle,
        a,
        b,
        multi,
    })
}

async fn fill(ctx: &Ctx, code: &str) -> Result<Filled> {
    let centre = making::add_centre(
        ctx.handle(),
        serde_json::from_value(
            json!({ "code": code, "name": format!("Centre {code}"), "rate": "10" }),
        )
        .expect("a centre"),
    )
    .await?;
    let bill = making::add_bill(
        ctx.handle(),
        serde_json::from_value(json!({ "product": "WIDGET", "name": format!("Bill {code}") }))
            .expect("a bill"),
    )
    .await?;
    let order = making::make(
        ctx,
        NewOrder {
            bill: bill.id.clone(),
            qty: Decimal::ONE,
            planned_on: None,
            shelf: None,
            note: None,
        },
    )
    .await?;
    Ok(Filled {
        centre: centre.id,
        bill: bill.id,
        order: order.id,
    })
}

#[tokio::test]
async fn shelves_bills_centres_and_orders_stop_at_the_company_wall() -> Result<()> {
    let world = ready().await?;
    let a = fill(&world.a, "SAME").await?;
    let b = fill(&world.b, "SAME").await?;
    assert_eq!(
        making::order_row(world.a.handle(), &a.order).await?.company,
        "the"
    );
    assert_eq!(
        making::order_row(world.b.handle(), &b.order).await?.company,
        "south"
    );
    assert_eq!(
        making::order_row(world.a.handle(), &a.order).await?.code,
        making::order_row(world.b.handle(), &b.order).await?.code
    );
    assert_eq!(
        making::orders(
            world.a.handle(),
            Page::default(),
            OrderFilter { state: None }
        )
        .await?
        .rows
        .len(),
        1
    );
    assert!(making::order_row(world.a.handle(), &b.order).await.is_err());
    assert!(making::bill_row(world.a.handle(), &b.bill).await.is_err());
    assert!(making::centre(world.a.handle(), &b.centre).await.is_err());
    assert!(
        making::confirm(
            &world.a,
            At {
                id: b.order.clone(),
                version: 1
            }
        )
        .await
        .is_err()
    );
    assert!(
        making::complete(
            &world.a,
            Completing {
                id: b.order.clone(),
                version: 1,
                scrap: None,
                operator: None,
                team: None,
                lot: None,
                expires_on: None,
                picks: None,
            },
        )
        .await
        .is_err()
    );
    assert!(
        making::unbuild(
            &world.a,
            At {
                id: b.order.clone(),
                version: 1
            }
        )
        .await
        .is_err()
    );
    assert!(
        making::make(
            &world.a,
            NewOrder {
                bill: b.bill.clone(),
                qty: Decimal::ONE,
                planned_on: None,
                shelf: Some("SOUTH-STOCK".into()),
                note: None
            },
        )
        .await
        .is_err()
    );
    assert_eq!(
        making::order_row(world.multi.handle(), &b.order)
            .await?
            .company,
        "south"
    );

    let reading = world.a.handle().company_read();
    reading
        .conn()
        .query("UPDATE type::record('mfg_order', $id) SET note = 'Raw', version = version + 1")
        .bind(("id", b.order.clone()))
        .await
        .map_err(AppError::from)?
        .check()
        .map_err(AppError::from)?;
    let raw = reading
        .conn()
        .query("CREATE mfg_order SET company = company:south, code = 'RAW', bill = type::record('mfg_bill', $bill), product = type::record('product', $product), sku = 'WIDGET', qty = 1dec, shelf = 'SOUTH-STOCK', state = 'draft'")
        .bind(("bill", b.bill.clone()))
        .bind(("product", "WIDGET"))
        .await
        .map_err(AppError::from)
        .and_then(|response| response.check().map_err(AppError::from));
    match raw {
        Ok(mut response) => {
            let created: Vec<serde_json::Value> = response.take(0).map_err(AppError::from)?;
            assert!(created.is_empty());
        }
        Err(err) => assert_eq!(err.code, "db.invalid_value"),
    }
    let mut stored = world
        .handle
        .conn()
        .query("SELECT VALUE id FROM mfg_order WHERE code = 'RAW'")
        .await
        .map_err(AppError::from)?;
    let stored: Vec<serde_json::Value> = stored.take(0).map_err(AppError::from)?;
    assert!(stored.is_empty());
    assert!(
        making::order_row(world.b.handle(), &b.order)
            .await?
            .note
            .is_none()
    );
    Ok(())
}

#[tokio::test]
async fn old_manufacturing_rows_migrate_to_the_first_company() -> Result<()> {
    let world = ready().await?;
    let made = fill(&world.a, "OLD").await?;
    for table in ["mfg_centre", "mfg_bill", "mfg_order"] {
        world
            .handle
            .conn()
            .query(format!("UPDATE {table} SET company = NONE, version = version + 1; REMOVE FIELD company ON {table};"))
            .await
            .map_err(AppError::from)?
            .check()
            .map_err(AppError::from)?;
    }
    world
        .handle
        .conn()
        .query("UPDATE _schema_version:manufacturing SET fingerprint = NONE")
        .await
        .map_err(AppError::from)?
        .check()
        .map_err(AppError::from)?;
    xlarge_module_manufacturing::migrate(&world.handle).await?;
    assert_eq!(
        making::order_row(world.a.handle(), &made.order)
            .await?
            .company,
        "the"
    );
    assert_eq!(
        making::bill_row(world.a.handle(), &made.bill)
            .await?
            .company,
        "the"
    );
    assert_eq!(
        making::centre(world.a.handle(), &made.centre)
            .await?
            .company,
        "the"
    );
    assert!(
        making::order_row(world.b.handle(), &made.order)
            .await
            .is_err()
    );
    Ok(())
}
