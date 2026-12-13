//! The UBL-TR 1.2 despatch file written from a delivery (spec 178). The number
//! is taken once. A second download is the same file, plate included. Sending
//! stays enterprise and is not exercised here.

use xlarge_module_edocument::despatch::{self, Ask};
use xlarge_platform::clock::Clock;
use xlarge_platform::context::Ctx;
use xlarge_platform::db::{Db, TenantId};
use xlarge_platform::error::Result;
use xlarge_platform::files::Store;
use xlarge_platform::identity::{self, NewUser, Role};
use xlarge_platform::tenant;

struct World {
    _db: Db,
    ctx: Ctx,
    id: String,
    empty: String,
}

async fn ready() -> Result<World> {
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
    xlarge_module_currency::migrate(&handle).await?;
    xlarge_module_products::migrate(&handle).await?;
    xlarge_module_sales::migrate(&handle).await?;
    xlarge_module_stock::migrate(&handle).await?;
    xlarge_module_stock::extend(&handle).await?;
    xlarge_module_edocument::migrate(&handle).await?;

    let user = identity::create_user(
        &handle,
        NewUser {
            email: "keeper@example.com".into(),
            name: "Keeper".into(),
            role: Role::Manager,
            password: Some("a long enough password".into()),
        },
    )
    .await?;
    let grant = identity::sign_in(&handle, "keeper@example.com", "a long enough password").await?;
    let ctx = Ctx::open(&db, &Store::in_memory(), "acme", &grant.token).await?;

    let product = xlarge_module_products::actions::create(
        &handle,
        xlarge_module_products::model::NewRecord {
            sku: "KIT".into(),
            name: "Kit".into(),
            barcode: None,
            customs_code: None,
            unit: "KG".into(),
            kind: None,
        },
    )
    .await?;
    let id = "01ARZ3NDEKTSV4RRFFQ69G5FAV".to_string();
    let empty = "01ARZ3NDEKTSV4RRFFQ69G5FAW".to_string();
    handle
        .conn()
        .query(
            "CREATE stock_location:shelf SET code = 'SHELF', name = 'Shelf', kind = 'internal';
             CREATE type::record('stock_delivery', $id) SET
                 code = 'IRS-1',
                 sales_order = type::record('sales_order', 'so-1'),
                 partner_name = 'Deniz Su',
                 shipped_on = '2026-10-02',
                 by = type::record('app_user', $by);
             CREATE stock_delivery_line SET
                 delivery = type::record('stock_delivery', $id),
                 order_line = 'line-1',
                 position = 1,
                 product = type::record('product', $product),
                 lot = NONE,
                 location = stock_location:shelf,
                 qty = 1dec,
                 description = 'Kit';
             CREATE type::record('stock_delivery', $empty) SET
                 code = 'IRS-2',
                 sales_order = type::record('sales_order', 'so-1'),
                 partner_name = 'Deniz Su',
                 shipped_on = '2026-10-02',
                 by = type::record('app_user', $by);",
        )
        .bind(("id", id.clone()))
        .bind(("empty", empty.clone()))
        .bind(("by", user.id))
        .bind(("product", product.id))
        .await
        .map_err(xlarge_platform::error::AppError::from)?
        .check()
        .map_err(xlarge_platform::error::AppError::from)?;
    Ok(World {
        _db: db,
        ctx,
        id,
        empty,
    })
}

#[tokio::test]
async fn a_delivery_file_is_stable_and_a_missing_note_is_refused() -> Result<()> {
    let world = ready().await?;
    let missing = despatch::file(
        &world.ctx,
        Ask {
            id: "missing".into(),
            plate: None,
        },
    )
    .await
    .expect_err("no such delivery");
    assert_eq!(missing.code, "stock.no_such_delivery");

    let bare = despatch::file(
        &world.ctx,
        Ask {
            id: world.empty.clone(),
            plate: None,
        },
    )
    .await
    .expect_err("a note with no line");
    assert_eq!(bare.code, "edocument.despatch_needs_lines");

    let long = despatch::file(
        &world.ctx,
        Ask {
            id: world.id.clone(),
            plate: Some("123456789012345678901".into()),
        },
    )
    .await
    .expect_err("a plate longer than the file allows");
    assert_eq!(long.code, "edocument.bad_despatch");
    assert_eq!(long.field.as_deref(), Some("plate"));

    let first = despatch::file(
        &world.ctx,
        Ask {
            id: world.id.clone(),
            plate: Some("34 ABC 34".into()),
        },
    )
    .await?;
    assert_eq!(first.number, "EIR2026000000001");
    assert_eq!(first.filename, "EIR2026000000001.xml");
    let checked = despatch::check(&first.xml)?;
    assert_eq!(checked.profile, "TEMELIRSALIYE");
    assert_eq!(checked.type_code, "SEVK");
    assert_eq!(checked.number, first.number);
    assert_eq!(checked.plate.as_deref(), Some("34 ABC 34"));
    assert!(
        first
            .xml
            .contains("<cbc:LicensePlateID>34 ABC 34</cbc:LicensePlateID>")
    );
    assert!(first.xml.contains("Deniz Su"));
    assert!(first.xml.contains(">Kit<"));
    assert!(first.xml.contains(r#"unitCode="KGM""#));

    let second = despatch::file(
        &world.ctx,
        Ask {
            id: world.id,
            plate: Some("06 XYZ 06".into()),
        },
    )
    .await?;
    assert_eq!(second.xml, first.xml);
    assert!(!second.xml.contains("06 XYZ 06"));
    Ok(())
}
