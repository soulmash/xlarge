//! Stock counts by variant (spec 187).
//!
//! Existing moves read as the product's default variant, and their quantities
//! do not move. A second variant of the same product keeps its own quantity
//! and its own cost.

use rust_decimal::Decimal;
use serde::Deserialize;
use surrealdb::types::SurrealValue;
use xlarge_module_products::model::{NewAttribute, NewVariant, ProductAttributes};
use xlarge_module_products::variants as product_variants;
use xlarge_platform::error::{AppError, Result};

use super::rules;

fn d(text: &str) -> Decimal {
    Decimal::from_str_exact(text).expect("a number")
}

#[derive(Debug, Deserialize, SurrealValue)]
struct Sum {
    q: Option<Decimal>,
}

async fn qty_of(
    handle: &xlarge_platform::db::Handle,
    product: &str,
    variant: Option<&str>,
) -> Result<Decimal> {
    let mut response = if let Some(variant) = variant {
        handle
            .conn()
            .query(
                "SELECT math::sum(qty) AS q FROM stock_move
                 WHERE product = type::record('product', $p)
                   AND variant = type::record('product_variant', $v)
                 GROUP ALL",
            )
            .bind(("p", product.to_string()))
            .bind(("v", variant.to_string()))
            .await
            .map_err(AppError::from)?
    } else {
        handle
            .conn()
            .query(
                "SELECT math::sum(qty) AS q FROM stock_move
                 WHERE product = type::record('product', $p)
                   AND (variant = NONE OR variant.combination_key = '')
                 GROUP ALL",
            )
            .bind(("p", product.to_string()))
            .await
            .map_err(AppError::from)?
    };
    let rows: Vec<Sum> = response.take(0).map_err(AppError::from)?;
    Ok(rows
        .into_iter()
        .next()
        .and_then(|row| row.q)
        .unwrap_or(Decimal::ZERO))
}

/// A receipt written the old way (no variant) keeps its quantity after the
/// default variant exists, and a second variant counts on its own.
#[tokio::test]
async fn existing_moves_keep_their_quantity_on_the_default_variant() -> Result<()> {
    let (_db, handle, user) = rules::ready().await?;
    let product = rules::product(&handle).await?;
    rules::move_stock(&handle, &user, &product, "stock", "10", "receipt").await?;
    let before = qty_of(&handle, &product, None).await?;
    assert_eq!(before, d("10"));

    let defaults = product_variants::live(&handle, &product, false).await?;
    assert_eq!(defaults.len(), 1);
    assert!(defaults[0].is_default);
    let after = qty_of(&handle, &product, None).await?;
    assert_eq!(after, before, "the migration does not move quantities");

    let size = product_variants::add_attribute(
        &handle,
        NewAttribute {
            name: "Size".into(),
            values: vec!["M".into()],
            sequence: None,
        },
    )
    .await?;
    let product_row = xlarge_module_products::actions::get(&handle, &product).await?;
    product_variants::set_on_product(
        &handle,
        ProductAttributes {
            id: product.clone(),
            version: product_row.version,
            attributes: vec![size.id.clone()],
        },
    )
    .await?;
    let medium = product_variants::add_variant(
        &handle,
        NewVariant {
            product: product.clone(),
            code: Some("ACID-M".into()),
            barcode: None,
            values: vec![size.values[0].id.clone()],
            price_extra: None,
            cost: None,
        },
    )
    .await?;
    handle
        .guarded(
            "CREATE stock_move SET
                 product = type::record('product', $product),
                 variant = type::record('product_variant', $variant),
                 location = stock_location:stock,
                 qty = 3dec, reason = 'receipt',
                 by = type::record('app_user', $by)",
        )
        .bind("product", product.clone())
        .bind("variant", medium.id.clone())
        .bind("by", user)
        .run()
        .await?;
    assert_eq!(qty_of(&handle, &product, None).await?, d("10"));
    assert_eq!(qty_of(&handle, &product, Some(&medium.id)).await?, d("3"));
    Ok(())
}

/// What an internal shelf holds of one variant. None is the product's own
/// shelf: a receipt that names no size is written there, not on the default
/// variant's id, so an issue can still see it.
async fn shelf_qty(
    handle: &xlarge_platform::db::Handle,
    product: &str,
    variant: Option<&str>,
) -> Result<Decimal> {
    let mut response = match variant {
        Some(variant) => handle
            .conn()
            .query(
                "RETURN <decimal>((SELECT math::sum(qty) AS q FROM stock_move
                     WHERE product = type::record('product', $p)
                       AND location.kind = 'internal'
                       AND variant = type::record('product_variant', $v)
                     GROUP ALL)[0].q ?? 0);",
            )
            .bind(("p", product.to_string()))
            .bind(("v", variant.to_string()))
            .await
            .map_err(AppError::from)?,
        None => handle
            .conn()
            .query(
                "RETURN <decimal>((SELECT math::sum(qty) AS q FROM stock_move
                     WHERE product = type::record('product', $p)
                       AND location.kind = 'internal'
                       AND variant = NONE
                     GROUP ALL)[0].q ?? 0);",
            )
            .bind(("p", product.to_string()))
            .await
            .map_err(AppError::from)?,
    };
    let qty: Option<Decimal> = response.take(0).map_err(AppError::from)?;
    Ok(qty.unwrap_or_default())
}

async fn receive(
    ctx: &xlarge_platform::context::Ctx,
    body: serde_json::Value,
) -> Result<serde_json::Value> {
    let action = xlarge_module_stock::actions::definitions()
        .into_iter()
        .find(|action| action.name == "stock.receive")
        .expect("stock.receive");
    (action.handler)(ctx.clone(), body).await
}

fn receipt(qty: &str, variant: Option<&str>) -> serde_json::Value {
    let mut body = serde_json::json!({
        "sku": "ACID-1",
        "from": "SUPPLIER",
        "to": "STOCK",
        "qty": qty,
    });
    if let Some(variant) = variant {
        body["variant"] = serde_json::json!(variant);
    }
    body
}

/// A receipt names a variant. None, and the product's own default, land on
/// the shelf the warehouse already counts. A size lands only on that size, so
/// a shop can sell it (spec 187).
#[tokio::test]
async fn a_receipt_shelves_the_default_and_a_named_size() -> Result<()> {
    let (db, handle, _user) = rules::ready().await?;
    xlarge_platform::tenant::create(
        &db,
        xlarge_platform::tenant::NewTenant {
            key: "acme".into(),
            name: "Acme".into(),
            timezone: None,
            base_currency: None,
            state: None,
        },
    )
    .await?;
    xlarge_platform::identity::set_password(
        &handle,
        "keeper@example.com",
        "a long enough password",
    )
    .await?;
    let grant =
        xlarge_platform::identity::sign_in(&handle, "keeper@example.com", "a long enough password")
            .await?;
    let ctx = xlarge_platform::context::Ctx::open(
        &db,
        &xlarge_platform::files::Store::in_memory(),
        "acme",
        &grant.token,
    )
    .await?;
    let product = rules::product(&handle).await?;

    receive(&ctx, receipt("4", None)).await?;
    let own = product_variants::live(&handle, &product, false)
        .await?
        .into_iter()
        .find(|row| row.is_default)
        .expect("the default variant");
    assert_eq!(shelf_qty(&handle, &product, None).await?, d("4"));
    assert_eq!(shelf_qty(&handle, &product, Some(&own.id)).await?, d("0"));
    assert_eq!(
        xlarge_module_stock::published::on_hand_of(&handle, &product, &own.id, true).await?,
        d("4")
    );

    // Naming the default is the same shelf, not a second one.
    receive(&ctx, receipt("1", Some(&own.id))).await?;
    assert_eq!(shelf_qty(&handle, &product, None).await?, d("5"));
    assert_eq!(shelf_qty(&handle, &product, Some(&own.id)).await?, d("0"));

    let size = product_variants::add_attribute(
        &handle,
        NewAttribute {
            name: "Size".into(),
            values: vec!["M".into()],
            sequence: None,
        },
    )
    .await?;
    let product_row = xlarge_module_products::actions::get(&handle, &product).await?;
    product_variants::set_on_product(
        &handle,
        ProductAttributes {
            id: product.clone(),
            version: product_row.version,
            attributes: vec![size.id.clone()],
        },
    )
    .await?;
    let medium = product_variants::add_variant(
        &handle,
        NewVariant {
            product: product.clone(),
            code: Some("ACID-M".into()),
            barcode: None,
            values: vec![size.values[0].id.clone()],
            price_extra: None,
            cost: None,
        },
    )
    .await?;
    receive(&ctx, receipt("2", Some(&medium.id))).await?;
    assert_eq!(
        shelf_qty(&handle, &product, Some(&medium.id)).await?,
        d("2")
    );
    assert_eq!(shelf_qty(&handle, &product, None).await?, d("5"));
    assert_eq!(
        xlarge_module_stock::published::on_hand_of(&handle, &product, &medium.id, false).await?,
        d("2")
    );
    assert_eq!(
        xlarge_module_stock::published::on_hand_of(&handle, &product, &own.id, true).await?,
        d("5")
    );

    let missing = receive(&ctx, receipt("1", Some("no-such-variant")))
        .await
        .expect_err("no such variant");
    assert_eq!(missing.code, "stock.no_such_variant");
    assert_eq!(missing.field.as_deref(), Some("variant"));

    xlarge_module_products::actions::create(
        &handle,
        xlarge_module_products::model::NewRecord {
            sku: "OTHER".into(),
            name: "Other bottle".into(),
            barcode: None,
            customs_code: None,
            unit: "KG".into(),
            kind: None,
        },
    )
    .await?;
    let other = xlarge_module_products::published::by_sku(&handle, "OTHER")
        .await?
        .expect("the other product");
    let foreign = xlarge_module_products::published::default_variant(&handle, &other.id)
        .await?
        .expect("the other default");
    let borrowed = receive(&ctx, receipt("1", Some(&foreign.id)))
        .await
        .expect_err("another product");
    assert_eq!(borrowed.code, "stock.variant_not_of_product");

    product_variants::archive_variant(&handle, &medium.id, medium.version).await?;
    let archived = receive(&ctx, receipt("1", Some(&medium.id)))
        .await
        .expect_err("archived");
    assert_eq!(archived.code, "stock.variant_archived");
    assert_eq!(
        shelf_qty(&handle, &product, Some(&medium.id)).await?,
        d("2"),
        "a refused receipt shelves nothing"
    );
    Ok(())
}

/// A product is worth its sizes together: five of the default for 50 and three
/// of a size for 90 are 140 on the screen, in the day's totals, on the overview
/// too, and what a supplier's bill added stays with the size it came for.
#[tokio::test]
async fn the_stock_value_counts_every_size() -> Result<()> {
    use xlarge_module_stock::worth;
    let (_db, handle, user) = rules::ready().await?;
    let product = rules::product(&handle).await?;
    let size = product_variants::add_attribute(
        &handle,
        NewAttribute {
            name: "Size".into(),
            values: vec!["M".into(), "L".into()],
            sequence: None,
        },
    )
    .await?;
    let version = xlarge_module_products::actions::get(&handle, &product)
        .await?
        .version;
    product_variants::set_on_product(
        &handle,
        ProductAttributes {
            id: product.clone(),
            version,
            attributes: vec![size.id.clone()],
        },
    )
    .await?;
    let mut sizes = Vec::new();
    for value in &size.values {
        let made = product_variants::add_variant(
            &handle,
            NewVariant {
                product: product.clone(),
                code: None,
                barcode: None,
                values: vec![value.id.clone()],
                price_extra: None,
                cost: None,
            },
        )
        .await?;
        sizes.push(made.id);
    }
    let moved = async |variant: Option<&str>, qty: &str, value: Option<&str>| {
        handle
            .guarded(
                "CREATE stock_move SET
                     product = type::record('product', $product),
                     variant = IF ($variant ?? NONE) = NONE THEN NONE
                               ELSE type::record('product_variant', $variant) END,
                     location = stock_location:stock, qty = type::decimal($qty),
                     value = IF ($value ?? NONE) = NONE THEN NONE ELSE type::decimal($value) END,
                     reason = IF type::decimal($qty) > 0dec THEN 'receipt' ELSE 'issue' END,
                     by = type::record('app_user', $by)",
            )
            .bind("product", product.clone())
            .bind("variant", variant.map(str::to_string))
            .bind("qty", qty.to_string())
            .bind("value", value.map(str::to_string))
            .bind("by", user.clone())
            .run()
            .await
    };
    moved(None, "5", Some("50")).await?;
    moved(Some(&sizes[0]), "3", Some("90")).await?;
    let today = chrono::Utc::now().date_naive();
    let shown = async || worth::on_day(&handle, today, "UTC").await;

    let rows = shown().await?;
    assert_eq!(rows.len(), 1, "one row a product: {rows:?}");
    assert_eq!(
        (rows[0].qty, rows[0].value, rows[0].fifo, rows[0].average),
        (d("8"), d("140"), d("140"), Some(d("17.5")))
    );
    let totals = worth::totals(&handle, today, "UTC").await?;
    assert_eq!((totals.products, totals.value), (1, d("140")));
    let period = xlarge_platform::clock::Period {
        preset: "between".into(),
        from: today,
        to: today,
        before_from: today,
        before_to: today,
    };
    let overview = worth::overview(&handle, &period, today, "UTC").await?;
    assert_eq!(overview["value"], serde_json::json!(d("140")));

    // A bill added ten to the size. The default sold out takes only itself
    // away; a size put in without a price is counted at nothing and said.
    handle
        .guarded(
            "CREATE stock_value_share SET
                 product = type::record('product', $product),
                 variant = type::record('product_variant', $variant),
                 bill = 'b', document = 'd', reference = 'r', day = $day,
                 value = 10dec, left_already = 0dec, by = type::record('app_user', $by)",
        )
        .bind("product", product.clone())
        .bind("variant", sizes[0].clone())
        .bind("day", today.format("%Y-%m-%d").to_string())
        .bind("by", user.clone())
        .run()
        .await?;
    moved(None, "-5", None).await?;
    moved(Some(&sizes[1]), "2", None).await?;
    let rows = shown().await?;
    assert_eq!(rows.len(), 1);
    assert_eq!(
        (rows[0].qty, rows[0].value, rows[0].fifo, rows[0].unvalued),
        (d("5"), d("100"), d("100"), d("2"))
    );
    Ok(())
}
