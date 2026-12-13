//! A shareable SVG for a published product or post (spec 179). No price, and
//! no rasterizer: the workspace has none.

use xlarge_module_products::model::NewRecord;
use xlarge_module_website::blog;
use xlarge_module_website::card;
use xlarge_module_website::model::{ListingChange, NewBlog, NewListing, NewPost};
use xlarge_module_website::shop;
use xlarge_platform::db::{Db, Handle, TenantId};
use xlarge_platform::error::Result;

#[test]
fn the_card_is_svg_and_escapes_the_title() {
    let page = card::svg("tr", "product", "<script>flask</script>", "A & B");
    assert!(page.starts_with("<?xml"), "{page}");
    assert!(page.contains("<svg"), "{page}");
    assert!(page.contains("Ürün"), "{page}");
    assert!(page.contains("&lt;script&gt;"), "{page}");
    assert!(page.contains("A &amp; B"), "{page}");
    assert!(!page.contains("<script>"), "{page}");
    let post = card::svg("de", "post", "Hallo", "Notizen");
    assert!(post.contains("Beitrag"), "{post}");
    assert!(post.contains("Hallo"), "{post}");
}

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

#[tokio::test]
async fn a_published_product_and_post_have_a_card_and_a_draft_does_not() -> Result<()> {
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
    let made = shop::create_listing(
        &handle,
        NewListing {
            sku: "FLASK".into(),
            slug: "flask".into(),
            description: Some("Holds 250 ml.".into()),
            images: vec![],
            category: None,
            seo_title: None,
            seo_description: None,
            canonical: None,
            price_kurus: None,
        },
    )
    .await?;
    let hidden = card::for_listing(&handle, "flask", "en")
        .await
        .expect_err("draft");
    assert_eq!(hidden.code, "website.not_found");
    shop::update_listing(
        &handle,
        &made.id,
        ListingChange {
            version: made.version,
            published: Some(true),
            price_kurus: Some(Some(1999)),
            ..ListingChange::default()
        },
    )
    .await?;
    let picture = card::for_listing(&handle, "flask", "en").await?;
    assert!(picture.contains("Glass flask"), "{picture}");
    assert!(picture.contains("Holds 250 ml."), "{picture}");
    assert!(picture.contains("Product"), "{picture}");
    assert!(!picture.contains("1999"), "{picture}");
    assert!(!picture.contains("19.99"), "{picture}");

    let blog = blog::create_blog(
        &handle,
        NewBlog {
            name: "Notes".into(),
            slug: "notes".into(),
            description: None,
        },
    )
    .await?;
    blog::create_post(
        &handle,
        NewPost {
            blog: blog.id.clone(),
            title: "Hello bench".into(),
            slug: "hello".into(),
            body: "<p>Hello</p>".into(),
            tags: vec![],
            published_at: None,
        },
    )
    .await?;
    let hidden = card::for_post(&handle, "notes", "hello", "en")
        .await
        .expect_err("draft post");
    assert_eq!(hidden.code, "website.not_found");
    blog::create_post(
        &handle,
        NewPost {
            blog: blog.id,
            title: "On the bench".into(),
            slug: "bench".into(),
            body: "<p>On the bench</p>".into(),
            tags: vec![],
            published_at: Some("2020-01-02T03:04:05Z".into()),
        },
    )
    .await?;
    let picture = card::for_post(&handle, "notes", "bench", "tr").await?;
    assert!(picture.contains("On the bench"), "{picture}");
    assert!(picture.contains("Notes"), "{picture}");
    assert!(picture.contains("Yazı"), "{picture}");
    assert!(!picture.contains("<p>"), "{picture}");
    Ok(())
}
