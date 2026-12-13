//! A short link counts its opens and stores nothing of who opened it (spec 178).

use std::path::Path;

use xlarge_platform::db::{Db, Handle, TenantId};
use xlarge_platform::error::Result;
use xlarge_platform::identity;
use xlarge_platform::links::{self, NewLink};
use xlarge_platform::page::Page;

async fn ready() -> Result<Handle> {
    let db = Db::in_memory().await?;
    let handle = db.tenant(&TenantId::parse("acme")?).await?;
    identity::migrate(&handle).await?;
    Ok(handle)
}

fn link(url: &str, title: Option<&str>) -> NewLink {
    NewLink {
        url: url.into(),
        title: title.map(str::to_string),
        source: None,
        medium: None,
        campaign: None,
    }
}

#[tokio::test]
async fn two_opens_count_as_two_and_an_unknown_code_counts_nothing() -> Result<()> {
    let handle = ready().await?;
    let made = links::create(&handle, link("https://example.com/a", Some("Offer"))).await?;
    assert_eq!(made.clicks, 0);
    assert_eq!(made.code.len(), 8);
    assert_eq!(made.title.as_deref(), Some("Offer"));

    assert_eq!(
        links::open(&handle, &made.code).await?.as_deref(),
        Some("https://example.com/a")
    );
    assert_eq!(
        links::open(&handle, &made.code.to_ascii_uppercase())
            .await?
            .as_deref(),
        Some("https://example.com/a")
    );
    assert_eq!(links::open(&handle, "no-such").await?, None);

    let listed = links::list(&handle, &Page::default()).await?;
    assert_eq!(listed.rows.len(), 1);
    assert_eq!(listed.rows[0].clicks, 2);
    Ok(())
}

#[tokio::test]
async fn a_link_must_be_a_web_address() -> Result<()> {
    let handle = ready().await?;
    for bad in [
        "javascript:alert(1)",
        "notaurl",
        "file:///etc/passwd",
        "https://user:secret@example.com/a",
        "",
        "https://",
    ] {
        let err = links::create(&handle, link(bad, None))
            .await
            .expect_err(bad);
        assert_eq!(err.code, "links.not_a_web_address", "{bad}");
        assert_eq!(err.field.as_deref(), Some("url"));
    }
    let kept = links::create(&handle, link("http://example.com/a?b=1", Some("   "))).await?;
    assert!(kept.title.is_none());
    assert_eq!(
        links::open(&handle, &kept.code).await?.as_deref(),
        Some("http://example.com/a?b=1")
    );
    Ok(())
}

#[tokio::test]
async fn a_campaign_link_opens_with_its_source_and_still_counts() -> Result<()> {
    let handle = ready().await?;
    let made = links::create(
        &handle,
        NewLink {
            url: "https://example.com/a?b=1#offer".into(),
            title: None,
            source: Some("newsletter".into()),
            medium: Some("e mail".into()),
            campaign: Some("spring".into()),
        },
    )
    .await?;
    assert_eq!(
        links::open(&handle, &made.code).await?.as_deref(),
        Some(
            "https://example.com/a?b=1&utm_source=newsletter&utm_medium=e%20mail&utm_campaign=spring#offer"
        )
    );
    let listed = links::list(&handle, &Page::default()).await?;
    assert_eq!(listed.rows[0].clicks, 1);
    assert_eq!(listed.rows[0].source.as_deref(), Some("newsletter"));
    Ok(())
}

#[test]
fn the_table_keeps_a_count_and_no_visitor() {
    let schema = identity::SCHEMA;
    let start = schema
        .find("DEFINE TABLE OVERWRITE short_link")
        .expect("short_link");
    let rest = &schema[start..];
    let end = rest
        .find("\n-- recompute")
        .expect("the table sits above recompute");
    let table = rest[..end].to_ascii_lowercase();
    assert!(table.contains("permissions for select full"), "{table}");
    assert!(table.contains("clicks"));
    assert!(!table.contains("define field overwrite ip"));
    for word in ["peer", "visitor", "user_agent", "remote_addr", "forwarded"] {
        assert!(!table.contains(word), "{word} in {table}");
    }
}

#[test]
fn the_public_opener_is_not_given_the_connection() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../apps/server/src/short_link.rs");
    let source =
        std::fs::read_to_string(&path).unwrap_or_else(|err| panic!("{}: {err}", path.display()));
    for word in ["ConnectInfo", "SocketAddr", "client_header", "x-forwarded"] {
        assert!(!source.contains(word), "{word} is named in the opener");
    }
}
