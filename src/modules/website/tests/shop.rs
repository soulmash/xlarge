//! The shop catalogue (spec 179, gap B15): a listing points at a product,
//! a draft stays off the public pages, and a bad image never reaches them.

use xlarge_module_products::model::NewRecord;
use xlarge_module_website::draw;
use xlarge_module_website::model::{CategoryChange, ListingChange, NewCategory, NewListing};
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

async fn product(handle: &Handle, sku: &str, name: &str) -> Result<()> {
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
    Ok(())
}

fn listing(sku: &str, slug: &str) -> NewListing {
    NewListing {
        sku: sku.into(),
        slug: slug.into(),
        description: Some("Holds 250 ml.".into()),
        images: vec!["/flask.png".into(), "https://cdn.example/flask.jpg".into()],
        category: None,
        seo_title: Some("Glass flask for the bench".into()),
        seo_description: Some("A flask the shop may show.".into()),
        canonical: Some("https://shop.example/flask".into()),
        price_kurus: None,
    }
}

#[tokio::test]
async fn a_published_listing_is_on_the_shop_and_a_draft_is_not() -> Result<()> {
    let handle = ready().await.expect("ready");
    product(&handle, "FLASK", "Glass flask")
        .await
        .expect("flask");
    product(&handle, "BEAKER", "Hidden beaker")
        .await
        .expect("beaker");
    let category = shop::create_category(
        &handle,
        NewCategory {
            name: "Glass".into(),
            slug: "Glass".into(),
            parent: None,
        },
    )
    .await
    .expect("category");
    assert_eq!(category.slug, "glass");
    let mut made = listing("FLASK", "Flask");
    made.category = Some(category.id.clone());
    let made = shop::create_listing(&handle, made).await.expect("listing");
    assert_eq!(made.slug, "flask");
    assert_eq!(made.name, "Glass flask");
    assert_eq!(made.sku, "FLASK");
    assert_eq!(made.category_name.as_deref(), Some("Glass"));
    assert!(!made.published);
    assert!(shop::catalogue(&handle).await.expect("empty").is_empty());
    assert!(
        shop::offering(&handle, "flask")
            .await
            .expect("hidden")
            .is_none()
    );

    let bad = shop::create_listing(
        &handle,
        NewListing {
            sku: "NO-SUCH".into(),
            slug: "missing".into(),
            description: None,
            images: vec![],
            category: None,
            seo_title: None,
            seo_description: None,
            canonical: None,
            price_kurus: None,
        },
    )
    .await
    .expect_err("an unknown product");
    assert_eq!(bad.code, "website.no_such_product");

    let bad = shop::create_listing(
        &handle,
        NewListing {
            sku: "FLASK".into(),
            slug: "again".into(),
            description: None,
            images: vec!["javascript:alert(1)".into()],
            category: None,
            seo_title: None,
            seo_description: None,
            canonical: None,
            price_kurus: None,
        },
    )
    .await
    .expect_err("a script address");
    assert_eq!(bad.code, "website.bad_image");

    let published = shop::update_listing(
        &handle,
        &made.id,
        ListingChange {
            version: made.version,
            published: Some(true),
            ..ListingChange::default()
        },
    )
    .await
    .expect("publish");
    let stale = shop::update_listing(
        &handle,
        &made.id,
        ListingChange {
            version: made.version,
            published: Some(false),
            ..ListingChange::default()
        },
    )
    .await
    .expect_err("a stale write");
    assert_eq!(stale.code, "website.stale");

    let draft = shop::create_listing(&handle, listing("BEAKER", "beaker"))
        .await
        .expect("draft");
    assert!(!draft.published);
    let shown = shop::catalogue(&handle).await.expect("catalogue");
    assert_eq!(shown.len(), 1);
    assert_eq!(shown[0].slug, "flask");
    let paths = shop::public_paths(&handle).await.expect("paths");
    assert!(paths.contains(&"/shop".to_string()));
    assert!(paths.contains(&"/shop/flask".to_string()));
    assert!(!paths.iter().any(|path| path.contains("beaker")));

    let theme = shop::theme(&handle).await.expect("theme");
    let list = draw::shop_list(&theme, "en", &shown, &[], &[], &[]);
    assert!(list.contains("Glass flask"), "{list}");
    assert!(list.contains("/shop/flask"), "{list}");
    assert!(list.contains("/flask.png"), "{list}");
    assert!(!list.contains("Hidden beaker"), "{list}");
    assert!(!list.contains("<script"), "{list}");
    assert!(!list.contains("javascript:"), "{list}");
    let one = shop::offering(&handle, "FLASK")
        .await
        .expect("offering")
        .expect("the listing");
    let page = draw::shop_one(&theme, "tr", &one, &[], None, None, None, None);
    assert!(page.contains("lang=\"tr\""), "{page}");
    assert!(page.contains("Glass flask for the bench"), "{page}");
    assert!(page.contains("Mağaza"), "{page}");
    assert!(page.contains("Glass"), "{page}");
    assert!(page.contains("https://cdn.example/flask.jpg"), "{page}");
    assert!(page.contains("rel=\"canonical\""), "{page}");
    assert!(!page.contains("Hidden beaker"), "{page}");
    assert!(!page.contains("<script"), "{page}");
    assert!(!page.contains("list_price"), "{page}");
    assert!(page.contains("action=\"/shop/cart\""), "{page}");
    assert!(page.contains("name=\"listing\""), "{page}");
    assert!(page.contains("Sepete ekle"), "{page}");

    handle
        .conn()
        .query("UPDATE type::record('shop_listing', $id) SET images = ['javascript:alert(1)', '/ok.png'], version = version + 1")
        .bind(("id", published.id.clone()))
        .await
        .expect("poison query")
        .check()
        .expect("poison check");
    let poisoned = shop::offering(&handle, "flask")
        .await
        .expect("poisoned read")
        .expect("still published");
    let page = draw::shop_one(&theme, "en", &poisoned, &[], None, None, None, None);
    assert!(page.contains("/ok.png"), "{page}");
    assert!(!page.contains("javascript:"), "{page}");

    let again = shop::create_listing(&handle, listing("FLASK", "other")).await;
    assert_eq!(
        again.expect_err("one listing").code,
        "website.product_listed"
    );

    shop::update_category(
        &handle,
        &category.id,
        CategoryChange {
            version: category.version,
            archived: Some(true),
            ..CategoryChange::default()
        },
    )
    .await
    .expect("archive category");
    let err = shop::create_listing(
        &handle,
        NewListing {
            sku: "BEAKER".into(),
            slug: "second".into(),
            description: None,
            images: vec![],
            category: Some(category.id),
            seo_title: None,
            seo_description: None,
            canonical: None,
            price_kurus: None,
        },
    )
    .await
    .expect_err("an archived category");
    assert_eq!(err.code, "website.no_such_category");
    Ok(())
}
