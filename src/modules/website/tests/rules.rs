//! Every rule this module promises, with a test that tries to break it.

use serde_json::json;
use xlarge_module_website::actions;
use xlarge_module_website::model::{
    Block, BlockInput, BlocksSave, LangHref, MenuItem, MenuSave, NewPage, Page as WebPage,
    PageChange, Redirect, RedirectSave, SiteChange,
};
use xlarge_module_website::published;
use xlarge_platform::db::{Db, Handle, TenantId};
use xlarge_platform::error::Result;
use xlarge_platform::page::Page;
use xlarge_platform::site_host::Hosts;

async fn ready() -> Result<(Db, Handle)> {
    let db = Db::in_memory().await?;
    xlarge_platform::tenant::migrate(&db).await?;
    let tenant = TenantId::parse("acme")?;
    let handle = db.tenant(&tenant).await?;
    xlarge_platform::identity::migrate(&handle).await?;
    xlarge_module_website::migrate(&handle).await?;
    Ok((db, handle))
}

fn page(slug: &str, title: &str) -> NewPage {
    NewPage {
        slug: slug.into(),
        title: title.into(),
    }
}

#[tokio::test]
async fn a_page_round_trips() -> Result<()> {
    let (_db, handle) = ready().await?;
    let created = actions::create(&handle, page("about", "About")).await?;
    assert_eq!(created.slug, "about");
    assert_eq!(created.title, "About");
    assert!(!created.published);
    assert_eq!(created.version, 1);
    let listing = actions::list(&handle, Page::default(), false).await?;
    assert_eq!(listing.rows.len(), 1);
    Ok(())
}

#[tokio::test]
async fn an_update_that_omits_a_field_keeps_it() -> Result<()> {
    let (_db, handle) = ready().await?;
    let made = actions::create(&handle, page("about", "About")).await?;
    let with_description = actions::update(
        &handle,
        &made.id,
        PageChange {
            version: made.version,
            description: Some(Some("The firm".into())),
            ..PageChange::default()
        },
    )
    .await?;
    let quiet: PageChange =
        serde_json::from_value(json!({ "version": with_description.version })).expect("a change");
    let kept = actions::update(&handle, &made.id, quiet).await?;
    assert_eq!(kept.title, "About", "a field nobody mentioned must survive");
    assert_eq!(kept.description.as_deref(), Some("The firm"));
    assert_eq!(kept.version, 3);
    Ok(())
}

#[tokio::test]
async fn an_update_at_a_version_somebody_else_moved_is_refused() -> Result<()> {
    let (_db, handle) = ready().await?;
    let made = actions::create(&handle, page("about", "About")).await?;
    let change = |version| PageChange {
        version,
        title: Some("Second".into()),
        ..PageChange::default()
    };
    actions::update(&handle, &made.id, change(made.version)).await?;
    let err = actions::update(&handle, &made.id, change(made.version))
        .await
        .expect_err("a stale write must be refused");
    assert_eq!(err.code, "website.stale");
    assert_eq!(err.field.as_deref(), Some("version"));
    Ok(())
}

#[tokio::test]
async fn a_page_is_archived_rather_than_deleted_and_can_come_back() -> Result<()> {
    let (_db, handle) = ready().await?;
    let made = actions::create(&handle, page("about", "About")).await?;
    let away = actions::archive(&handle, &made.id, made.version).await?;
    assert!(away.archived);
    assert_eq!(
        actions::list(&handle, Page::default(), false)
            .await?
            .rows
            .len(),
        0
    );
    assert_eq!(
        actions::list(&handle, Page::default(), true)
            .await?
            .rows
            .len(),
        1
    );
    let published: Vec<&str> = actions::definitions().iter().map(|def| def.name).collect();
    for forbidden in ["website.delete", "website.remove", "website.destroy"] {
        assert!(!published.contains(&forbidden), "{forbidden} is published");
    }
    let back = actions::restore(&handle, &made.id, away.version).await?;
    assert!(!back.archived);
    Ok(())
}

#[tokio::test]
async fn a_blank_title_is_refused_by_the_database() -> Result<()> {
    let (_db, handle) = ready().await?;
    let err = actions::create(&handle, page("about", "   "))
        .await
        .expect_err("refused");
    assert_eq!(err.code, "db.invalid_value");
    assert_eq!(err.field.as_deref(), Some("title"));
    Ok(())
}

#[tokio::test]
async fn the_version_cannot_be_left_behind() -> Result<()> {
    let (_db, handle) = ready().await?;
    let created = actions::create(&handle, page("about", "About")).await?;
    let refused = handle
        .conn()
        .query("UPDATE type::record('page', $id) SET title = 'Second'")
        .bind(("id", created.id.clone()))
        .await
        .map_err(xlarge_platform::AppError::from)?
        .check();
    assert!(
        refused.is_err(),
        "a write that skips the version must be refused"
    );
    Ok(())
}

#[tokio::test]
async fn a_second_page_at_the_same_address_is_refused() -> Result<()> {
    let (_db, handle) = ready().await?;
    actions::create(&handle, page("about", "About")).await?;
    let err = actions::create(&handle, page("About", "Other"))
        .await
        .expect_err("the folded address is taken");
    assert_eq!(err.code, "website.slug_taken");
    assert_eq!(err.field.as_deref(), Some("slug"));
    Ok(())
}

#[tokio::test]
async fn a_block_of_an_unknown_kind_is_refused() -> Result<()> {
    let (_db, handle) = ready().await?;
    let made = actions::create(&handle, page("about", "About")).await?;
    let err = actions::save_blocks(
        &handle,
        BlocksSave {
            id: made.id.clone(),
            version: made.version,
            blocks: vec![BlockInput {
                kind: "script".into(),
                body: json!({}),
            }],
        },
    )
    .await
    .expect_err("not a block");
    assert_eq!(err.code, "website.bad_block");
    assert!(actions::blocks_of(&handle, &made.id).await?.is_empty());
    let saved = actions::save_blocks(
        &handle,
        BlocksSave {
            id: made.id.clone(),
            version: made.version,
            blocks: vec![BlockInput {
                kind: "heading".into(),
                body: json!({ "text": "Hello", "level": 1 }),
            }],
        },
    )
    .await?;
    let blocks = actions::blocks_of(&handle, &made.id).await?;
    assert_eq!(blocks.len(), 1);
    assert_eq!(blocks[0].kind, "heading");
    assert_eq!(saved.version, 2);
    Ok(())
}

#[tokio::test]
async fn an_unpublished_page_is_absent_from_the_sitemap_and_robots() -> Result<()> {
    let (_db, handle) = ready().await?;
    let hidden = actions::create(&handle, page("hidden", "Hidden")).await?;
    let shown = actions::create(&handle, page("shown", "Shown")).await?;
    actions::update(
        &handle,
        &shown.id,
        PageChange {
            version: shown.version,
            published: Some(true),
            ..PageChange::default()
        },
    )
    .await?;
    actions::update(
        &handle,
        &hidden.id,
        PageChange {
            version: hidden.version,
            published: Some(true),
            ..PageChange::default()
        },
    )
    .await?;
    actions::archive(&handle, &hidden.id, hidden.version + 1).await?;
    let draft = actions::create(&handle, page("draft", "Draft")).await?;
    let _ = draft;
    let paths = published::paths(&handle).await?;
    let map = published::sitemap(&paths);
    let robots = published::robots(&paths);
    assert!(map.contains("/shown"), "{map}");
    assert!(robots.contains("Allow: /shown"), "{robots}");
    assert!(!map.contains("hidden"), "{map}");
    assert!(!map.contains("draft"), "{map}");
    assert!(!robots.contains("hidden"), "{robots}");
    assert!(!robots.contains("draft"), "{robots}");
    Ok(())
}

#[tokio::test]
async fn a_bad_domain_is_refused_and_a_proved_one_is_remembered() -> Result<()> {
    crate::domain::dns();
    let (db, handle) = ready().await?;
    let tenant = TenantId::parse("acme")?;
    let err = actions::save_site(
        &Hosts::on(&db, &tenant).await?,
        &handle,
        SiteChange {
            title: "Acme".into(),
            domain: Some(Some("https://shop.example".into())),
            ..SiteChange::default()
        },
    )
    .await
    .expect_err("not a hostname");
    assert_eq!(err.code, "website.bad_domain");
    assert!(
        actions::site(&Hosts::on(&db, &tenant).await?, &handle)
            .await?
            .is_none(),
        "a refused save writes nothing"
    );

    let change = SiteChange {
        title: "Acme".into(),
        domain: Some(Some("Shop.Customer.test".into())),
        theme: Some("paper".into()),
        ..SiteChange::default()
    };
    let hosts = Hosts::on(&db, &tenant).await?;
    let first = actions::save_site(&hosts, &handle, change.clone()).await?;
    crate::domain::publish(&first);
    let again = SiteChange {
        version: Some(first.version),
        ..change
    };
    let saved = actions::save_site(&hosts, &handle, again).await?;
    assert_eq!(saved.domain.as_deref(), Some("shop.customer.test"));
    assert!(saved.domain_verified);
    assert_eq!(saved.theme, "paper");
    let named = xlarge_platform::site_host::workspace_of(&db, "shop.customer.test").await;
    assert_eq!(named.as_ref().map(TenantId::as_str), Some("acme"));

    let cleared = actions::save_site(
        &Hosts::on(&db, &tenant).await?,
        &handle,
        SiteChange {
            version: Some(saved.version),
            title: "Acme".into(),
            domain: Some(None),
            ..SiteChange::default()
        },
    )
    .await?;
    assert!(cleared.domain.is_none());
    assert!(
        xlarge_platform::site_host::workspace_of(&db, "shop.customer.test")
            .await
            .is_none()
    );
    Ok(())
}

#[tokio::test]
async fn a_menu_and_a_redirect_are_replaced_whole() -> Result<()> {
    let (_db, handle) = ready().await?;
    actions::save_menu(
        &handle,
        MenuSave {
            items: vec![
                MenuItem {
                    label: "Home".into(),
                    path: "/".into(),
                    new_window: false,
                    mega: false,
                },
                MenuItem {
                    label: "About".into(),
                    path: "/about".into(),
                    new_window: false,
                    mega: false,
                },
            ],
        },
    )
    .await?;
    actions::save_redirects(
        &handle,
        RedirectSave {
            items: vec![Redirect {
                from_path: "/old".into(),
                to_path: "/about".into(),
                permanent: true,
                status: 0,
            }],
        },
    )
    .await?;
    let hop = published::redirect_of(&handle, "/old").await?;
    assert_eq!(hop.expect("a hop").to_path, "/about");
    assert!(published::redirect_of(&handle, "/missing").await?.is_none());
    Ok(())
}

fn menu_item(label: &str, path: &str) -> MenuItem {
    MenuItem {
        label: label.into(),
        path: path.into(),
        new_window: false,
        mega: false,
    }
}

/// A menu address is a path on this site or an http(s) URL. A script scheme
/// is drawn as `href`, so it is refused before the old menu is replaced.
#[tokio::test]
async fn a_menu_path_is_a_site_path_or_an_http_address() -> Result<()> {
    let (_db, handle) = ready().await?;
    actions::save_menu(
        &handle,
        MenuSave {
            items: vec![menu_item("Home", "/")],
        },
    )
    .await?;
    for path in [
        "javascript:alert(1)",
        "JavaScript:alert(1)",
        "//evil.example",
        "shop",
        "",
    ] {
        let err = actions::save_menu(
            &handle,
            MenuSave {
                items: vec![menu_item("Bad", path)],
            },
        )
        .await
        .expect_err(path);
        assert_eq!(err.code, "website.bad_path", "{path}");
        assert_eq!(err.field.as_deref(), Some("path"));
    }
    let kept = actions::menu(&handle).await?;
    assert_eq!(kept.len(), 1);
    assert_eq!(kept[0].path, "/");
    actions::save_menu(
        &handle,
        MenuSave {
            items: vec![
                menu_item("Shop", "/shop"),
                menu_item("Web", "https://example.com/a"),
                menu_item("Plain", "http://example.com/a"),
            ],
        },
    )
    .await?;
    let menu = actions::menu(&handle).await?;
    assert_eq!(
        menu.iter()
            .map(|item| item.path.as_str())
            .collect::<Vec<_>>(),
        vec!["/shop", "https://example.com/a", "http://example.com/a"]
    );
    Ok(())
}

/// A save that fails halfway is one write. The menu, the redirects and the
/// blocks that were there stay there.
#[tokio::test]
async fn a_failed_replace_keeps_what_was_there() -> Result<()> {
    let (_db, handle) = ready().await?;
    actions::save_menu(
        &handle,
        MenuSave {
            items: vec![menu_item("Home", "/")],
        },
    )
    .await?;
    let menu_err = actions::save_menu(
        &handle,
        MenuSave {
            items: vec![menu_item("Shop", "/shop"), menu_item("   ", "/gone")],
        },
    )
    .await
    .expect_err("a blank label");
    assert_eq!(menu_err.code, "db.invalid_value");
    let menu = actions::menu(&handle).await?;
    assert_eq!(menu.len(), 1, "the old menu survives a failed save");
    assert_eq!(menu[0].label, "Home");
    assert_eq!(menu[0].path, "/");

    actions::save_redirects(
        &handle,
        RedirectSave {
            items: vec![Redirect {
                from_path: "/old".into(),
                to_path: "/".into(),
                permanent: true,
                status: 301,
            }],
        },
    )
    .await?;
    let redirect_err = actions::save_redirects(
        &handle,
        RedirectSave {
            items: vec![
                Redirect {
                    from_path: "/a".into(),
                    to_path: "/".into(),
                    permanent: true,
                    status: 301,
                },
                Redirect {
                    from_path: "/a".into(),
                    to_path: "/shop".into(),
                    permanent: false,
                    status: 302,
                },
            ],
        },
    )
    .await
    .expect_err("two redirects from one path");
    assert_eq!(redirect_err.code, "db.duplicate");
    let hop = published::redirect_of(&handle, "/old").await?;
    assert_eq!(hop.expect("the old redirect").to_path, "/");
    assert!(published::redirect_of(&handle, "/a").await?.is_none());

    let made = actions::create(&handle, page("about", "About")).await?;
    let saved = actions::save_blocks(
        &handle,
        BlocksSave {
            id: made.id.clone(),
            version: made.version,
            blocks: vec![BlockInput {
                kind: "heading".into(),
                body: json!({ "text": "Hello", "level": 1 }),
            }],
        },
    )
    .await?;
    let stale = actions::save_blocks(
        &handle,
        BlocksSave {
            id: made.id.clone(),
            version: made.version,
            blocks: vec![BlockInput {
                kind: "heading".into(),
                body: json!({ "text": "Gone", "level": 1 }),
            }],
        },
    )
    .await
    .expect_err("the version already moved");
    assert_eq!(stale.code, "website.stale");
    let blocks = actions::blocks_of(&handle, &made.id).await?;
    assert_eq!(blocks.len(), 1);
    assert_eq!(blocks[0].body["text"], "Hello");
    assert_eq!(
        actions::get(&handle, &made.id).await?.version,
        saved.version
    );
    Ok(())
}

/// The three themes are CSS variables. A heading is escaped. Rich text is
/// drawn without a script, an `on*` attribute or a `javascript:` link, and an
/// image address that is not http, https or a path on this site is left out.
#[test]
fn a_page_of_blocks_is_html_in_each_theme() {
    let dirty = "<p>Hello</p><script>alert(1)</script>\
        <a href=\"javascript:alert(1)\" onclick=\"alert(1)\">go</a>";
    let blocks = vec![
        block(
            "heading",
            json!({ "text": "<script>no</script>", "level": 1 }),
        ),
        block("richText", json!({ "html": dirty })),
        block(
            "image",
            json!({ "src": "https://cdn.example/a.png", "alt": "A photo" }),
        ),
        block(
            "image",
            json!({ "src": "javascript:alert(1)", "alt": "no" }),
        ),
        block("image", json!({ "src": "/files/a.png", "alt": "Local" })),
        block(
            "image",
            json!({ "src": "//evil.example/a.png", "alt": "no" }),
        ),
        block("productGrid", json!({})),
        block("form", json!({})),
    ];
    // turkish-on-purpose: the page's words in the Turkish reader's language are what is measured.
    for (theme, ink, language, products) in [
        ("default", "#1c1917", "en", "Products"),
        ("paper", "#3f2e22", "tr", "Ürünler"),
        ("night", "#f5f5f4", "de", "Produkte"),
        ("loud", "#1c1917", "fr", "Products"),
    ] {
        let html = xlarge_module_website::draw::page(&shown(theme, &blocks), language, None);
        let theme_name = if theme == "loud" { "default" } else { theme };
        let lang = if language == "fr" { "en" } else { language };
        assert!(
            html.contains(&format!("data-theme=\"{theme_name}\"")),
            "{theme} {html}"
        );
        assert!(html.contains(ink), "{theme} {html}");
        assert!(html.contains(&format!("lang=\"{lang}\"")), "{html}");
        assert!(
            html.contains("<h1>&lt;script&gt;no&lt;/script&gt;</h1>"),
            "{html}"
        );
        assert!(html.contains("Hello"), "{html}");
        assert!(html.contains(">go<"), "{html}");
        assert!(html.contains("https://cdn.example/a.png"), "{html}");
        assert!(html.contains("/files/a.png"), "{html}");
        assert!(!html.contains("evil.example"), "{html}");
        assert!(html.contains(products), "{html}");
        assert!(!html.contains("<script"), "{html}");
        assert!(!html.contains("javascript:"), "{html}");
        assert!(!html.contains("onclick"), "{html}");
        assert!(html.contains("@font-face"), "{html}");
        assert!(html.contains("/fonts/site.woff2"), "{html}");
        assert!(html.contains("--font:\"Site\""), "{html}");
        assert!(html.contains("--ink:"), "{html}");
        assert!(html.contains("--paper:"), "{html}");
        assert!(html.contains("--accent:"), "{html}");
        assert!(!html.contains("fonts.googleapis.com"), "{html}");
        assert!(!html.contains("fonts.gstatic.com"), "{html}");
        assert!(!html.contains("cdn.jsdelivr.net"), "{html}");
        assert!(html.contains("<title>About</title>"), "{html}");
        assert!(html.contains("content=\"The firm\""), "{html}");
        assert!(
            html.contains("href=\"https://acme.example/about\""),
            "{html}"
        );
        assert!(html.contains("hreflang=\"de\""), "{html}");
        assert!(html.contains("href=\"/en/about\""), "{html}");
        assert!(html.contains("href=\"/tr/about\""), "{html}");
        assert!(html.contains("href=\"/de/about\""), "{html}");
        assert!(html.contains("hreflang=\"en\""), "{html}");
        assert!(html.contains("hreflang=\"tr\""), "{html}");
    }
}

fn block(kind: &str, body: serde_json::Value) -> Block {
    Block {
        id: kind.to_string(),
        position: 0,
        kind: kind.to_string(),
        body,
    }
}

fn shown(theme: &str, blocks: &[Block]) -> published::Shown {
    published::Shown {
        theme: theme.to_string(),
        page: WebPage {
            id: "page".into(),
            slug: "about".into(),
            title: "About".into(),
            description: Some("The firm".into()),
            canonical: Some("https://acme.example/about".into()),
            hreflang: Some(vec![LangHref {
                lang: "de".into(),
                href: "https://acme.example/de/about".into(),
            }]),
            published: true,
            noindex: false,
            archived: false,
            version: 2,
        },
        blocks: blocks.to_vec(),
    }
}

/// Rich text is stored clean. A draft is not drawn. A published page is.
#[tokio::test]
async fn rich_text_is_stored_clean_and_only_a_published_page_is_drawn() -> Result<()> {
    let (_db, handle) = ready().await?;
    let draft = actions::create(&handle, page("draft", "Draft")).await?;
    actions::save_blocks(
        &handle,
        BlocksSave {
            id: draft.id.clone(),
            version: draft.version,
            blocks: vec![BlockInput {
                kind: "heading".into(),
                body: json!({ "text": "Secret", "level": 1 }),
            }],
        },
    )
    .await?;
    assert!(published::shown(&handle, "/draft").await?.is_none());

    let about = actions::create(&handle, page("about", "About")).await?;
    let dirty = "<p>Hello</p><script>alert(1)</script>\
        <img src=\"x\" onerror=\"alert(1)\">\
        <a href=\"javascript:alert(1)\" onclick=\"alert(1)\">go</a>";
    let saved = actions::save_blocks(
        &handle,
        BlocksSave {
            id: about.id.clone(),
            version: about.version,
            blocks: vec![BlockInput {
                kind: "richText".into(),
                body: json!({ "html": dirty }),
            }],
        },
    )
    .await?;
    let stored = actions::blocks_of(&handle, &about.id).await?;
    let kept = stored[0]
        .body
        .get("html")
        .and_then(serde_json::Value::as_str)
        .unwrap_or("");
    assert!(kept.contains("Hello"), "{kept}");
    assert!(kept.contains("go"), "{kept}");
    assert!(!kept.to_ascii_lowercase().contains("<script"), "{kept}");
    assert!(!kept.to_ascii_lowercase().contains("onerror"), "{kept}");
    assert!(!kept.to_ascii_lowercase().contains("onclick"), "{kept}");
    assert!(!kept.to_ascii_lowercase().contains("javascript:"), "{kept}");

    actions::update(
        &handle,
        &about.id,
        PageChange {
            version: saved.version,
            published: Some(true),
            ..PageChange::default()
        },
    )
    .await?;
    let shown = published::shown(&handle, "/about")
        .await?
        .expect("published");
    let html = xlarge_module_website::draw::page(&shown, "en", None);
    assert!(html.contains("Hello"), "{html}");
    assert!(!html.contains("<script"), "{html}");
    assert!(!html.contains("javascript:"), "{html}");
    Ok(())
}

/// The read API lists published pages and the menu, and one published page.
/// A draft and an archived page are absent. Rich text is cleaned on the way out.
#[tokio::test]
async fn the_read_api_names_only_a_published_page() -> Result<()> {
    let (_db, handle) = ready().await?;
    actions::create(&handle, page("hidden", "Hidden")).await?;
    let about = actions::create(&handle, page("about", "About")).await?;
    let saved = actions::save_blocks(
        &handle,
        BlocksSave {
            id: about.id.clone(),
            version: about.version,
            blocks: vec![BlockInput {
                kind: "heading".into(),
                body: json!({ "text": "Welcome", "level": 1 }),
            }],
        },
    )
    .await?;
    actions::update(
        &handle,
        &about.id,
        PageChange {
            version: saved.version,
            published: Some(true),
            ..PageChange::default()
        },
    )
    .await?;
    let old = actions::create(&handle, page("old", "Old")).await?;
    let published_old = actions::update(
        &handle,
        &old.id,
        PageChange {
            version: old.version,
            published: Some(true),
            ..PageChange::default()
        },
    )
    .await?;
    actions::archive(&handle, &old.id, published_old.version).await?;
    actions::save_menu(
        &handle,
        MenuSave {
            items: vec![MenuItem {
                label: "About".into(),
                path: "/about".into(),
                new_window: false,
                mega: false,
            }],
        },
    )
    .await?;

    let site = published::site(&handle).await?;
    assert_eq!(site.pages.len(), 1);
    assert_eq!(site.pages[0].slug, "about");
    assert_eq!(site.pages[0].path, "/about");
    assert_eq!(site.menu.len(), 1);
    assert_eq!(site.menu[0].path, "/about");

    let reading = published::reading(&handle, "/about")
        .await?
        .expect("the published page");
    assert_eq!(reading.page.title, "About");
    assert_eq!(reading.blocks.len(), 1);
    assert_eq!(reading.blocks[0].body["text"], "Welcome");
    assert!(published::reading(&handle, "/hidden").await?.is_none());
    assert!(published::reading(&handle, "/old").await?.is_none());

    let dirty = published::public_body(
        "richText",
        &json!({"html": "<p>Hello</p><script>alert(1)</script><a href=\"javascript:go\">go</a>"}),
    );
    let html = dirty["html"].as_str().expect("html");
    assert!(html.contains("Hello"), "{html}");
    assert!(html.contains("go"), "{html}");
    assert!(!html.to_ascii_lowercase().contains("<script"), "{html}");
    assert!(!html.to_ascii_lowercase().contains("javascript:"), "{html}");
    Ok(())
}

/// The sum is kept in this process. Adding the token's own bytes is not it.
#[test]
fn the_captcha_sum_is_not_the_token_bytes() {
    let mut derived = 0;
    for _ in 0..32 {
        let puzzle = xlarge_module_website::captcha::issue();
        assert!((2..=9).contains(&puzzle.left) && (2..=9).contains(&puzzle.right));
        let bytes = puzzle.token.as_bytes();
        let guess = u16::from(2 + bytes.first().copied().unwrap_or(0) % 8)
            + u16::from(2 + bytes.get(1).copied().unwrap_or(0) % 8);
        if xlarge_module_website::captcha::accepts(&puzzle.token, &guess.to_string()) {
            derived += 1;
        }
    }
    assert!(
        derived < 8,
        "the sum is still a function of the token ({derived} of 32)"
    );
    let puzzle = xlarge_module_website::captcha::issue();
    assert!(xlarge_module_website::captcha::accepts(
        &puzzle.token,
        &(puzzle.left + puzzle.right).to_string()
    ));
}

/// A form block is the contact form. The sum is ours. The page names no
/// captcha service and carries no script.
#[test]
fn a_form_block_is_our_inquiry_form() {
    let puzzle = xlarge_module_website::captcha::issue();
    let sum = (puzzle.left + puzzle.right).to_string();
    assert!(
        xlarge_module_website::captcha::accepts(&puzzle.token, &sum),
        "the sum is accepted once"
    );
    assert!(
        !xlarge_module_website::captcha::accepts(&puzzle.token, &sum),
        "the same token does not send twice"
    );
    let wrong = xlarge_module_website::captcha::issue();
    assert!(!xlarge_module_website::captcha::accepts(&wrong.token, "0"));
    assert!(!xlarge_module_website::captcha::accepts(
        &wrong.token,
        &(wrong.left + wrong.right).to_string()
    ));
    assert!(!xlarge_module_website::captcha::accepts("missing", "4"));

    let puzzle = xlarge_module_website::captcha::issue();
    // turkish-on-purpose: the form's words in the Turkish reader's language are what is measured.
    for (language, name, ask_bit) in [
        ("en", "Your name", "plus"),
        ("tr", "Adınız", "artı"),
        ("de", "Ihr Name", "plus"),
    ] {
        let html = xlarge_module_website::draw::page(
            &shown("default", &[block("form", json!({}))]),
            language,
            Some(&puzzle),
        );
        let ask =
            xlarge_module_website::draw::captcha_question(language, puzzle.left, puzzle.right);
        assert!(
            html.contains("action=\"/form/inquiry\""),
            "{language} {html}"
        );
        assert!(html.contains("name=\"captcha\""), "{html}");
        assert!(html.contains("name=\"captcha_token\""), "{html}");
        assert!(html.contains(&puzzle.token), "{html}");
        assert!(html.contains(&ask), "{ask} {html}");
        assert!(html.contains(ask_bit), "{html}");
        assert!(html.contains(name), "{html}");
        assert!(html.contains("name=\"name\""), "{html}");
        assert!(html.contains("name=\"email\""), "{html}");
        assert!(html.contains("name=\"message\""), "{html}");
        assert!(!html.contains("<script"), "{html}");
        assert!(!html.contains("recaptcha"), "{html}");
        assert!(!html.contains("turnstile"), "{html}");
        assert!(!html.contains("hcaptcha"), "{html}");
        assert!(!html.contains("google.com"), "{html}");
        assert!(!html.contains("gstatic.com"), "{html}");
    }
}

/// A published page is also read under `/en`, `/tr` and `/de`; a bare path is
/// the one the site moves from, and a draft is not moved to (spec 179).
#[tokio::test]
async fn a_page_is_read_under_each_language_prefix() -> Result<()> {
    let (_db, handle) = ready().await?;
    let made = actions::create(&handle, page("about", "About")).await?;
    actions::update(
        &handle,
        &made.id,
        PageChange {
            version: made.version,
            published: Some(true),
            ..PageChange::default()
        },
    )
    .await?;
    for path in ["/en/about", "/tr/about", "/de/about"] {
        let shown = published::shown(&handle, path).await?.expect(path);
        assert_eq!(shown.page.slug, "about");
    }
    assert_eq!(
        published::language_of("/tr/about"),
        Some(("tr", "/about".into()))
    );
    assert_eq!(published::language_of("/tr"), Some(("tr", "/".into())));
    assert_eq!(published::language_of("/about"), None);
    assert!(published::is_page(&handle, "/about").await?);
    assert!(!published::is_page(&handle, "/en/about").await?);
    let paths = published::paths(&handle).await?;
    assert!(paths.contains(&"/about".to_string()), "{paths:?}");
    assert!(paths.contains(&"/en/about".to_string()), "{paths:?}");
    assert!(paths.contains(&"/de/about".to_string()), "{paths:?}");
    Ok(())
}

/// A partner page and a customer reference are public only when the workspace
/// published them (spec 178, B18/B19).
#[tokio::test]
async fn a_partner_and_a_reference_are_public_only_when_published() -> Result<()> {
    let (_db, handle) = ready().await?;
    let partner = xlarge_module_website::showcase::save_partner(
        &handle,
        xlarge_module_website::model::PartnerSave {
            name: "Acme".into(),
            slug: "acme".into(),
            published: Some(true),
            ..xlarge_module_website::model::PartnerSave::default()
        },
    )
    .await?;
    assert!(partner.published);
    let draft = xlarge_module_website::showcase::save_partner(
        &handle,
        xlarge_module_website::model::PartnerSave {
            name: "Hidden".into(),
            slug: "hidden".into(),
            ..xlarge_module_website::model::PartnerSave::default()
        },
    )
    .await?;
    assert!(!draft.published);
    assert!(
        xlarge_module_website::showcase::public_partner(&handle, "acme")
            .await?
            .is_some()
    );
    assert!(
        xlarge_module_website::showcase::public_partner(&handle, "hidden")
            .await?
            .is_none()
    );
    let reference = xlarge_module_website::showcase::save_reference(
        &handle,
        xlarge_module_website::model::ReferenceSave {
            name: "Beta".into(),
            slug: "beta".into(),
            quote: "They were quick.".into(),
            published: Some(true),
            ..xlarge_module_website::model::ReferenceSave::default()
        },
    )
    .await?;
    assert_eq!(reference.quote, "They were quick.");
    let public = xlarge_module_website::showcase::public_references(&handle).await?;
    assert_eq!(public.len(), 1);
    let paths = published::paths(&handle).await?;
    assert!(paths.contains(&"/partners".to_string()), "{paths:?}");
    assert!(paths.contains(&"/partners/acme".to_string()), "{paths:?}");
    assert!(paths.contains(&"/references".to_string()), "{paths:?}");
    Ok(())
}

#[tokio::test]
async fn every_screen_this_module_ships_is_drawable() -> Result<()> {
    for (name, text) in xlarge_module_website::SURFACES {
        let def = xlarge_catalog::SurfaceDef::parse(text).expect("parses");
        assert_eq!(def.surface, name);
        def.validate().unwrap_or_else(|err| panic!("{name}: {err}"));
    }
    Ok(())
}
