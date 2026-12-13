//! The shop product page shows the product's words, pictures and neighbours
//! (spec 191). An empty gallery draws no picture of its own.

use xlarge_module_products::model::{Change, NewRecord};
use xlarge_module_website::draw;
use xlarge_module_website::model::{ListingChange, NewListing};
use xlarge_module_website::shop;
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

async fn goods(handle: &Handle, sku: &str, name: &str, slug: &str) -> Result<String> {
    let made = xlarge_module_products::actions::create(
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
    let listing = shop::create_listing(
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
    shop::update_listing(
        handle,
        &listing.id,
        ListingChange {
            version: listing.version,
            published: Some(true),
            ..ListingChange::default()
        },
    )
    .await?;
    Ok(made.id)
}

#[tokio::test]
async fn the_shop_page_shows_the_description_the_gallery_and_both_neighbours() -> Result<()> {
    let handle = ready().await?;
    let flask = goods(&handle, "FLASK", "Glass flask", "flask").await?;
    let beaker = goods(&handle, "BEAKER", "Glass beaker", "beaker").await?;
    let stand = goods(&handle, "STAND", "Flask stand", "stand").await?;
    let flask_row = xlarge_module_products::actions::get(&handle, &flask).await?;
    xlarge_module_products::actions::update(
        &handle,
        &flask,
        Change {
            version: flask_row.version,
            website_description: Some(Some("Holds 250 ml.".into())),
            website_images: Some(vec!["/flask.png".into()]),
            alternatives: Some(vec![beaker.clone()]),
            accessories: Some(vec![stand.clone()]),
            ..Change::default()
        },
    )
    .await?;

    let item = shop::offering(&handle, "flask").await?.expect("flask");
    let show = shop::public_showroom(&handle, &flask).await?;
    assert_eq!(show.description.as_deref(), Some("Holds 250 ml."));
    assert_eq!(show.images, vec!["/flask.png".to_string()]);
    assert_eq!(show.alternatives[0].href.as_deref(), Some("/shop/beaker"));
    assert_eq!(show.accessories[0].name, "Flask stand");

    let page = draw::shop_one("default", "en", &item, &[], None, None, None, Some(&show));
    assert!(page.contains("Holds 250 ml."), "{page}");
    assert!(page.contains("src=\"/flask.png\""), "{page}");
    assert!(page.contains(">Alternatives<"), "{page}");
    assert!(page.contains("href=\"/shop/beaker\""), "{page}");
    assert!(page.contains(">Accessories<"), "{page}");
    assert!(page.contains("Flask stand"), "{page}");

    let tr = draw::shop_one("default", "tr", &item, &[], None, None, None, Some(&show));
    assert!(tr.contains(">Alternatifler<"), "{tr}");
    assert!(tr.contains(">Aksesuarlar<"), "{tr}");

    let bare = shop::public_showroom(&handle, &beaker).await?;
    assert!(bare.description.is_none());
    assert!(bare.images.is_empty());
    assert_eq!(bare.alternatives[0].name, "Glass flask");
    let beaker_item = shop::offering(&handle, "beaker").await?.expect("beaker");
    let quiet = draw::shop_one(
        "default",
        "en",
        &beaker_item,
        &[],
        None,
        None,
        None,
        Some(&xlarge_module_website::model::ShopShowroom::default()),
    );
    assert!(!quiet.contains("<img"), "{quiet}");
    Ok(())
}
