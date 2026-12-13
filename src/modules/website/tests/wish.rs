//! A portal customer's wishlist (spec 179, gap B19). One customer, one list.
//! A draft cannot be kept. Keeping twice stores one row.

use xlarge_module_products::model::NewRecord;
use xlarge_module_website::model::{ListingChange, NewListing};
use xlarge_module_website::shop;
use xlarge_module_website::wish;
use xlarge_platform::db::{Db, Handle, TenantId};
use xlarge_platform::error::Result;

async fn ready() -> Result<Handle> {
    let db = Db::in_memory().await?;
    xlarge_platform::tenant::migrate(&db).await?;
    let handle = db.tenant(&TenantId::parse("acme")?).await?;
    xlarge_platform::identity::migrate(&handle).await?;
    xlarge_module_uom::migrate(&handle).await?;
    xlarge_module_uom::actions::seed(&handle).await?;
    xlarge_module_products::migrate(&handle).await?;
    xlarge_module_website::migrate(&handle).await?;
    Ok(handle)
}

async fn published(handle: &Handle, sku: &str, name: &str, slug: &str) -> Result<String> {
    xlarge_module_products::actions::create(
        handle,
        NewRecord {
            sku: sku.into(),
            name: name.into(),
            barcode: None,
            customs_code: None,
            unit: "PCS".into(),
            kind: Some("stocked".into()),
        },
    )
    .await?;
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
            price_kurus: None,
        },
    )
    .await?;
    let shown = shop::update_listing(
        handle,
        &made.id,
        ListingChange {
            version: made.version,
            published: Some(true),
            ..ListingChange::default()
        },
    )
    .await?;
    Ok(shown.id)
}

#[tokio::test]
async fn a_customer_keeps_one_published_listing_and_nobody_else_sees_it() -> Result<()> {
    let handle = ready().await?;
    let flask = published(&handle, "FLASK", "Glass flask", "flask").await?;
    xlarge_module_products::actions::create(
        &handle,
        NewRecord {
            sku: "BEAKER".into(),
            name: "Hidden beaker".into(),
            barcode: None,
            customs_code: None,
            unit: "PCS".into(),
            kind: Some("stocked".into()),
        },
    )
    .await?;
    let hidden = shop::create_listing(
        &handle,
        NewListing {
            sku: "BEAKER".into(),
            slug: "beaker".into(),
            description: None,
            images: vec![],
            category: None,
            seo_title: None,
            seo_description: None,
            canonical: None,
            price_kurus: None,
        },
    )
    .await?;
    let refused = wish::add(&handle, "partner:ada", &hidden.id)
        .await
        .expect_err("a draft");
    assert_eq!(refused.code, "website.not_found");

    let kept = wish::add(&handle, " partner:ada ", &flask).await?;
    assert_eq!(kept.slug, "flask");
    assert_eq!(kept.name, "Glass flask");
    let again = wish::add(&handle, "partner:ada", &flask).await?;
    assert_eq!(again.id, kept.id);
    let mine = wish::list(&handle, "partner:ada").await?;
    assert_eq!(mine.len(), 1);
    assert!(wish::holds(&handle, "partner:ada", &flask).await?);
    assert!(wish::list(&handle, "partner:bert").await?.is_empty());
    assert!(!wish::holds(&handle, "partner:bert", &flask).await?);

    let left = wish::drop_one(&handle, "partner:ada", &flask).await?;
    assert_eq!(left.id, kept.id);
    assert!(wish::list(&handle, "partner:ada").await?.is_empty());
    let gone = wish::drop_one(&handle, "partner:ada", &flask)
        .await
        .expect_err("already left");
    assert_eq!(gone.code, "website.not_found");
    Ok(())
}
