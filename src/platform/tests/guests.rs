//! A guest's pass (spec 032): one record, a life the product gives it and
//! never more than twelve hours, and a stream ticket that is good only while
//! the pass is.

use chrono::Duration;
use xlarge_platform::db::{Db, Handle, TenantId};
use xlarge_platform::error::Result;
use xlarge_platform::identity::{self, MOST_GUEST_HOURS};

async fn ready() -> Result<Handle> {
    let db = Db::in_memory().await?;
    let handle = db.tenant(&TenantId::parse("acme")?).await?;
    identity::migrate(&handle).await?;
    Ok(handle)
}

#[tokio::test]
async fn a_pass_is_for_one_record_and_names_the_guest_by_it() -> Result<()> {
    let handle = ready().await?;
    let pass = identity::open_guest_pass(&handle, "table_session:4F", Duration::hours(3)).await?;
    let guest = identity::authenticate(&handle, &pass.token).await?;
    assert_eq!(guest.guest.as_deref(), Some("table_session:4F"));
    assert_eq!(guest.kind, "guest");
    assert_eq!(guest.user, format!("guest:{}@table_session:4F", pass.pass));
    assert!(guest.portal.is_none() && guest.email.is_empty());
    Ok(())
}

#[tokio::test]
async fn a_pass_lives_twelve_hours_at_most() -> Result<()> {
    let handle = ready().await?;
    let refused = identity::open_guest_pass(
        &handle,
        "table_session:4F",
        Duration::hours(MOST_GUEST_HOURS) + Duration::minutes(1),
    )
    .await
    .expect_err("too long");
    assert_eq!(refused.code, "guest.too_long");
    identity::open_guest_pass(
        &handle,
        "table_session:4F",
        Duration::hours(MOST_GUEST_HOURS),
    )
    .await?;
    let refused = identity::open_guest_pass(&handle, " ", Duration::hours(1))
        .await
        .expect_err("no record");
    assert_eq!(refused.code, "guest.needs_a_record");
    Ok(())
}

/// A guest's stream ticket is spent once, and lets nobody in once the pass is
/// over.
#[tokio::test]
async fn a_guest_s_stream_ticket_is_good_only_while_the_pass_is() -> Result<()> {
    let handle = ready().await?;
    let pass = identity::open_guest_pass(&handle, "table_session:4F", Duration::hours(3)).await?;
    let (ticket, _) = identity::issue_guest_stream_ticket(&handle, &pass.pass).await?;
    let listening = identity::spend_ticket(&handle, &ticket).await?;
    assert_eq!(listening.guest.as_deref(), Some("table_session:4F"));
    assert!(
        identity::spend_ticket(&handle, &ticket).await.is_err(),
        "spent once"
    );

    // A ticket is no session for anything else.
    let (ticket, _) = identity::issue_guest_stream_ticket(&handle, &pass.pass).await?;
    assert!(identity::authenticate(&handle, &ticket).await.is_err());

    assert_eq!(
        identity::end_guest_passes(&handle, "table_session:4F").await?,
        1
    );
    assert!(
        identity::live_guest_pass(&handle, &pass.pass)
            .await?
            .is_none()
    );
    let refused = identity::spend_ticket(&handle, &ticket)
        .await
        .expect_err("the table was closed");
    assert_eq!(refused.code, "identity.no_session");
    Ok(())
}

/// The database holds the line too: a pass with no record, or with a person
/// behind it, is not written.
#[tokio::test]
async fn a_pass_with_no_record_is_never_written() -> Result<()> {
    let handle = ready().await?;
    let mut response = handle
        .conn()
        .query(
            "CREATE session SET token_hash = string::repeat('a', 64), kind = 'guest',
                 expires_at = time::now() + 1h",
        )
        .await
        .map_err(xlarge_platform::error::AppError::from)?;
    let refused = response.take::<Vec<serde_json::Value>>(0);
    assert!(
        refused.as_ref().is_err_and(|err| err
            .to_string()
            .contains("identity.guest_pass_needs_a_record")),
        "{refused:?}"
    );
    Ok(())
}
