//! The shop list filters by attribute value (spec 191).
//!
//! A product stays when one live variant carries every named value. A product
//! with only its default variant is on the open list and drops out once a
//! value is named. An empty gallery of filters is the whole catalogue.

use xlarge_module_products::model::{NewAttribute, NewRecord, NewVariant, ProductAttributes};
use xlarge_module_products::variants as product_variants;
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
            price_kurus: Some(1000),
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
async fn the_shop_keeps_a_product_whose_variant_carries_every_named_value() -> Result<()> {
    let handle = ready().await?;
    let flask = goods(&handle, "FLASK", "Glass flask", "flask").await?;
    let beaker = goods(&handle, "BEAKER", "Glass beaker", "beaker").await?;
    let _cup = goods(&handle, "CUP", "Plain cup", "cup").await?;
    let flask_row = xlarge_module_products::actions::get(&handle, &flask).await?;
    let beaker_row = xlarge_module_products::actions::get(&handle, &beaker).await?;
    let size = product_variants::add_attribute(
        &handle,
        NewAttribute {
            name: "Size".into(),
            values: vec!["M".into(), "S".into()],
            sequence: None,
        },
    )
    .await?;
    let colour = product_variants::add_attribute(
        &handle,
        NewAttribute {
            name: "Colour".into(),
            values: vec!["Red".into()],
            sequence: None,
        },
    )
    .await?;
    let medium = size
        .values
        .iter()
        .find(|value| value.value == "M")
        .expect("M")
        .id
        .clone();
    let small = size
        .values
        .iter()
        .find(|value| value.value == "S")
        .expect("S")
        .id
        .clone();
    let red = colour.values[0].id.clone();
    product_variants::set_on_product(
        &handle,
        ProductAttributes {
            id: flask_row.id.clone(),
            version: flask_row.version,
            attributes: vec![size.id.clone(), colour.id.clone()],
        },
    )
    .await?;
    product_variants::add_variant(
        &handle,
        NewVariant {
            product: flask.clone(),
            code: Some("FLASK-M-RED".into()),
            barcode: None,
            values: vec![medium.clone(), red.clone()],
            price_extra: Some(0),
            cost: None,
        },
    )
    .await?;
    product_variants::set_on_product(
        &handle,
        ProductAttributes {
            id: beaker_row.id,
            version: beaker_row.version,
            attributes: vec![size.id],
        },
    )
    .await?;
    product_variants::add_variant(
        &handle,
        NewVariant {
            product: beaker,
            code: Some("BEAKER-S".into()),
            barcode: None,
            values: vec![small.clone()],
            price_extra: Some(0),
            cost: None,
        },
    )
    .await?;

    let (open, filters) = shop::search(&handle, &[]).await?;
    let names: Vec<&str> = open.iter().map(|item| item.name.as_str()).collect();
    assert_eq!(names, ["Glass beaker", "Plain cup", "Glass flask"]);
    assert!(filters.iter().any(|axis| axis.name == "Size"));
    assert!(filters.iter().any(|axis| axis.name == "Colour"));
    let size_axis = filters
        .iter()
        .find(|axis| axis.name == "Size")
        .expect("size");
    assert!(size_axis.values.iter().any(|value| value.label == "M"));
    assert!(size_axis.values.iter().any(|value| value.label == "S"));
    assert!(size_axis.values.iter().all(|value| !value.selected));

    let (medium_only, filters) = shop::search(&handle, std::slice::from_ref(&medium)).await?;
    let names: Vec<&str> = medium_only.iter().map(|item| item.name.as_str()).collect();
    assert_eq!(names, ["Glass flask"]);
    let chosen = filters
        .iter()
        .find(|axis| axis.name == "Size")
        .expect("size")
        .values
        .iter()
        .find(|value| value.label == "M")
        .expect("M");
    assert!(chosen.selected);
    assert_eq!(chosen.href, "/shop");
    let page = draw::shop_list("default", "en", &medium_only, &filters, &[], &[]);
    assert!(page.contains("Glass flask"), "{page}");
    assert!(!page.contains("Plain cup"), "{page}");
    assert!(!page.contains("Glass beaker"), "{page}");
    assert!(page.contains("aria-current=\"true\""), "{page}");
    assert!(page.contains("Size"), "{page}");
    assert!(page.contains(&format!("a={medium}")), "{page}");

    let (both, _) = shop::search(&handle, &[medium.clone(), red]).await?;
    assert_eq!(both.len(), 1);
    assert_eq!(both[0].name, "Glass flask");
    let (none, _) = shop::search(&handle, &[medium, small]).await?;
    assert!(none.is_empty());
    let (junk, _) = shop::search(&handle, &["<script>".into()]).await?;
    assert_eq!(junk.len(), 3);
    Ok(())
}
