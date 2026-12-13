//! The mail add-in's look-up (spec 192, group E): a sender's address finds the
//! partner it belongs to, case folded, and a malformed address is refused
//! before any query.

use xlarge_module_partners::addin::{self, Sender};
use xlarge_module_partners::model::{Kind, NewPartner};
use xlarge_platform::error::Result;

#[tokio::test]
async fn a_senders_address_finds_its_partner() -> Result<()> {
    let handle = crate::rules::ready().await?;
    let partner = xlarge_module_partners::actions::create(
        &handle,
        NewPartner {
            name: "Ada Lens".into(),
            kind: Kind::Customer,
            email: Some("Ada@Acme.Example".into()),
            ..NewPartner::default()
        },
    )
    .await?;
    let known = addin::by_email(
        &handle,
        &Sender {
            email: "ada@acme.example".into(),
        },
    )
    .await?;
    assert!(known.found);
    assert_eq!(
        known.partner.as_ref().map(|one| one.id.as_str()),
        Some(partner.id.as_str())
    );
    Ok(())
}

/// Two live partners can share an inbox. The add-in shows the older one,
/// the same partner a merge would keep, every time.
#[tokio::test]
async fn a_shared_address_shows_the_older_partner() -> Result<()> {
    let handle = crate::rules::ready().await?;
    let older = xlarge_module_partners::actions::create(
        &handle,
        NewPartner {
            name: "Older Desk".into(),
            kind: Kind::Customer,
            email: Some("shared@acme.example".into()),
            ..NewPartner::default()
        },
    )
    .await?;
    let newer = xlarge_module_partners::actions::create(
        &handle,
        NewPartner {
            name: "Newer Desk".into(),
            kind: Kind::Customer,
            email: Some("shared@acme.example".into()),
            ..NewPartner::default()
        },
    )
    .await?;
    let known = addin::by_email(
        &handle,
        &Sender {
            email: "shared@acme.example".into(),
        },
    )
    .await?;
    // The first partner written is the older one: its id is lower, and its
    // created_at is not later. The add-in must name that one.
    assert!(older.id < newer.id, "the first partner's id is lower");
    assert_eq!(
        known.partner.as_ref().map(|one| one.id.as_str()),
        Some(older.id.as_str())
    );
    Ok(())
}

#[tokio::test]
async fn a_stranger_is_a_miss_not_an_error() -> Result<()> {
    let handle = crate::rules::ready().await?;
    let known = addin::by_email(
        &handle,
        &Sender {
            email: "nobody@nowhere.example".into(),
        },
    )
    .await?;
    assert!(!known.found);
    assert!(known.partner.is_none());
    Ok(())
}

#[tokio::test]
async fn a_malformed_address_is_refused() -> Result<()> {
    let handle = crate::rules::ready().await?;
    assert_eq!(
        addin::by_email(
            &handle,
            &Sender {
                email: "not-an-address".into(),
            },
        )
        .await
        .expect_err("bad address")
        .code,
        "partners.addin_bad_email"
    );
    Ok(())
}
