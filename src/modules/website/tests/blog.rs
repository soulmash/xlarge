//! The blog (spec 179, gap B24): a draft stays off the public pages, a comment
//! waits until it is approved, and a script in the body never reaches the page.

use xlarge_module_website::blog;
use xlarge_module_website::draw;
use xlarge_module_website::model::{BlogChange, NewBlog, NewPost, NewTag, PostChange};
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
async fn a_published_post_is_on_the_blog_and_a_comment_waits() -> Result<()> {
    let handle = ready().await.expect("ready");
    let blog = blog::create_blog(
        &handle,
        NewBlog {
            name: "Notes".into(),
            slug: "Notes".into(),
            description: Some("Bench notes.".into()),
        },
    )
    .await
    .expect("blog");
    assert_eq!(blog.slug, "notes");
    let tag = blog::create_tag(
        &handle,
        NewTag {
            name: "Glass".into(),
            slug: "Glass".into(),
        },
    )
    .await
    .expect("tag");
    assert_eq!(tag.slug, "glass");

    let draft = blog::create_post(
        &handle,
        NewPost {
            blog: blog.id.clone(),
            title: "Hello".into(),
            slug: "Hello".into(),
            body: "<p>Hello</p><script>alert(1)</script>".into(),
            tags: vec![tag.id.clone()],
            published_at: None,
        },
    )
    .await
    .expect("draft");
    assert_eq!(draft.slug, "hello");
    assert!(draft.published_at.is_none());
    assert!(!draft.body.contains("<script"), "{}", draft.body);
    assert!(draft.body.contains("Hello"), "{}", draft.body);
    let column = blog::column(&handle, "notes")
        .await
        .expect("column")
        .expect("the blog");
    assert!(column.1.is_empty());
    assert!(
        blog::article(&handle, "notes", "hello")
            .await
            .expect("hidden")
            .is_none()
    );

    let missing = blog::create_post(
        &handle,
        NewPost {
            blog: "missing".into(),
            title: "No".into(),
            slug: "no".into(),
            body: "<p>No</p>".into(),
            tags: vec![],
            published_at: None,
        },
    )
    .await
    .expect_err("an unknown blog");
    assert_eq!(missing.code, "website.no_such_blog");

    let reserved = blog::create_post(
        &handle,
        NewPost {
            blog: blog.id.clone(),
            title: "Feed".into(),
            slug: "feed".into(),
            body: "<p>Feed</p>".into(),
            tags: vec![],
            published_at: None,
        },
    )
    .await
    .expect_err("a reserved address");
    assert_eq!(reserved.code, "website.reserved_slug");

    let bad_date = blog::update_post(
        &handle,
        &draft.id,
        PostChange {
            version: draft.version,
            published_at: Some(Some("tomorrow".into())),
            ..PostChange::default()
        },
    )
    .await
    .expect_err("a bad date");
    assert_eq!(bad_date.code, "website.bad_date");

    let later = blog::create_post(
        &handle,
        NewPost {
            blog: blog.id.clone(),
            title: "Not yet".into(),
            slug: "later".into(),
            body: "<p>Later</p>".into(),
            tags: vec![],
            published_at: Some("2099-01-01T00:00:00Z".into()),
        },
    )
    .await
    .expect("a future post");
    assert!(later.published_at.is_some());
    assert!(
        blog::article(&handle, "notes", "later")
            .await
            .expect("future")
            .is_none()
    );

    let published = blog::update_post(
        &handle,
        &draft.id,
        PostChange {
            version: draft.version,
            published_at: Some(Some("2020-01-02T03:04:05Z".into())),
            ..PostChange::default()
        },
    )
    .await
    .expect("publish");
    assert!(
        published
            .published_at
            .as_deref()
            .unwrap()
            .starts_with("2020-01-02")
    );
    let stale = blog::update_post(
        &handle,
        &draft.id,
        PostChange {
            version: draft.version,
            title: Some("Again".into()),
            ..PostChange::default()
        },
    )
    .await
    .expect_err("a stale write");
    assert_eq!(stale.code, "website.stale");

    let article = blog::article(&handle, "notes", "hello")
        .await
        .expect("article")
        .expect("published");
    assert_eq!(article.tags, vec!["Glass".to_string()]);
    assert!(article.comments.is_empty());
    let page = draw::blog_post("default", "tr", &article, None, None);
    assert!(page.contains("lang=\"tr\""), "{page}");
    assert!(page.contains("Hello"), "{page}");
    assert!(page.contains("Glass"), "{page}");
    assert!(page.contains("Yorumlar"), "{page}");
    assert!(!page.contains("<script"), "{page}");
    assert!(!page.contains("alert"), "{page}");
    assert!(!page.contains("Not yet"), "{page}");

    let paths = blog::public_paths(&handle).await.expect("paths");
    assert!(paths.contains(&"/blog".to_string()));
    assert!(paths.contains(&"/blog/notes".to_string()));
    assert!(paths.contains(&"/blog/notes/hello".to_string()));
    assert!(paths.contains(&"/blog/notes/feed".to_string()));
    assert!(paths.contains(&"/blog/notes/atom".to_string()));
    assert!(!paths.iter().any(|path| path.contains("later")));

    let (_blog, posts) = blog::column(&handle, "notes")
        .await
        .expect("posts")
        .expect("notes");
    let rss = blog::rss(&blog, &posts);
    let atom = blog::atom(&blog, &posts);
    assert!(rss.contains("<item>"), "{rss}");
    assert!(rss.contains("Hello"), "{rss}");
    assert!(rss.contains("02 Jan 2020"), "{rss}");
    assert!(!rss.contains("Not yet"), "{rss}");
    assert!(!rss.contains("<script"), "{rss}");
    assert!(atom.contains("<entry>"), "{atom}");
    assert!(atom.contains("Hello"), "{atom}");
    assert!(!atom.contains("Not yet"), "{atom}");

    let waiting = blog::leave_comment(
        &handle,
        "notes",
        "hello",
        "Ada",
        "<script>alert(1)</script>",
    )
    .await
    .expect("a comment");
    assert_eq!(waiting.status, "pending");
    assert!(
        blog::article(&handle, "notes", "hello")
            .await
            .expect("still hidden")
            .expect("the post")
            .comments
            .is_empty()
    );
    assert_eq!(
        blog::awaiting(&handle, &published.id)
            .await
            .expect("awaiting")
            .len(),
        1
    );
    let on_draft = blog::leave_comment(&handle, "notes", "later", "Ada", "No")
        .await
        .expect_err("a draft takes no comment");
    assert_eq!(on_draft.code, "website.not_found");

    let approved = blog::moderate(&handle, &waiting.id, waiting.version, "approved")
        .await
        .expect("approved");
    assert_eq!(approved.status, "approved");
    let article = blog::article(&handle, "notes", "hello")
        .await
        .expect("with comment")
        .expect("the post");
    assert_eq!(article.comments.len(), 1);
    let page = draw::blog_post("default", "en", &article, None, None);
    assert!(page.contains("Ada"), "{page}");
    assert!(page.contains("alert(1)"), "{page}");
    assert!(!page.contains("<script"), "{page}");

    let rejected = blog::moderate(&handle, &approved.id, approved.version, "nope")
        .await
        .expect_err("a bad status");
    assert_eq!(rejected.code, "website.bad_status");
    blog::moderate(&handle, &approved.id, approved.version, "rejected")
        .await
        .expect("rejected");
    assert!(
        blog::article(&handle, "notes", "hello")
            .await
            .expect("after reject")
            .expect("the post")
            .comments
            .is_empty()
    );

    handle
        .conn()
        .query(
            "UPDATE type::record('blog_post', $id)
             SET body = '<script>alert(1)</script><p>Kept</p>', version = version + 1",
        )
        .bind(("id", published.id.clone()))
        .await
        .expect("poison query")
        .check()
        .expect("poison check");
    let poisoned = blog::article(&handle, "notes", "hello")
        .await
        .expect("poisoned read")
        .expect("still published");
    let page = draw::blog_post("default", "en", &poisoned, None, None);
    assert!(page.contains("Kept"), "{page}");
    assert!(!page.contains("<script"), "{page}");
    assert!(!page.contains("alert"), "{page}");

    let comment = blog::leave_comment(&handle, "notes", "hello", "Bea", "Fine")
        .await
        .expect("another comment");
    handle
        .conn()
        .query(
            "UPDATE type::record('blog_comment', $id)
             SET author = 'Erased #1', body = 'Erased #1', version = version + 1",
        )
        .bind(("id", comment.id.clone()))
        .await
        .expect("erasure query")
        .check()
        .expect("erasure keeps a label");
    let erased = blog::comment(&handle, &comment.id).await.expect("erased");
    assert_eq!(erased.author, "Erased #1");
    assert_eq!(erased.body, "Erased #1");

    blog::update_blog(
        &handle,
        &blog.id,
        BlogChange {
            version: blog.version,
            archived: Some(true),
            ..BlogChange::default()
        },
    )
    .await
    .expect("archive the blog");
    assert!(blog::blogs(&handle).await.expect("blogs").is_empty());
    assert!(
        blog::column(&handle, "notes")
            .await
            .expect("archived")
            .is_none()
    );
    Ok(())
}
