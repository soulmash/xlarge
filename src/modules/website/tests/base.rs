//! A base-unit price is whole kuruş per kilogram, per litre or per piece
//! (spec 191). Half up. A missing quantity or another kind of unit draws nothing.

use rust_decimal::Decimal;
use xlarge_module_products::model::NewRecord;
use xlarge_module_website::base;
use xlarge_module_website::model::{ListingChange, NewListing};
use xlarge_module_website::shop;
use xlarge_platform::db::{Db, Handle, TenantId};
use xlarge_platform::error::Result;

#[test]
fn half_up_per_kilogram_litre_and_piece() -> Result<()> {
    let gram = Decimal::new(1, 3);
    let one = Decimal::ONE;
    assert_eq!(base::kurus_per(10_000, 500, gram)?, Some(20_000));
    assert_eq!(base::kurus_per(15_000, 750, gram)?, Some(20_000));
    assert_eq!(base::kurus_per(100, 6, one)?, Some(17));
    assert_eq!(base::kurus_per(1, 2, one)?, Some(1));
    assert_eq!(base::kurus_per(100, 3, one)?, Some(33));
    assert_eq!(base::kurus_per(0, 2, one)?, None);
    assert_eq!(base::kurus_per(100, 0, one)?, None);
    assert_eq!(base::per_of("mass"), Some("kg"));
    assert_eq!(base::per_of("volume"), Some("l"));
    assert_eq!(base::per_of("count"), Some("piece"));
    assert_eq!(base::per_of("length"), None);
    let bad = base::content_qty(Some(0));
    assert_eq!(bad.expect_err("zero").code, "website.bad_content");
    assert_eq!(base::content_qty(None)?, None);
    assert_eq!(base::content_qty(Some(500))?, Some(500));
    Ok(())
}

#[tokio::test]
async fn the_product_unit_and_a_second_migrate_keep_the_quantity() -> Result<()> {
    let db = Db::in_memory().await?;
    xlarge_platform::tenant::migrate(&db).await?;
    let handle = db.tenant(&TenantId::parse("acme")?).await?;
    xlarge_platform::identity::migrate(&handle).await?;
    xlarge_module_uom::migrate(&handle).await?;
    xlarge_module_uom::actions::seed(&handle).await?;
    xlarge_module_products::migrate(&handle).await?;
    xlarge_module_website::migrate(&handle).await?;
    let salt = goods(&handle, "SALT", "Salt", "G").await?;
    let listing = listed(&handle, "SALT", "salt", 10_000, Some(500)).await?;
    let unit = base::of_product(&handle, &salt, 10_000, Some(500)).await?;
    let unit = unit.expect("per kg");
    assert_eq!(unit.kurus, 20_000);
    assert_eq!(unit.per, "kg");
    let piece = goods(&handle, "CUP", "Cup", "PCS").await?;
    let six = base::of_product(&handle, &piece, 100, Some(6)).await?;
    assert_eq!(six.expect("per piece").kurus, 17);
    let metre = goods(&handle, "ROPE", "Rope", "M").await?;
    assert!(
        base::of_product(&handle, &metre, 10_000, Some(2))
            .await?
            .is_none()
    );
    assert!(
        base::of_product(&handle, &salt, 10_000, None)
            .await?
            .is_none()
    );

    xlarge_module_website::migrate(&handle).await?;
    let again = shop::listing(&handle, &listing).await?;
    assert_eq!(again.content_qty, Some(500));
    assert_eq!(again.price_kurus, Some(10_000));
    Ok(())
}

async fn goods(handle: &Handle, sku: &str, name: &str, unit: &str) -> Result<String> {
    let made = xlarge_module_products::actions::create(
        handle,
        NewRecord {
            sku: sku.into(),
            name: name.into(),
            barcode: None,
            customs_code: None,
            unit: unit.into(),
            kind: Some("stocked".into()),
        },
    )
    .await?;
    Ok(made.id)
}

async fn listed(
    handle: &Handle,
    sku: &str,
    slug: &str,
    price: i64,
    content: Option<i64>,
) -> Result<String> {
    let made = shop::create_listing(
        handle,
        NewListing {
            sku: sku.into(),
            slug: slug.into(),
            description: None,
            images: vec![],
            category: None,
            seo_title: None,
            seo_description: None,
            canonical: None,
            price_kurus: Some(price),
        },
    )
    .await?;
    let shown = shop::update_listing(
        handle,
        &made.id,
        ListingChange {
            version: made.version,
            published: Some(true),
            content_qty: Some(content),
            ..ListingChange::default()
        },
    )
    .await?;
    Ok(shown.id)
}
