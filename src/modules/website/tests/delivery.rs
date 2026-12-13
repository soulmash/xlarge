//! Delivery methods (spec 179, gap B17). Fee rules are whole kuruş. The
//! product page shows the published ones. Nothing here is an order.

use xlarge_module_website::delivery;
use xlarge_module_website::draw;
use xlarge_module_website::model::{
    DeliveryBand, DeliveryChange, DeliveryMethod, NewDelivery, ShopListing,
};
use xlarge_platform::db::{Db, Handle, TenantId};
use xlarge_platform::error::Result;

async fn ready() -> Result<(Db, Handle)> {
    let db = Db::in_memory().await?;
    xlarge_platform::tenant::migrate(&db).await?;
    let tenant = TenantId::parse("acme")?;
    let handle = db.tenant(&tenant).await?;
    xlarge_platform::identity::migrate(&handle).await?;
    xlarge_module_website::migrate(&handle).await?;
    Ok((db, handle))
}

fn band(kind: &str, from_value: i64, fee_kurus: i64) -> DeliveryBand {
    DeliveryBand {
        kind: kind.into(),
        from_value,
        fee_kurus,
    }
}

fn rules() -> Vec<DeliveryBand> {
    vec![
        band("flat", 0, 1500),
        band("weight", 0, 2000),
        band("weight", 5000, 3500),
        band("amount", 50000, 0),
    ]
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

fn page(item: &ShopListing, methods: &[DeliveryMethod]) -> String {
    draw::shop_one("default", "en", item, methods, None, None, None, None)
}

#[test]
fn a_fee_is_whole_kurus_written_by_integer_division() {
    assert_eq!(draw::lira(1500), "15.00 TRY");
    assert_eq!(draw::lira(50), "0.50 TRY");
    assert_eq!(draw::lira(0), "0.00 TRY");
    assert_eq!(draw::lira(50000), "500.00 TRY");
}

#[tokio::test]
async fn a_published_method_is_on_the_product_page_and_a_draft_is_not() -> Result<()> {
    let (_db, handle) = ready().await?;
    let made = delivery::create(
        &handle,
        NewDelivery {
            name: " Courier ".into(),
            region: Some(" Marmara ".into()),
            bands: rules(),
        },
    )
    .await?;
    assert!(!made.published);
    assert_eq!(made.name, "Courier");
    assert_eq!(made.region.as_deref(), Some("Marmara"));
    assert_eq!(made.bands.len(), 4);
    assert_eq!(made.bands[0].fee_kurus, 1500);
    assert_eq!(made.bands[3].fee_kurus, 0);
    assert!(delivery::public_rules(&handle).await?.is_empty());
    assert!(!page(&flask(), &delivery::public_rules(&handle).await?).contains("15.00 TRY"));

    let shown = delivery::update(
        &handle,
        &made.id,
        DeliveryChange {
            version: made.version,
            published: Some(true),
            ..DeliveryChange::default()
        },
    )
    .await?;
    assert!(shown.published);
    assert_eq!(shown.bands[2].from_value, 5000);
    assert_eq!(shown.bands[2].fee_kurus, 3500);
    let live = delivery::public_rules(&handle).await?;
    assert_eq!(live.len(), 1);
    let drawn = page(&flask(), &live);
    assert!(drawn.contains("Courier"), "{drawn}");
    assert!(drawn.contains("Marmara"), "{drawn}");
    assert!(drawn.contains("15.00 TRY"), "{drawn}");
    assert!(drawn.contains("20.00 TRY"), "{drawn}");
    assert!(drawn.contains("35.00 TRY"), "{drawn}");
    assert!(drawn.contains("500.00 TRY"), "{drawn}");
    assert!(drawn.contains("0.00 TRY"), "{drawn}");
    assert!(drawn.contains("5000"), "{drawn}");
    assert!(drawn.contains("Delivery"), "{drawn}");
    assert!(!drawn.contains("<script"), "{drawn}");
    assert!(!drawn.contains("list_price"), "{drawn}");
    let list = draw::shop_list("default", "en", &[flask()], &[], &[], &[]);
    assert!(!list.contains("15.00 TRY"), "{list}");
    assert!(!list.contains("Courier"), "{list}");

    delivery::create(
        &handle,
        NewDelivery {
            name: "Hidden van".into(),
            region: None,
            bands: vec![band("flat", 0, 100)],
        },
    )
    .await?;
    let live = delivery::public_rules(&handle).await?;
    assert_eq!(live.len(), 1);
    assert!(!page(&flask(), &live).contains("Hidden van"));

    let stale = delivery::update(
        &handle,
        &made.id,
        DeliveryChange {
            version: made.version,
            name: Some("Other".into()),
            ..DeliveryChange::default()
        },
    )
    .await
    .expect_err("a stale write");
    assert_eq!(stale.code, "website.stale");
    assert_eq!(delivery::get(&handle, &made.id).await?.name, "Courier");

    let away = delivery::update(
        &handle,
        &made.id,
        DeliveryChange {
            version: shown.version,
            archived: Some(true),
            ..DeliveryChange::default()
        },
    )
    .await?;
    assert!(away.archived);
    assert!(delivery::public_rules(&handle).await?.is_empty());
    Ok(())
}

#[tokio::test]
async fn a_bad_fee_rule_is_refused_before_it_is_stored() -> Result<()> {
    let (_db, handle) = ready().await?;
    let negative = delivery::create(
        &handle,
        NewDelivery {
            name: "Courier".into(),
            region: None,
            bands: vec![band("flat", 0, -1)],
        },
    )
    .await
    .expect_err("a negative fee");
    assert_eq!(negative.code, "website.delivery.bad_rule");
    assert_eq!(negative.field.as_deref(), Some("fee"));

    let flat = delivery::create(
        &handle,
        NewDelivery {
            name: "Courier".into(),
            region: None,
            bands: vec![band("flat", 10, 100)],
        },
    )
    .await
    .expect_err("a flat rule with a start");
    assert_eq!(flat.code, "website.delivery.bad_rule");

    let kind = delivery::create(
        &handle,
        NewDelivery {
            name: "Courier".into(),
            region: None,
            bands: vec![band("carrier", 0, 100)],
        },
    )
    .await
    .expect_err("an unknown kind");
    assert_eq!(kind.code, "website.delivery.bad_rule");
    assert_eq!(kind.field.as_deref(), Some("kind"));

    let empty = delivery::create(
        &handle,
        NewDelivery {
            name: "   ".into(),
            region: None,
            bands: vec![band("flat", 0, 100)],
        },
    )
    .await
    .expect_err("a blank name");
    assert_eq!(empty.code, "website.blank");
    assert!(delivery::public_rules(&handle).await?.is_empty());
    Ok(())
}
