//! A mail from the same blocks as a page (spec 179). Preview, then save.

use serde_json::json;
use xlarge_module_website::draw;
use xlarge_module_website::mail;
use xlarge_module_website::model::{BlockInput, MailChange, MailDraft, NewMail};
use xlarge_platform::db::{Db, Handle, TenantId};
use xlarge_platform::error::Result;

fn blocks() -> Vec<BlockInput> {
    vec![
        BlockInput {
            kind: "heading".into(),
            body: json!({ "text": "Hello", "level": 1 }),
        },
        BlockInput {
            kind: "richText".into(),
            body: json!({ "html": "<p>Welcome</p><script>alert(1)</script>" }),
        },
        BlockInput {
            kind: "image".into(),
            body: json!({ "src": "https://example.com/a.png", "alt": "A" }),
        },
        BlockInput {
            kind: "image".into(),
            body: json!({ "src": "javascript:alert(1)", "alt": "no" }),
        },
        BlockInput {
            kind: "productGrid".into(),
            body: json!({}),
        },
        BlockInput {
            kind: "form".into(),
            body: json!({}),
        },
    ]
}

#[test]
fn the_same_blocks_become_mail_safe_html() {
    let page = draw::mail_document("en", &blocks());
    assert!(page.contains("Hello"), "{page}");
    assert!(page.contains("Welcome"), "{page}");
    assert!(page.contains("https://example.com/a.png"), "{page}");
    assert!(page.contains("Products"), "{page}");
    assert!(page.contains("A message"), "{page}");
    assert!(page.contains("role=\"presentation\""), "{page}");
    assert!(!page.contains("<script"), "{page}");
    assert!(!page.contains("<style"), "{page}");
    assert!(!page.contains("<form"), "{page}");
    assert!(!page.contains("javascript:"), "{page}");
    let turkish = draw::mail_document(
        "tr",
        &[BlockInput {
            kind: "productGrid".into(),
            body: json!({}),
        }],
    );
    assert!(
        turkish.contains("Ürünler") || turkish.contains("lang=\"tr\""),
        "{turkish}"
    );
}

#[tokio::test]
async fn a_template_is_saved_and_its_preview_is_the_mail() -> Result<()> {
    let db = Db::in_memory().await?;
    xlarge_platform::tenant::migrate(&db).await?;
    let handle: Handle = db.tenant(&TenantId::parse("acme")?).await?;
    xlarge_platform::identity::migrate(&handle).await?;
    xlarge_module_website::migrate(&handle).await?;

    let blank = mail::create(
        &handle,
        NewMail {
            name: "  ".into(),
            language: String::new(),
            theme: "plain".into(),
            blocks: vec![],
        },
    )
    .await
    .expect_err("a name");
    assert_eq!(blank.code, "website.blank");

    let language = mail::preview(MailDraft {
        language: "fr".into(),
        blocks: vec![],
    })
    .expect_err("a language");
    assert_eq!(language.code, "website.mail.bad_language");

    let kind = mail::preview(MailDraft {
        language: String::new(),
        blocks: vec![BlockInput {
            kind: "video".into(),
            body: json!({}),
        }],
    })
    .expect_err("a kind");
    assert_eq!(kind.code, "website.bad_block");

    let draft = mail::preview(MailDraft {
        language: "en".into(),
        blocks: blocks(),
    })?;
    assert!(draft.html.contains("Hello"));
    assert!(!draft.html.contains("<script"));

    let saved = mail::create(
        &handle,
        NewMail {
            name: " Welcome ".into(),
            language: "tr".into(),
            theme: "newsletter".into(),
            blocks: blocks(),
        },
    )
    .await?;
    assert_eq!(saved.template.name, "Welcome");
    assert_eq!(saved.template.language, "tr");
    assert_eq!(saved.template.theme, "newsletter");
    assert_eq!(saved.blocks.len(), 6);
    assert!(saved.html.contains("Hello"), "{}", saved.html);
    assert!(!saved.html.contains("<script"), "{}", saved.html);
    let stored = &saved.blocks[1].body["html"].as_str().expect("html");
    assert!(!stored.contains("<script"), "{stored}");

    let again = mail::get(&handle, &saved.template.id).await?;
    assert_eq!(again.html, saved.html);

    let changed = mail::update(
        &handle,
        MailChange {
            id: saved.template.id.clone(),
            version: saved.template.version,
            name: Some("Hello mail".into()),
            language: None,
            theme: None,
            blocks: None,
        },
    )
    .await?;
    assert_eq!(changed.template.name, "Hello mail");
    assert_eq!(changed.template.theme, "newsletter");
    assert_eq!(changed.template.language, "tr");
    assert_eq!(changed.blocks.len(), 6);
    for theme in ["plain", "announcement"] {
        let saved = mail::create(
            &handle,
            NewMail {
                name: theme.into(),
                language: "de".into(),
                theme: theme.into(),
                blocks: vec![],
            },
        )
        .await?;
        assert_eq!(saved.template.theme, theme);
    }
    let bad = mail::create(
        &handle,
        NewMail {
            name: "Fancy".into(),
            language: "en".into(),
            theme: "fancy".into(),
            blocks: vec![],
        },
    )
    .await
    .expect_err("a theme");
    assert_eq!(bad.code, "website.mail.bad_theme");
    let stale = mail::update(
        &handle,
        MailChange {
            id: saved.template.id.clone(),
            version: saved.template.version,
            name: Some("Too late".into()),
            language: None,
            theme: None,
            blocks: None,
        },
    )
    .await
    .expect_err("stale");
    assert_eq!(stale.code, "website.stale");
    Ok(())
}

/// The block designer offers three ready themes, plain in every language, and
/// each saves as its own theme (gap B36).
#[tokio::test]
async fn three_ready_themes_are_offered_and_kept() -> Result<()> {
    let themes = mail::themes("en");
    assert_eq!(
        themes
            .iter()
            .map(|theme| theme.key.as_str())
            .collect::<Vec<_>>(),
        vec!["plain", "newsletter", "announcement"]
    );
    for theme in &themes {
        assert!(!theme.name.is_empty());
        assert!(!theme.blocks.is_empty());
        for block in &theme.blocks {
            assert!(
                matches!(block.kind.as_str(), "heading" | "richText" | "image"),
                "{}",
                block.kind
            );
        }
    }
    let turkish = mail::themes("tr");
    assert_eq!(turkish[0].key, "plain");
    assert_ne!(turkish[0].name, themes[0].name);
    let german = mail::themes("de");
    assert_eq!(german[0].key, "plain");
    assert_ne!(german[0].name, themes[0].name);
    assert_eq!(german[2].key, "announcement");
    assert_ne!(german[2].name, themes[2].name);
    Ok(())
}
