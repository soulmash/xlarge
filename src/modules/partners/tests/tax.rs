//! A tax number follows its country, and the EU register is a function with
//! a transport the test supplies (spec 178). Nothing here opens a connection.

use xlarge_module_partners::actions;
use xlarge_module_partners::model::{Kind, NewPartner, PartnerEdit};
use xlarge_platform::db::{Db, Handle, TenantId};
use xlarge_platform::error::Result;

async fn ready() -> Result<Handle> {
    let db = Db::in_memory().await?;
    let handle = db.tenant(&TenantId::parse("acme")?).await?;
    xlarge_platform::identity::migrate(&handle).await?;
    actions::migrate(&handle).await?;
    Ok(handle)
}

#[tokio::test]
async fn a_foreign_tax_number_follows_its_country() -> Result<()> {
    let handle = ready().await?;
    let german = actions::create(
        &handle,
        NewPartner {
            name: "Berlin".into(),
            kind: Kind::Customer,
            country: Some("de".into()),
            tax_number: Some("de 123 456 789".into()),
            ..NewPartner::default()
        },
    )
    .await?;
    assert_eq!(german.country.as_deref(), Some("DE"));
    assert_eq!(german.tax_number.as_deref(), Some("DE123456789"));

    let bad = actions::create(
        &handle,
        NewPartner {
            name: "Short".into(),
            kind: Kind::Customer,
            country: Some("DE".into()),
            tax_number: Some("1234567890".into()),
            ..NewPartner::default()
        },
    )
    .await
    .expect_err("ten digits are a Turkish number");
    assert_eq!(bad.code, "partners.not_a_foreign_tax_number");

    let local = actions::create(
        &handle,
        NewPartner {
            name: "Istanbul".into(),
            kind: Kind::Customer,
            tax_number: Some("1234567890".into()),
            ..NewPartner::default()
        },
    )
    .await?;
    assert_eq!(local.tax_number.as_deref(), Some("1234567890"));

    let moved = actions::update(
        &handle,
        &local.id,
        PartnerEdit {
            version: local.version,
            country: Some(Some("DE".into())),
            ..PartnerEdit::default()
        },
    )
    .await
    .expect_err("the Turkish number is not a German one");
    assert_eq!(moved.code, "partners.not_a_foreign_tax_number");

    let fresh = actions::create(
        &handle,
        NewPartner {
            name: "Plain".into(),
            kind: Kind::Supplier,
            ..NewPartner::default()
        },
    )
    .await?;
    let kept = actions::update(
        &handle,
        &fresh.id,
        PartnerEdit {
            version: fresh.version,
            country: Some(Some("GR".into())),
            tax_number: Some(Some("123456789".into())),
            ..PartnerEdit::default()
        },
    )
    .await?;
    assert_eq!(kept.country.as_deref(), Some("GR"));
    assert_eq!(kept.tax_number.as_deref(), Some("EL123456789"));
    Ok(())
}
