//! A job posting (spec 179, gap B28). A published posting is a page with an
//! apply form. A draft is not. The form asks for a name and may take an
//! email, a phone number, a note and a CV (PDF or DOCX). The applicant and
//! the file are written by the site, not by this module.

use xlarge_module_website::draw;
use xlarge_module_website::jobs;
use xlarge_module_website::model::{NewPosting, PostingChange};
use xlarge_platform::db::{Db, Handle, TenantId};
use xlarge_platform::error::Result;

async fn ready() -> Result<Handle> {
    let db = Db::in_memory().await?;
    xlarge_platform::tenant::migrate(&db).await?;
    let handle = db.tenant(&TenantId::parse("acme")?).await?;
    xlarge_platform::identity::migrate(&handle).await?;
    xlarge_module_website::migrate(&handle).await?;
    Ok(handle)
}

#[tokio::test]
async fn a_published_posting_is_a_page_and_a_draft_is_not() -> Result<()> {
    let handle = ready().await?;
    let draft = jobs::create_posting(
        &handle,
        NewPosting {
            position: "Kiln hand".into(),
            slug: "kiln".into(),
            description: Some("Night shift".into()),
            opening: "01ARZ3NDEKTSV4RRFFQ69G5FAV".into(),
        },
    )
    .await?;
    assert!(!draft.published);
    assert!(jobs::postings(&handle).await?.is_empty());
    assert!(jobs::one(&handle, "kiln").await?.is_none());

    let glass = jobs::create_posting(
        &handle,
        NewPosting {
            position: "  Glass blower  ".into(),
            slug: "Glass-Blower".into(),
            description: Some(" Hold it <script>alert(1)</script> ".into()),
            opening: " 01ARZ3NDEKTSV4RRFFQ69G5FAV ".into(),
        },
    )
    .await?;
    assert_eq!(glass.position, "Glass blower");
    assert_eq!(glass.slug, "glass-blower");
    assert_eq!(glass.opening, "01ARZ3NDEKTSV4RRFFQ69G5FAV");
    let glass = jobs::update_posting(
        &handle,
        &glass.id,
        PostingChange {
            version: glass.version,
            published: Some(true),
            ..PostingChange::default()
        },
    )
    .await?;
    assert!(glass.published);

    let names: Vec<String> = jobs::postings(&handle)
        .await?
        .into_iter()
        .map(|row| row.slug)
        .collect();
    assert_eq!(names, vec!["glass-blower".to_string()]);
    let shown = jobs::one(&handle, "glass-blower")
        .await?
        .expect("the published posting");
    let page = draw::job_page("default", "en", &shown, false);
    assert!(page.contains("Glass blower"), "{page}");
    assert!(page.contains("Hold it"), "{page}");
    assert!(page.contains("&lt;script&gt;"), "{page}");
    assert!(!page.contains("<script"), "{page}");
    assert!(page.contains("name=\"name\""), "{page}");
    assert!(page.contains("name=\"email\""), "{page}");
    assert!(page.contains("name=\"phone\""), "{page}");
    assert!(page.contains("name=\"notes\""), "{page}");
    assert!(page.contains("value=\"apply\""), "{page}");
    assert!(page.contains("enctype=\"multipart/form-data\""), "{page}");
    assert!(page.contains("name=\"cv\""), "{page}");
    assert!(page.contains("type=\"file\""), "{page}");
    assert!(page.contains("/jobs/glass-blower/apply"), "{page}");
    let list = draw::job_list("default", "en", &jobs::postings(&handle).await?);
    assert!(list.contains("Glass blower"), "{list}");
    assert!(!list.contains("Kiln hand"), "{list}");

    let paths = jobs::public_paths(&handle).await?;
    assert!(paths.contains(&"/jobs".to_string()));
    assert!(paths.contains(&"/jobs/glass-blower".to_string()));
    assert!(!paths.iter().any(|path| path.contains("kiln")));

    let stale = jobs::update_posting(
        &handle,
        &glass.id,
        PostingChange {
            version: draft.version,
            published: Some(false),
            ..PostingChange::default()
        },
    )
    .await
    .expect_err("a stale version");
    assert_eq!(stale.code, "website.stale");
    let hidden = jobs::update_posting(
        &handle,
        &glass.id,
        PostingChange {
            version: glass.version,
            archived: Some(true),
            ..PostingChange::default()
        },
    )
    .await?;
    assert!(hidden.archived);
    assert!(jobs::one(&handle, "glass-blower").await?.is_none());
    assert!(jobs::postings(&handle).await?.is_empty());
    Ok(())
}
