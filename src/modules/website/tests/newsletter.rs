//! A subscribe block, a confirm mail, and a stop link (spec 179). Consent
//! keeps the source and the time. The link itself is not stored.

use serde_json::json;
use xlarge_module_website::actions;
use xlarge_module_website::draw;
use xlarge_module_website::model::{Block, BlockInput, BlocksSave, NewPage, Page};
use xlarge_module_website::newsletter::{self, Asked};
use xlarge_module_website::published::{Shown, path_of};
use xlarge_platform::context::Ctx;
use xlarge_platform::db::{Db, TenantId};
use xlarge_platform::error::Result;
use xlarge_platform::files::Store;
use xlarge_platform::identity::digest_of;

fn shown(slug: &str) -> Shown {
    Shown {
        theme: "default".into(),
        page: Page {
            id: "page".into(),
            slug: slug.into(),
            title: "News".into(),
            description: None,
            canonical: None,
            hreflang: None,
            published: true,
            noindex: false,
            archived: false,
            version: 1,
        },
        blocks: vec![Block {
            id: "block".into(),
            position: 0,
            kind: "subscribe".into(),
            body: json!({}),
        }],
    }
}

#[test]
fn the_subscribe_block_posts_the_page_and_the_mail_has_no_form() {
    let page = draw::page(&shown("news"), "de", None);
    assert!(page.contains("action=\"/newsletter/subscribe\""), "{page}");
    assert!(page.contains("type=\"email\""), "{page}");
    assert!(
        page.contains(&format!("value=\"{}\"", path_of("news"))),
        "{page}"
    );
    assert!(page.contains("Abonnieren"), "{page}");
    let home = draw::page(&shown(""), "tr", None);
    assert!(home.contains("value=\"/\""), "{home}");
    assert!(home.contains("Abone ol"), "{home}");
    let mail = draw::mail_document(
        "en",
        &[BlockInput {
            kind: "subscribe".into(),
            body: json!({}),
        }],
    );
    assert!(mail.contains("Subscribe with your e-mail."), "{mail}");
    assert!(!mail.contains("<form"), "{mail}");
    let gate = draw::newsletter_gate(
        "default",
        "en",
        "/newsletter/confirm",
        "abc",
        "website.newsletter.confirm_title",
        "website.newsletter.confirm_button",
    );
    assert!(gate.contains("action=\"/newsletter/confirm\""), "{gate}");
    assert!(gate.contains("value=\"abc\""), "{gate}");
    assert!(!gate.contains("javascript:"), "{gate}");
}

async fn ready() -> Result<(Db, Ctx)> {
    let db = Db::in_memory().await?;
    xlarge_platform::tenant::create(
        &db,
        xlarge_platform::tenant::NewTenant {
            key: "acme".into(),
            name: "Acme".into(),
            timezone: None,
            base_currency: None,
            state: None,
        },
    )
    .await?;
    let handle = db.tenant(&TenantId::parse("acme")?).await?;
    xlarge_platform::identity::migrate(&handle).await?;
    xlarge_module_website::migrate(&handle).await?;
    let ctx = Ctx::system(&db, &Store::in_memory(), "acme").await?;
    Ok((db, ctx))
}

async fn letters(ctx: &Ctx) -> Result<Vec<String>> {
    let mut response = ctx
        .handle()
        .conn()
        .query("SELECT body FROM mail WHERE kind = 'newsletter' ORDER BY created_at")
        .await
        .map_err(xlarge_platform::error::AppError::from)?;
    let rows: Vec<serde_json::Value> = response.take(0)?;
    Ok(rows
        .iter()
        .filter_map(|row| row.get("body").and_then(|body| body.as_str()))
        .map(str::to_string)
        .collect())
}

fn link_secret(body: &str, door: &str) -> String {
    let mark = format!("/newsletter/{door}?t=");
    body.split(&mark)
        .nth(1)
        .and_then(|rest| rest.split_whitespace().next())
        .expect("a link")
        .to_string()
}

async fn row(ctx: &Ctx, id: &str) -> Result<serde_json::Value> {
    let mut response = ctx
        .handle()
        .conn()
        .query(
            "SELECT email, status, source, confirmed_at, unsubscribed_at, confirm_kept, stop_kept
             FROM type::record('subscriber', $id)",
        )
        .bind(("id", id.to_string()))
        .await
        .map_err(xlarge_platform::error::AppError::from)?;
    let rows: Vec<serde_json::Value> = response.take(0)?;
    Ok(rows.into_iter().next().unwrap_or_else(|| json!({})))
}

/// A day goes by for this address's last ask.
async fn asked_long_ago(ctx: &Ctx, id: &str) -> Result<()> {
    ctx.handle()
        .conn()
        .query("UPDATE type::record('subscriber', $id) SET requested_at = time::now() - 2d")
        .bind(("id", id.to_string()))
        .await
        .map_err(xlarge_platform::error::AppError::from)?
        .check()
        .map_err(xlarge_platform::error::AppError::from)?;
    Ok(())
}

#[tokio::test]
async fn a_confirm_link_records_consent_and_a_stop_link_ends_it() -> Result<()> {
    let (_db, ctx) = ready().await?;
    let page = actions::create(
        ctx.handle(),
        NewPage {
            slug: "news".into(),
            title: "News".into(),
        },
    )
    .await?;
    actions::save_blocks(
        ctx.handle(),
        BlocksSave {
            id: page.id,
            version: page.version,
            blocks: vec![BlockInput {
                kind: "subscribe".into(),
                body: json!({}),
            }],
        },
    )
    .await?;

    let blank = newsletter::subscribe(&ctx, "  ", "/news", "https://acme.example", "en")
        .await
        .expect_err("an address");
    assert_eq!(blank.code, "field.not_an_email");
    let source = newsletter::subscribe(&ctx, "ada@example.com", "  ", "https://acme.example", "en")
        .await
        .expect_err("a source");
    assert_eq!(source.code, "website.blank");
    let base = newsletter::subscribe(
        &ctx,
        "ada@example.com",
        "/news",
        "javascript:alert(1)",
        "en",
    )
    .await
    .expect_err("a base");
    assert_eq!(base.code, "website.newsletter.bad_base");

    let asked = newsletter::subscribe(
        &ctx,
        " Ada@Example.com ",
        "/news",
        "https://acme.example/",
        "tr",
    )
    .await?;
    let Asked::Pending(consent) = asked else {
        panic!("pending");
    };
    assert_eq!(consent.status, "pending");
    assert_eq!(consent.source, "/news");
    let stored = row(&ctx, &consent.id).await?;
    assert_eq!(stored["email"], "Ada@Example.com");
    assert!(stored["confirmed_at"].is_null(), "{stored}");
    let bodies = letters(&ctx).await?;
    assert_eq!(bodies.len(), 1);
    let turkish = draw::word("tr", "website.newsletter.confirm_line");
    let lead = turkish.split("{link}").next().unwrap_or_default();
    assert!(
        !lead.is_empty() && bodies[0].contains(lead),
        "{}",
        bodies[0]
    );
    let confirm = link_secret(&bodies[0], "confirm");
    let stop = link_secret(&bodies[0], "stop");
    assert_ne!(confirm, stop);
    assert!(!stored.to_string().contains(&confirm), "{stored}");
    assert!(!stored.to_string().contains(&stop), "{stored}");
    assert_eq!(stored["confirm_kept"], digest_of(&confirm));
    assert_eq!(stored["stop_kept"], digest_of(&stop));

    asked_long_ago(&ctx, &consent.id).await?;
    let again = newsletter::subscribe(
        &ctx,
        "ada@example.com",
        "/other",
        "https://acme.example",
        "en",
    )
    .await?;
    let Asked::Pending(consent) = again else {
        panic!("still pending");
    };
    assert_eq!(letters(&ctx).await?.len(), 2);

    let confirmed = newsletter::confirm(&ctx, &confirm)
        .await
        .expect_err("old link");
    assert_eq!(confirmed.code, "website.not_found");
    let fresh = letters(&ctx).await?;
    let confirm = link_secret(fresh.last().expect("mail"), "confirm");
    let stop = link_secret(fresh.last().expect("mail"), "stop");
    let confirmed = newsletter::confirm(&ctx, &confirm).await?;
    assert_eq!(confirmed.status, "confirmed");
    assert_eq!(confirmed.source, "/other");
    let stored = row(&ctx, &consent.id).await?;
    assert!(!stored["confirmed_at"].is_null(), "{stored}");
    let first_time = stored["confirmed_at"].clone();
    let confirmed = newsletter::confirm(&ctx, &confirm).await?;
    assert_eq!(confirmed.status, "confirmed");
    assert_eq!(row(&ctx, &consent.id).await?["confirmed_at"], first_time);

    let already = newsletter::subscribe(
        &ctx,
        "ADA@example.com",
        "/later",
        "https://acme.example",
        "en",
    )
    .await?;
    assert!(matches!(already, Asked::Already(_)));
    assert_eq!(letters(&ctx).await?.len(), 2);
    assert_eq!(row(&ctx, &consent.id).await?["source"], "/other");

    let stopped = newsletter::stop(&ctx, &stop).await?;
    assert_eq!(stopped.status, "unsubscribed");
    let stored = row(&ctx, &consent.id).await?;
    assert!(!stored["unsubscribed_at"].is_null(), "{stored}");
    assert_eq!(stored["confirmed_at"], first_time);
    assert_eq!(stored["source"], "/other");
    let stopped = newsletter::stop(&ctx, &stop).await?;
    assert_eq!(stopped.status, "unsubscribed");
    let closed = newsletter::confirm(&ctx, &confirm)
        .await
        .expect_err("closed");
    assert_eq!(closed.code, "website.newsletter.closed");

    asked_long_ago(&ctx, &consent.id).await?;
    let asked = newsletter::subscribe(
        &ctx,
        "ada@example.com",
        "/back",
        "https://acme.example",
        "de",
    )
    .await?;
    let Asked::Pending(consent) = asked else {
        panic!("asked again");
    };
    assert_eq!(consent.source, "/back");
    assert_eq!(letters(&ctx).await?.len(), 3);
    let gone = newsletter::confirm(&ctx, &confirm)
        .await
        .expect_err("rotated");
    assert_eq!(gone.code, "website.not_found");
    let body = letters(&ctx).await?.pop().expect("the new mail");
    assert!(body.contains("Bestätigen Sie diese Adresse"), "{body}");
    let confirm = link_secret(&body, "confirm");
    let confirmed = newsletter::confirm(&ctx, &confirm).await?;
    assert_eq!(confirmed.status, "confirmed");
    let stored = row(&ctx, &consent.id).await?;
    assert_ne!(stored["confirmed_at"], first_time);
    assert!(stored["unsubscribed_at"].is_null(), "{stored}");
    let tampered = format!("{confirm}a");
    let missing = newsletter::confirm(&ctx, &tampered)
        .await
        .expect_err("tampered");
    assert_eq!(missing.code, "website.not_found");
    Ok(())
}

/// A stranger cannot mail an address again and again: one confirm
/// mail a day to an address, while it is pending and after a stop too.
#[tokio::test]
async fn an_address_is_mailed_once_a_day_also_after_a_stop() -> Result<()> {
    let (_db, ctx) = ready().await?;
    let base = "https://acme.example";
    let first = newsletter::subscribe(&ctx, "ada@example.com", "/news", base, "en").await?;
    let Asked::Pending(consent) = first else {
        panic!("pending");
    };
    for _ in 0..5 {
        let again = newsletter::subscribe(&ctx, "ADA@example.com", "/news", base, "en").await?;
        assert!(!matches!(again, Asked::Already(_)), "{again:?}");
    }
    assert_eq!(
        letters(&ctx).await?.len(),
        1,
        "one mail a day while pending"
    );

    let stop = link_secret(&letters(&ctx).await?[0], "stop");
    newsletter::stop(&ctx, &stop).await?;
    for _ in 0..5 {
        newsletter::subscribe(&ctx, "ada@example.com", "/news", base, "en").await?;
    }
    assert_eq!(letters(&ctx).await?.len(), 1, "one mail a day after a stop");

    asked_long_ago(&ctx, &consent.id).await?;
    let asked = newsletter::subscribe(&ctx, "ada@example.com", "/back", base, "en").await?;
    assert!(matches!(asked, Asked::Pending(_)), "{asked:?}");
    assert_eq!(
        letters(&ctx).await?.len(),
        2,
        "a day later the address may ask again"
    );
    Ok(())
}
