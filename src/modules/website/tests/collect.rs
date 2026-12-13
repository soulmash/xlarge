//! Click and collect (spec 179, gap B21). A pickup point hangs off a delivery
//! method, the product page offers a published one, and the order shows the
//! place that was chosen. Nothing here is a payment.

use xlarge_catalog::SurfaceDef;
use xlarge_module_products::model::NewRecord;
use xlarge_module_website::SURFACES;
use xlarge_module_website::collect;
use xlarge_module_website::delivery;
use xlarge_module_website::draw;
use xlarge_module_website::model::{
    CollectOffer, DeliveryBand, DeliveryChange, ListingChange, NewDelivery, NewListing, NewPickup,
    PickupChange, PickupPoint, ShopListing,
};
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

fn flask() -> ShopListing {
    ShopListing {
        id: "listing".into(),
        product: "product".into(),
        sku: "FLASK".into(),
        name: "Glass flask".into(),
        slug: "flask".into(),
        description: None,
        images: vec![],
        category: None,
        category_name: None,
        published: true,
        seo_title: None,
        seo_description: None,
        canonical: None,
        archived: false,
        version: 1,
        price_kurus: None,
        ribbon: None,
        content_qty: None,
        compare_kurus: None,
    }
}

fn counter() -> PickupPoint {
    PickupPoint {
        id: "point".into(),
        method: "method".into(),
        method_name: "Counter".into(),
        name: "Kadikoy".into(),
        city: "Istanbul".into(),
        address: "Pier 1".into(),
        published: true,
        archived: false,
        version: 1,
    }
}

#[test]
fn the_product_page_offers_a_pickup_point_and_names_the_order() {
    let point = counter();
    let offer = CollectOffer {
        points: std::slice::from_ref(&point),
        chosen: Some("point"),
        order: "SO-1",
    };
    let page = draw::shop_one(
        "default",
        "en",
        &flask(),
        &[],
        Some(&offer),
        None,
        None,
        None,
    );
    assert!(page.contains("Collect here"), "{page}");
    assert!(page.contains("Counter"), "{page}");
    assert!(page.contains("Kadikoy"), "{page}");
    assert!(page.contains("Istanbul"), "{page}");
    assert!(page.contains("Pier 1"), "{page}");
    assert!(page.contains("action=\"/shop/flask/collect\""), "{page}");
    assert!(page.contains("name=\"order\""), "{page}");
    assert!(page.contains("value=\"SO-1\""), "{page}");
    assert!(page.contains("name=\"point\""), "{page}");
    assert!(page.contains("value=\"point\""), "{page}");
    assert!(page.contains("This order collects at"), "{page}");
    assert!(!page.contains("<script"), "{page}");
    assert!(!page.contains("kurus"), "{page}");
    let bare = draw::shop_one("default", "en", &flask(), &[], None, None, None, None);
    assert!(!bare.contains("/collect"), "{bare}");
}

#[test]
fn the_order_screen_shows_the_chosen_place() {
    let (_, text) = SURFACES
        .iter()
        .find(|(name, _)| *name == "website.order_collect")
        .expect("the fill");
    let def = SurfaceDef::parse(text).expect("a surface");
    assert_eq!(def.fills_into(), Some(("sales.order", "delivery")));
    assert!(
        def.reads
            .iter()
            .any(|read| read.action == "website.order_collect"),
        "{text}"
    );
    assert!(text.contains("website.collect.point"), "{text}");
    assert!(text.contains("website.collect.city"), "{text}");
    assert!(text.contains("when = \"/collect/chosen\""), "{text}");
}

#[tokio::test]
async fn a_published_point_is_chosen_on_the_page_and_shown_on_the_order() -> Result<()> {
    let handle = ready().await?;
    xlarge_module_products::actions::create(
        &handle,
        NewRecord {
            sku: "FLASK".into(),
            name: "Glass flask".into(),
            barcode: None,
            customs_code: None,
            unit: "PCS".into(),
            kind: Some("stocked".into()),
        },
    )
    .await?;
    let listing = shop::create_listing(
        &handle,
        NewListing {
            sku: "FLASK".into(),
            slug: "flask".into(),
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
    let method = delivery::create(
        &handle,
        NewDelivery {
            name: "Collect in store".into(),
            region: None,
            bands: vec![DeliveryBand {
                kind: "flat".into(),
                from_value: 0,
                fee_kurus: 0,
            }],
        },
    )
    .await?;
    let point = collect::create(
        &handle,
        NewPickup {
            method: method.id.clone(),
            name: " Kadikoy ".into(),
            city: " Istanbul ".into(),
            address: " Pier 1 ".into(),
        },
    )
    .await?;
    assert!(!point.published);
    assert_eq!(point.name, "Kadikoy");
    assert_eq!(point.method_name, "Collect in store");
    assert!(collect::public_points(&handle).await?.is_empty());

    let published_point = collect::update(
        &handle,
        &point.id,
        PickupChange {
            version: point.version,
            published: Some(true),
            ..PickupChange::default()
        },
    )
    .await?;
    assert!(collect::public_points(&handle).await?.is_empty());
    delivery::update(
        &handle,
        &method.id,
        DeliveryChange {
            version: method.version,
            published: Some(true),
            ..DeliveryChange::default()
        },
    )
    .await?;
    let live = collect::public_points(&handle).await?;
    assert_eq!(live.len(), 1);
    let offer = CollectOffer {
        points: &live,
        chosen: None,
        order: "",
    };
    let page = draw::shop_one(
        "default",
        "tr",
        &flask_of(&listing),
        &[],
        Some(&offer),
        None,
        None,
        None,
    );
    assert!(page.contains("Kadikoy"), "{page}");
    assert!(page.contains("Buradan teslim al"), "{page}");
    assert!(page.contains("/shop/flask/collect"), "{page}");

    let hidden = collect::choose(&handle, &listing.id, &point.id, "SO-1").await;
    assert_eq!(
        hidden.expect_err("a draft product").code,
        "website.collect.no_listing"
    );
    let published = shop::update_listing(
        &handle,
        &listing.id,
        ListingChange {
            version: listing.version,
            published: Some(true),
            ..ListingChange::default()
        },
    )
    .await?;
    let missing = collect::choose(&handle, &published.id, "no-such", "SO-1").await;
    assert_eq!(
        missing.expect_err("no point").code,
        "website.collect.no_point"
    );
    let unnamed = collect::choose(&handle, &published.id, &point.id, "  ").await;
    assert_eq!(
        unnamed.expect_err("no order").code,
        "website.collect.no_order"
    );

    let chosen = collect::choose(&handle, &published.id, &point.id, " SO-1 ").await?;
    assert_eq!(chosen.order, "SO-1");
    assert_eq!(chosen.name, "Kadikoy");
    assert_eq!(chosen.city, "Istanbul");
    let shown = collect::for_order(&handle, "SO-1").await?;
    assert!(shown.chosen);
    let place = shown.point.expect("the place");
    assert_eq!(place.name, "Kadikoy");
    assert_eq!(place.city, "Istanbul");
    assert_eq!(place.address, "Pier 1");
    assert!(collect::for_order(&handle, "SO-2").await?.point.is_none());

    let other = collect::create(
        &handle,
        NewPickup {
            method: method.id.clone(),
            name: "Besiktas".into(),
            city: "Istanbul".into(),
            address: "Pier 2".into(),
        },
    )
    .await?;
    collect::update(
        &handle,
        &other.id,
        PickupChange {
            version: other.version,
            published: Some(true),
            ..PickupChange::default()
        },
    )
    .await?;
    let replaced = collect::choose(&handle, &published.id, &other.id, "SO-1").await?;
    assert_eq!(replaced.name, "Besiktas");
    assert_ne!(replaced.id, chosen.id);
    let shown = collect::for_order(&handle, "SO-1").await?;
    assert_eq!(shown.point.expect("replaced").name, "Besiktas");

    let stale = collect::update(
        &handle,
        &point.id,
        PickupChange {
            version: point.version,
            name: Some("Gone".into()),
            ..PickupChange::default()
        },
    )
    .await
    .expect_err("a stale write");
    assert_eq!(stale.code, "website.stale");
    assert_eq!(collect::get(&handle, &point.id).await?.name, "Kadikoy");

    collect::update(
        &handle,
        &published_point.id,
        PickupChange {
            version: published_point.version,
            archived: Some(true),
            ..PickupChange::default()
        },
    )
    .await?;
    let refused = collect::choose(&handle, &published.id, &point.id, "SO-9").await;
    assert_eq!(
        refused.expect_err("archived").code,
        "website.collect.no_point"
    );
    let kept = collect::for_order(&handle, "SO-1").await?;
    assert_eq!(kept.point.expect("still shown").name, "Besiktas");
    Ok(())
}

fn flask_of(listing: &xlarge_module_website::model::ShopListing) -> ShopListing {
    let mut item = flask();
    item.id = listing.id.clone();
    item.slug = listing.slug.clone();
    item.name = listing.name.clone();
    item
}
