//! A phantom bill is a kit (gap list C, task 21). It is not made. A normal
//! bill that uses it copies the components, and stock is told the same list.

use rust_decimal::Decimal;
use serde_json::json;
use xlarge_module_manufacturing::making;
use xlarge_module_manufacturing::model::{At, OrderRow};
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

async fn person(db: &Db, tenant: &str, email: &str) -> Result<Ctx> {
    let handle = db.tenant(&TenantId::parse(tenant)?).await?;
    identity::create_user(
        &handle,
        NewUser {
            email: email.into(),
            name: email.into(),
            role: Role::Owner,
            password: Some("a long enough password".into()),
        },
    )
    .await?;
    let grant = identity::sign_in(&handle, email, "a long enough password").await?;
    Ctx::open(db, &Store::in_memory(), tenant, &grant.token).await
}

async fn workspace(db: &Db) -> Result<Handle> {
    tenant::create(
        db,
        tenant::NewTenant {
            key: "acme".into(),
            name: "acme".into(),
            timezone: None,
            base_currency: None,
            state: None,
        },
    )
    .await?;
    let handle = db.tenant(&TenantId::parse("acme")?).await?;
    identity::migrate(&handle).await?;
    xlarge_module_uom::migrate(&handle).await?;
    xlarge_module_uom::actions::seed(&handle).await?;
    xlarge_module_products::migrate(&handle).await?;
    xlarge_module_stock::migrate(&handle).await?;
    xlarge_module_stock::extend(&handle).await?;
    xlarge_module_stock::actions::seed(&handle).await?;
    xlarge_module_manufacturing::migrate(&handle).await?;
    Ok(handle)
}

async fn product(handle: &Handle, sku: &str) -> Result<String> {
    let created = xlarge_module_products::actions::create(
        handle,
        serde_json::from_value(
            json!({ "sku": sku, "name": format!("{sku} goods"), "unit": "PCS" }),
        )
        .expect("a product"),
    )
    .await?;
    Ok(created.id)
}

async fn bill(
    handle: &Handle,
    sku: &str,
    kind: &str,
) -> Result<xlarge_module_manufacturing::model::BillRow> {
    making::add_bill(
        handle,
        serde_json::from_value(json!({ "product": sku, "name": sku, "kind": kind }))
            .expect("a bill"),
    )
    .await
}

async fn part(
    handle: &Handle,
    id: &str,
    version: i64,
    sku: &str,
    qty: &str,
) -> Result<xlarge_module_manufacturing::model::Bill> {
    making::add_part(
        handle,
        serde_json::from_value(json!({
            "id": id, "version": version, "product": sku, "qty": qty
        }))
        .expect("a part"),
    )
    .await
}

#[tokio::test]
async fn a_phantom_bill_explodes_into_components_and_is_not_made() -> Result<()> {
    let db = Db::in_memory()
        .await?
        .with_clock(Clock::fixed("2026-10-13T09:00:00Z").expect("an instant"));
    let handle = workspace(&db).await?;
    let owner = person(&db, "acme", "owner@example.com").await?;
    let kit_id = product(&handle, "KIT").await?;
    product(&handle, "BOLT").await?;
    product(&handle, "NUT").await?;
    product(&handle, "BOX").await?;

    let kit = bill(&handle, "KIT", "phantom").await?;
    assert_eq!(kit.kind, "phantom");
    let kit = part(&handle, &kit.id, kit.version, "BOLT", "2").await?;
    let kit = part(&handle, &kit.row.id, kit.row.version, "NUT", "1").await?;

    let draft = making::make(
        &owner,
        serde_json::from_value(json!({ "bill": kit.row.id, "qty": "1" })).expect("an order"),
    )
    .await?;
    let err = making::confirm(
        &owner,
        At {
            id: draft.id,
            version: draft.version,
        },
    )
    .await
    .expect_err("a kit is not made");
    assert_eq!(err.code.as_str(), "manufacturing.kit_is_not_made");

    let stored = xlarge_module_stock::published::kit_components(&handle, &kit_id).await?;
    assert_eq!(stored.len(), 2);
    assert_eq!(stored[0].sku, "BOLT");
    assert_eq!(stored[0].qty, d("2"));
    assert_eq!(stored[1].sku, "NUT");
    assert_eq!(stored[1].qty, d("1"));

    let boxed = bill(&handle, "BOX", "normal").await?;
    let boxed = part(&handle, &boxed.id, boxed.version, "KIT", "1").await?;
    let order = making::make(
        &owner,
        serde_json::from_value(json!({ "bill": boxed.row.id, "qty": "4" })).expect("an order"),
    )
    .await?;
    let order = making::confirm(&owner, at(&order)).await?;
    assert!(order.copied_parts.iter().all(|line| line.sku != "KIT"));
    let bolt = order
        .copied_parts
        .iter()
        .find(|line| line.sku == "BOLT")
        .expect("bolts");
    let nut = order
        .copied_parts
        .iter()
        .find(|line| line.sku == "NUT")
        .expect("nuts");
    assert_eq!(bolt.qty, d("8"));
    assert_eq!(nut.qty, d("4"));
    assert!(!bolt.product.is_empty());
    assert!(!nut.product.is_empty());
    Ok(())
}

fn at(order: &OrderRow) -> At {
    At {
        id: order.id.clone(),
        version: order.version,
    }
}

fn copied(order: &OrderRow, sku: &str) -> Decimal {
    order
        .copied_parts
        .iter()
        .filter(|line| line.sku == sku)
        .map(|line| line.qty)
        .sum()
}

/// A sub-assembly supplied by manufacture opens its own confirmed order.
/// A component supplied from stock does not, and neither does a kit.
#[tokio::test]
async fn a_manufactured_component_opens_its_own_linked_order() -> Result<()> {
    let db = Db::in_memory()
        .await?
        .with_clock(Clock::fixed("2026-10-13T09:00:00Z").expect("an instant"));
    let handle = workspace(&db).await?;
    let owner = person(&db, "acme", "owner@example.com").await?;
    for sku in ["FRAME", "ARM", "BOLT", "WIDGET", "KIT"] {
        product(&handle, sku).await?;
    }
    let arm = bill(&handle, "ARM", "normal").await?;
    part(&handle, &arm.id, arm.version, "BOLT", "4").await?;
    let widget = bill(&handle, "WIDGET", "normal").await?;
    part(&handle, &widget.id, widget.version, "BOLT", "1").await?;
    let kit = bill(&handle, "KIT", "phantom").await?;
    part(&handle, &kit.id, kit.version, "BOLT", "2").await?;
    let frame = bill(&handle, "FRAME", "normal").await?;
    let frame = part(&handle, &frame.id, frame.version, "ARM", "2").await?;
    let frame = part(&handle, &frame.row.id, frame.row.version, "WIDGET", "1").await?;
    part(&handle, &frame.row.id, frame.row.version, "KIT", "1").await?;
    xlarge_module_stock::routes::set_supply(&handle, "ARM", "manufacture").await?;
    xlarge_module_stock::routes::set_supply(&handle, "KIT", "manufacture").await?;

    let order = making::make(
        &owner,
        serde_json::from_value(json!({ "bill": frame.row.id, "qty": "3" })).expect("an order"),
    )
    .await?;
    let order = making::confirm(&owner, at(&order)).await?;
    assert_eq!(copied(&order, "ARM"), d("6"));
    assert_eq!(copied(&order, "WIDGET"), d("3"));
    assert_eq!(copied(&order, "BOLT"), d("6"));
    assert_eq!(copied(&order, "KIT"), Decimal::ZERO);

    let listing = making::orders(
        &handle,
        xlarge_platform::page::Page::default(),
        Default::default(),
    )
    .await?;
    assert_eq!(listing.rows.len(), 2);
    let child = listing
        .rows
        .iter()
        .find(|row| row.sku == "ARM")
        .expect("the arm's order");
    assert_eq!(child.parent.as_deref(), Some(order.id.as_str()));
    assert_eq!(child.state, "confirmed");
    assert_eq!(child.qty, d("6"));
    assert_eq!(copied(child, "BOLT"), d("24"));
    assert!(listing.rows.iter().all(|row| row.sku != "KIT"));
    assert!(listing.rows.iter().all(|row| row.sku != "WIDGET"));
    Ok(())
}

/// Two bills that make each other are refused rather than opened forever.
#[tokio::test]
async fn a_cycle_of_bills_is_refused() -> Result<()> {
    let db = Db::in_memory()
        .await?
        .with_clock(Clock::fixed("2026-10-13T09:00:00Z").expect("an instant"));
    let handle = workspace(&db).await?;
    let owner = person(&db, "acme", "owner@example.com").await?;
    product(&handle, "LEFT").await?;
    product(&handle, "RIGHT").await?;
    let left = bill(&handle, "LEFT", "normal").await?;
    part(&handle, &left.id, left.version, "RIGHT", "1").await?;
    let right = bill(&handle, "RIGHT", "normal").await?;
    part(&handle, &right.id, right.version, "LEFT", "1").await?;
    xlarge_module_stock::routes::set_supply(&handle, "LEFT", "manufacture").await?;
    xlarge_module_stock::routes::set_supply(&handle, "RIGHT", "manufacture").await?;
    let order = making::make(
        &owner,
        serde_json::from_value(json!({ "bill": left.id, "qty": "1" })).expect("an order"),
    )
    .await?;
    let err = making::confirm(&owner, at(&order))
        .await
        .expect_err("a cycle");
    assert_eq!(err.code.as_str(), "manufacturing.bom_cycle");
    let left = making::order_row(&handle, &order.id).await?;
    assert_eq!(left.state, "draft", "a cycle leaves the order a draft");
    assert_eq!(left.version, order.version);
    let listing = making::orders(
        &handle,
        xlarge_platform::page::Page::default(),
        Default::default(),
    )
    .await?;
    assert!(
        listing.rows.iter().all(|row| row.state == "draft"),
        "a cycle leaves every order a draft"
    );
    let err = making::confirm(&owner, at(&left))
        .await
        .expect_err("the same cycle, still a draft");
    assert_eq!(err.code.as_str(), "manufacturing.bom_cycle");
    Ok(())
}

/// Two active bills are not a guess: a manufactured component with two normal
/// bills, and a kit with two phantom bills, are both refused. An inactive
/// bill is not a second one.
#[tokio::test]
async fn two_active_bills_for_one_product_are_refused() -> Result<()> {
    let db = Db::in_memory()
        .await?
        .with_clock(Clock::fixed("2026-10-13T09:00:00Z").expect("an instant"));
    let handle = workspace(&db).await?;
    let owner = person(&db, "acme", "owner@example.com").await?;
    product(&handle, "FRAME").await?;
    product(&handle, "ARM").await?;
    product(&handle, "BOLT").await?;
    let first = bill(&handle, "ARM", "normal").await?;
    part(&handle, &first.id, first.version, "BOLT", "1").await?;
    let second = bill(&handle, "ARM", "normal").await?;
    let second = part(&handle, &second.id, second.version, "BOLT", "2").await?;
    let frame = bill(&handle, "FRAME", "normal").await?;
    part(&handle, &frame.id, frame.version, "ARM", "1").await?;
    xlarge_module_stock::routes::set_supply(&handle, "ARM", "manufacture").await?;
    let order = making::make(
        &owner,
        serde_json::from_value(json!({ "bill": frame.id, "qty": "1" })).expect("an order"),
    )
    .await?;
    let err = making::confirm(&owner, at(&order))
        .await
        .expect_err("two normal bills");
    assert_eq!(err.code.as_str(), "manufacturing.two_bills");
    let listing = making::orders(
        &handle,
        xlarge_platform::page::Page::default(),
        Default::default(),
    )
    .await?;
    assert_eq!(
        listing.rows.len(),
        1,
        "no child was opened from a guessed bill"
    );

    making::update_bill(
        &handle,
        serde_json::from_value(json!({
            "id": second.row.id, "version": second.row.version, "active": false
        }))
        .expect("retire the second bill"),
    )
    .await?;
    let again = making::make(
        &owner,
        serde_json::from_value(json!({ "bill": frame.id, "qty": "1" })).expect("an order"),
    )
    .await?;
    let confirmed = making::confirm(&owner, at(&again)).await?;
    assert_eq!(confirmed.state, "confirmed");

    product(&handle, "KIT").await?;
    product(&handle, "CRATE").await?;
    let kit = bill(&handle, "KIT", "phantom").await?;
    part(&handle, &kit.id, kit.version, "BOLT", "1").await?;
    // The second phantom is saved. Remembering the kit may already refuse it;
    // confirming must refuse it either way, and must not pick one.
    let _ = bill(&handle, "KIT", "phantom").await;
    let crate_bill = bill(&handle, "CRATE", "normal").await?;
    let crate_bill = part(&handle, &crate_bill.id, crate_bill.version, "KIT", "1").await?;
    let crate_order = making::make(
        &owner,
        serde_json::from_value(json!({ "bill": crate_bill.row.id, "qty": "1" })).expect("an order"),
    )
    .await?;
    let err = making::confirm(&owner, at(&crate_order))
        .await
        .expect_err("two phantom bills");
    assert_eq!(err.code.as_str(), "manufacturing.two_bills");
    Ok(())
}

/// A phantom bill that yields ten kits is kept as what one kit takes, for a
/// sale as for an order, and follows the yield when it is changed.
#[tokio::test]
async fn a_kit_takes_its_share_of_what_the_bill_yields() -> Result<()> {
    let db = Db::in_memory().await?;
    let handle = workspace(&db).await?;
    let kit_id = product(&handle, "KIT").await?;
    product(&handle, "BOLT").await?;
    let kit = making::add_bill(
        &handle,
        serde_json::from_value(
            json!({ "product": "KIT", "name": "KIT", "kind": "phantom", "yields": "10" }),
        )
        .expect("a bill"),
    )
    .await?;
    let kit = part(&handle, &kit.id, kit.version, "BOLT", "20").await?;
    let stored = xlarge_module_stock::published::kit_components(&handle, &kit_id).await?;
    assert_eq!(stored[0].qty, d("2"), "twenty bolts make ten kits");
    making::update_bill(
        &handle,
        serde_json::from_value(
            json!({ "id": kit.row.id, "version": kit.row.version, "yields": "5" }),
        )
        .expect("a change"),
    )
    .await?;
    let stored = xlarge_module_stock::published::kit_components(&handle, &kit_id).await?;
    assert_eq!(stored[0].qty, d("4"), "twenty bolts make five kits");
    Ok(())
}
