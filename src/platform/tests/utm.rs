//! Where a lead, a quote or an order came from (spec 178).

use xlarge_platform::db::{Db, Handle, TenantId};
use xlarge_platform::error::Result;
use xlarge_platform::identity;
use xlarge_platform::utm::{self, Capture};

async fn ready() -> Result<Handle> {
    let db = Db::in_memory().await?;
    let handle = db.tenant(&TenantId::parse("acme")?).await?;
    identity::migrate(&handle).await?;
    Ok(handle)
}

fn marked() -> Capture {
    Capture {
        source: Some("newsletter".into()),
        medium: Some("email".into()),
        campaign: Some("spring".into()),
    }
}

#[tokio::test]
async fn an_empty_campaign_is_not_stored_and_a_copy_follows_the_record() -> Result<()> {
    let handle = ready().await?;
    utm::remember(&handle, "lead", "lead-1", Capture::default()).await?;
    assert!(utm::of(&handle, "lead", "lead-1").await?.is_none());
    utm::copy(&handle, "lead", "lead-1", "quote", "quote-1").await?;
    assert!(utm::of(&handle, "quote", "quote-1").await?.is_none());

    utm::remember(&handle, "lead", "lead-1", marked()).await?;
    utm::remember(&handle, "lead", "lead-1", marked()).await?;
    let kept = utm::of(&handle, "lead", "lead-1").await?.expect("kept");
    assert_eq!(kept.source.as_deref(), Some("newsletter"));
    assert_eq!(kept.medium.as_deref(), Some("email"));
    assert_eq!(kept.campaign.as_deref(), Some("spring"));

    utm::copy(&handle, "lead", "lead-1", "quote", "quote-1").await?;
    utm::copy(&handle, "quote", "quote-1", "order", "order-1").await?;
    let order = utm::of(&handle, "order", "order-1")
        .await?
        .expect("on the order");
    assert_eq!(order.campaign.as_deref(), Some("spring"));

    let rows: Vec<String> = handle
        .conn()
        .query("SELECT VALUE ref FROM record_utm WHERE kind = 'lead'")
        .await?
        .take(0)?;
    assert_eq!(rows, vec!["lead-1".to_string()]);
    Ok(())
}

#[tokio::test]
async fn a_label_that_is_too_long_or_the_wrong_kind_is_refused() -> Result<()> {
    let handle = ready().await?;
    let err = utm::remember(
        &handle,
        "lead",
        "lead-1",
        Capture {
            source: Some("x".repeat(81)),
            ..Capture::default()
        },
    )
    .await
    .expect_err("too long");
    assert_eq!(err.code, "utm.not_a_label");
    let err = utm::remember(&handle, "invoice", "lead-1", marked())
        .await
        .expect_err("kind");
    assert_eq!(err.code, "utm.unknown_kind");
    assert!(utm::of(&handle, "lead", "lead-1").await?.is_none());
    Ok(())
}

#[test]
fn the_table_is_readable_and_keeps_no_visitor() {
    let schema = identity::SCHEMA;
    let start = schema
        .find("DEFINE TABLE OVERWRITE record_utm")
        .expect("record_utm");
    // The next comment starts the next section. Later tables are not this one.
    let table = schema[start..]
        .split("\n-- ")
        .next()
        .expect("the record_utm section")
        .to_ascii_lowercase();
    assert!(table.contains("permissions for select full"), "{table}");
    for word in [
        "ip",
        "peer",
        "visitor",
        "user_agent",
        "remote_addr",
        "forwarded",
    ] {
        assert!(!table.contains(word), "{word} in {table}");
    }
}
