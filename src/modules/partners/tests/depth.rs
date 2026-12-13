//! A company carries contacts, invoice and delivery addresses, a split
//! address, a GLN, tags and bank accounts (spec 178).

use xlarge_module_partners::actions;
use xlarge_module_partners::depth;
use xlarge_module_partners::model::{Kind, NewPartner, NewPartnerBank, NewPartnerTag, NewPlace};
use xlarge_platform::db::{Db, Handle, TenantId};
use xlarge_platform::error::Result;
use xlarge_platform::page::Page;

async fn ready() -> Result<Handle> {
    let db = Db::in_memory().await?;
    let handle = db.tenant(&TenantId::parse("acme")?).await?;
    xlarge_platform::identity::migrate(&handle).await?;
    actions::migrate(&handle).await?;
    Ok(handle)
}

#[tokio::test]
async fn a_company_keeps_its_people_its_addresses_its_tags_and_its_accounts() -> Result<()> {
    let handle = ready().await?;
    let company = actions::create(
        &handle,
        NewPartner {
            name: "Acme".into(),
            kind: Kind::Customer,
            street: Some("Ataturk".into()),
            street_number: Some("12".into()),
            zip: Some("34000".into()),
            city: Some("Istanbul".into()),
            country: Some("tr".into()),
            province: Some("Istanbul".into()),
            gln: Some("1234567890128".into()),
            ..NewPartner::default()
        },
    )
    .await?;
    assert_eq!(company.relation, "company");
    assert_eq!(company.country.as_deref(), Some("TR"));
    assert_eq!(company.gln.as_deref(), Some("1234567890128"));
    assert!(company.parent.is_none());
    assert!(company.tags.is_empty());

    let bad = actions::create(
        &handle,
        NewPartner {
            name: "Wrong GLN".into(),
            gln: Some("1234567890123".into()),
            ..NewPartner::default()
        },
    )
    .await
    .expect_err("the check digit");
    assert_eq!(bad.code, "partners.bad_gln");

    let contact = depth::add_place(
        &handle,
        NewPlace {
            parent: company.id.clone(),
            place: "contact".into(),
            name: "Ayse".into(),
            email: Some("ayse@acme.example".into()),
            ..NewPlace::default()
        },
    )
    .await?;
    assert_eq!(contact.relation, "contact");
    assert_eq!(contact.parent.as_deref(), Some(company.id.as_str()));
    assert_eq!(contact.kind, "customer");

    depth::add_place(
        &handle,
        NewPlace {
            parent: company.id.clone(),
            place: "invoice".into(),
            name: "Acme fatura".into(),
            city: Some("Ankara".into()),
            ..NewPlace::default()
        },
    )
    .await?;
    depth::add_place(
        &handle,
        NewPlace {
            parent: company.id.clone(),
            place: "delivery".into(),
            name: "Acme depo".into(),
            ..NewPlace::default()
        },
    )
    .await?;
    let under = depth::places(&handle, &company.id).await?;
    assert_eq!(under.len(), 3);
    assert_eq!(under[0].relation, "contact");

    let nested = depth::add_place(
        &handle,
        NewPlace {
            parent: contact.id.clone(),
            place: "contact".into(),
            name: "No".into(),
            ..NewPlace::default()
        },
    )
    .await
    .expect_err("a contact is not a company");
    assert_eq!(nested.code, "partners.place_needs_a_company");

    let listed = actions::list(
        &handle,
        Page {
            cursor: None,
            limit: None,
            query: None,
        },
        true,
    )
    .await?;
    assert!(listed.rows.iter().all(|row| row.relation == "company"));
    assert_eq!(listed.rows.len(), 1);

    let wholesale = depth::add_tag(
        &handle,
        NewPartnerTag {
            name: "Toptan".into(),
        },
    )
    .await?;
    let repeat = depth::add_tag(
        &handle,
        NewPartnerTag {
            name: "toptan".into(),
        },
    )
    .await
    .expect_err("the same name");
    assert_eq!(repeat.code, "partners.tag_taken");
    let retail = depth::add_tag(
        &handle,
        NewPartnerTag {
            name: "Perakende".into(),
        },
    )
    .await?;
    let tagged = depth::set_tags(
        &handle,
        &company.id,
        company.version,
        vec![wholesale.id.clone(), retail.id.clone()],
    )
    .await?;
    assert_eq!(tagged.tags.len(), 2);
    let one = depth::set_tags(&handle, &company.id, tagged.version, vec![retail.id]).await?;
    assert_eq!(one.tags, vec![one.tags[0].clone()]);
    assert_eq!(one.tags.len(), 1);

    let account = depth::add_bank(
        &handle,
        NewPartnerBank {
            partner: company.id.clone(),
            iban: "TR33 0006 1005 1978 6457 8413 26".into(),
            holder: Some("Acme".into()),
            bic: None,
        },
    )
    .await?;
    assert_eq!(account.iban.as_deref(), Some("TR330006100519786457841326"));
    let again = depth::add_bank(
        &handle,
        NewPartnerBank {
            partner: company.id.clone(),
            iban: "TR330006100519786457841326".into(),
            holder: None,
            bic: None,
        },
    )
    .await
    .expect_err("the same account");
    assert_eq!(again.code, "partners.iban_taken");
    let nonsense = depth::add_bank(
        &handle,
        NewPartnerBank {
            partner: company.id,
            iban: "TR00".into(),
            holder: None,
            bic: None,
        },
    )
    .await
    .expect_err("not an iban");
    assert_eq!(nonsense.code, "partners.bad_iban");
    depth::archive_bank(&handle, &account.id, account.version).await?;
    let left = depth::banks(&handle, &one.id).await?;
    assert!(left.is_empty());
    Ok(())
}
