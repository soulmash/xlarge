//! Recently viewed products stay in the browser's cookie (spec 191). At most
//! twelve listing ids, most recent first. The cookie is those ids and nothing
//! else.

use xlarge_module_products::model::NewRecord;
use xlarge_module_website::model::{ListingChange, NewListing};
use xlarge_module_website::{recent, shop};
use xlarge_platform::db::{Db, Handle, TenantId};
use xlarge_platform::error::Result;

#[test]
fn the_cookie_keeps_twelve_ids_and_nothing_else() {
    let mut made = Vec::new();
    let mut have = Vec::new();
    for _ in 0..14 {
        let id = xlarge_platform::ids::new_id();
        have = recent::note(&have, &id);
        made.push(id);
    }
    assert_eq!(have.len(), 12);
    assert_eq!(have[0], made[13]);
    assert!(!have.iter().any(|id| id == &made[0]));
    assert!(!have.iter().any(|id| id == &made[1]));

    let again = recent::note(&have, &made[5]);
    assert_eq!(again[0], made[5]);
    assert_eq!(again.len(), 12);
    assert_eq!(again.iter().filter(|id| *id == &made[5]).count(), 1);

    let junk = recent::note(&again, "not an id");
    assert_eq!(junk, again);
    let cookie = format!("theme=paper; xl_recent={}; other=1", recent::encode(&again));
    assert_eq!(recent::ids_of(&cookie), again);
    assert!(recent::ids_of("xl_recent=short,../x,has space").is_empty());
    let encoded = recent::encode(&again);
    assert!(!encoded.contains("visitor"));
    assert!(!encoded.contains('|'));
    assert!(!encoded.contains("track"));
}

#[tokio::test]
async fn the_page_lists_the_others_and_not_itself() -> Result<()> {
    let db = Db::in_memory().await?;
    xlarge_platform::tenant::migrate(&db).await?;
    let handle = db.tenant(&TenantId::parse("acme")?).await?;
    xlarge_platform::identity::migrate(&handle).await?;
    xlarge_module_uom::migrate(&handle).await?;
    xlarge_module_uom::actions::seed(&handle).await?;
    xlarge_module_products::migrate(&handle).await?;
    xlarge_module_website::migrate(&handle).await?;
    let flask = publish(&handle, "FLASK", "Glass flask", "flask").await?;
    let beaker = publish(&handle, "BEAKER", "Glass beaker", "beaker").await?;
    xlarge_module_products::actions::create(
        &handle,
        NewRecord {
            sku: "CUP".into(),
            name: "Plain cup".into(),
            barcode: None,
            customs_code: None,
            unit: "PCS".into(),
            kind: Some("stocked".into()),
        },
    )
    .await?;
    let draft = shop::create_listing(
        &handle,
        NewListing {
            sku: "CUP".into(),
            slug: "cup".into(),
            description: None,
            images: vec![],
            category: None,
            seo_title: None,
            seo_description: None,
            canonical: None,
            price_kurus: Some(100),
        },
    )
    .await?;
    let seen = recent::note(&recent::note(&[], &flask), &beaker);
    let shown = recent::shown(&handle, &seen, &beaker).await?;
    assert_eq!(shown.len(), 1);
    assert_eq!(shown[0].name, "Glass flask");
    assert_eq!(shown[0].href.as_deref(), Some("/shop/flask"));
    let with_draft = recent::note(&seen, &draft.id);
    let still = recent::shown(&handle, &with_draft, &beaker).await?;
    assert_eq!(still.len(), 1);
    Ok(())
}

async fn publish(handle: &Handle, sku: &str, name: &str, slug: &str) -> Result<String> {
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
            price_kurus: Some(100),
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
