//! A product's shop words, pictures, and the products beside it (spec 191).
//!
//! The gallery keeps addresses, not files. A link is read from both products.

use xlarge_module_products::actions;
use xlarge_module_products::model::{Change, NewRecord};
use xlarge_module_products::published;
use xlarge_platform::db::{Db, Handle, TenantId};
use xlarge_platform::error::Result;

async fn ready() -> Result<Handle> {
    let db = Db::in_memory().await?;
    let handle = db.tenant(&TenantId::parse("acme")?).await?;
    xlarge_platform::identity::migrate(&handle).await?;
    xlarge_module_uom::migrate(&handle).await?;
    xlarge_module_uom::actions::seed(&handle).await?;
    xlarge_module_products::migrate(&handle).await?;
    Ok(handle)
}

fn product(sku: &str, name: &str) -> NewRecord {
    NewRecord {
        sku: sku.into(),
        name: name.into(),
        barcode: None,
        customs_code: None,
        unit: "KG".into(),
        kind: None,
    }
}

#[tokio::test]
async fn a_product_keeps_shop_words_and_pictures_and_an_empty_gallery_is_empty() -> Result<()> {
    let handle = ready().await?;
    let made = actions::create(&handle, product("FLASK", "Glass flask")).await?;
    assert!(made.website_description.is_none());
    assert!(made.website_images.is_empty());

    let changed = actions::update(
        &handle,
        &made.id,
        Change {
            version: made.version,
            website_description: Some(Some("  Holds 250 ml.  ".into())),
            website_images: Some(vec![
                "/flask.png".into(),
                "https://cdn.example/flask.jpg".into(),
                "  ".into(),
            ]),
            ..Change::default()
        },
    )
    .await?;
    assert_eq!(
        changed.website_description.as_deref(),
        Some("Holds 250 ml.")
    );
    assert_eq!(
        changed.website_images,
        vec![
            "/flask.png".to_string(),
            "https://cdn.example/flask.jpg".to_string()
        ]
    );

    let kept = actions::update(
        &handle,
        &made.id,
        Change {
            version: changed.version,
            name: Some("Bench flask".into()),
            ..Change::default()
        },
    )
    .await?;
    assert_eq!(kept.website_description.as_deref(), Some("Holds 250 ml."));
    assert_eq!(kept.website_images.len(), 2);

    let cleared = actions::update(
        &handle,
        &made.id,
        Change {
            version: kept.version,
            website_description: Some(None),
            website_images: Some(vec![]),
            ..Change::default()
        },
    )
    .await?;
    assert!(cleared.website_description.is_none());
    assert!(cleared.website_images.is_empty());

    let bad = actions::update(
        &handle,
        &made.id,
        Change {
            version: cleared.version,
            website_images: Some(vec!["javascript:alert(1)".into()]),
            ..Change::default()
        },
    )
    .await
    .expect_err("a script address");
    assert_eq!(bad.code, "products.bad_image");
    assert!(
        actions::get(&handle, &made.id)
            .await?
            .website_images
            .is_empty()
    );

    let long = "a".repeat(8001);
    let bad = actions::update(
        &handle,
        &made.id,
        Change {
            version: cleared.version,
            website_description: Some(Some(long)),
            ..Change::default()
        },
    )
    .await
    .expect_err("too many words");
    assert_eq!(bad.code, "products.website_description");
    Ok(())
}

#[tokio::test]
async fn an_alternative_and_an_accessory_are_read_from_both_products() -> Result<()> {
    let handle = ready().await?;
    let flask = actions::create(&handle, product("FLASK", "Glass flask")).await?;
    let beaker = actions::create(&handle, product("BEAKER", "Beaker")).await?;
    let stand = actions::create(&handle, product("STAND", "Stand")).await?;

    let linked = actions::update(
        &handle,
        &flask.id,
        Change {
            version: flask.version,
            alternatives: Some(vec![beaker.id.clone(), beaker.id.clone()]),
            accessories: Some(vec![stand.id.clone()]),
            ..Change::default()
        },
    )
    .await?;
    assert_eq!(linked.alternatives, vec![beaker.id.clone()]);
    assert_eq!(linked.accessories, vec![stand.id.clone()]);

    let from_beaker = actions::get(&handle, &beaker.id).await?;
    assert_eq!(from_beaker.alternatives, vec![flask.id.clone()]);
    assert!(from_beaker.accessories.is_empty());
    let from_stand = actions::get(&handle, &stand.id).await?;
    assert_eq!(from_stand.accessories, vec![flask.id.clone()]);
    assert!(from_stand.alternatives.is_empty());

    let shown = published::showroom(&handle, &beaker.id)
        .await?
        .expect("beaker");
    assert_eq!(shown.alternatives.len(), 1);
    assert_eq!(shown.alternatives[0].sku, "FLASK");
    assert!(shown.accessories.is_empty());

    let self_link = actions::update(
        &handle,
        &flask.id,
        Change {
            version: linked.version,
            alternatives: Some(vec![flask.id.clone()]),
            ..Change::default()
        },
    )
    .await
    .expect_err("itself");
    assert_eq!(self_link.code, "products.related_self");
    let missing = actions::update(
        &handle,
        &flask.id,
        Change {
            version: linked.version,
            accessories: Some(vec!["no-such".into()]),
            ..Change::default()
        },
    )
    .await
    .expect_err("nobody");
    assert_eq!(missing.code, "products.not_found");
    assert_eq!(
        actions::get(&handle, &flask.id).await?.accessories,
        vec![stand.id.clone()],
        "a refused set left the old accessory"
    );

    let cleared = actions::update(
        &handle,
        &flask.id,
        Change {
            version: linked.version,
            alternatives: Some(vec![]),
            ..Change::default()
        },
    )
    .await?;
    assert!(cleared.alternatives.is_empty());
    assert!(
        actions::get(&handle, &beaker.id)
            .await?
            .alternatives
            .is_empty()
    );
    assert_eq!(cleared.accessories, vec![stand.id.clone()]);

    let stand_wrote = actions::update(
        &handle,
        &stand.id,
        Change {
            version: from_stand.version,
            accessories: Some(vec![beaker.id.clone()]),
            ..Change::default()
        },
    )
    .await?;
    assert!(stand_wrote.accessories.contains(&beaker.id));
    assert!(
        stand_wrote.accessories.contains(&flask.id),
        "the flask's link is still read from the stand"
    );
    Ok(())
}
