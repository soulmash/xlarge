//! A Leitweg-ID, one electronic address, and a BIC on the partner (spec 191).

use xlarge_module_partners::depth;
use xlarge_module_partners::model::{NewPartner, NewPartnerBank, PartnerEdit};
use xlarge_module_partners::{actions, published};
use xlarge_platform::error::Result;

use crate::rules::ready;

fn named(name: &str) -> NewPartner {
    NewPartner {
        name: name.into(),
        ..NewPartner::default()
    }
}

#[tokio::test]
async fn a_partner_keeps_one_address_a_leitweg_and_a_bic() -> Result<()> {
    let handle = ready().await?;
    let bad = actions::create(
        &handle,
        NewPartner {
            leitweg_id: Some("04011000-12345-04".into()),
            ..named("Bad")
        },
    )
    .await
    .expect_err("the wrong check digits");
    assert_eq!(bad.code, "partners.bad_leitweg");

    let made = actions::create(
        &handle,
        NewPartner {
            tax_number: Some("1234567890".into()),
            leitweg_id: Some("04011000-12345-03".into()),
            endpoint_scheme: Some("0204".into()),
            endpoint_id: Some("04011000-12345-03".into()),
            ..named("Berlin")
        },
    )
    .await?;
    assert_eq!(made.leitweg_id.as_deref(), Some("04011000-12345-03"));
    assert_eq!(made.endpoint_scheme.as_deref(), Some("0204"));
    let address = published::electronic_address(&handle, &made.id)
        .await?
        .expect("one");
    assert_eq!(address.scheme, "0204");
    assert_eq!(address.id, "04011000-12345-03");
    assert_eq!(
        published::leitweg_of(&handle, &made.id).await?.as_deref(),
        Some("04011000-12345-03")
    );

    let half = actions::update(
        &handle,
        &made.id,
        PartnerEdit {
            version: made.version,
            endpoint_scheme: Some(None),
            ..PartnerEdit::default()
        },
    )
    .await
    .expect_err("a scheme without a number");
    assert_eq!(half.code, "partners.endpoint_pair");

    let kvk = actions::update(
        &handle,
        &made.id,
        PartnerEdit {
            version: made.version,
            endpoint_scheme: Some(Some("0106".into())),
            endpoint_id: Some(Some("12345678".into())),
            ..PartnerEdit::default()
        },
    )
    .await?;
    assert_eq!(kvk.endpoint_scheme.as_deref(), Some("0106"));
    assert_eq!(kvk.endpoint_id.as_deref(), Some("12345678"));
    let by_tax = published::electronic_address_for_tax(&handle, "1234567890")
        .await?
        .expect("by tax");
    assert_eq!(by_tax.scheme, "0106");

    let account = depth::add_bank(
        &handle,
        NewPartnerBank {
            partner: made.id.clone(),
            iban: "DE89370400440532013000".into(),
            holder: Some("Berlin".into()),
            bic: Some("COBADEFFXXX".into()),
        },
    )
    .await?;
    assert_eq!(account.bic.as_deref(), Some("COBADEFFXXX"));
    let payee = published::payee_for_tax(&handle, "1234567890")
        .await?
        .expect("payee");
    assert_eq!(payee.iban, "DE89370400440532013000");
    assert_eq!(payee.bic.as_deref(), Some("COBADEFFXXX"));

    let refused = depth::add_bank(
        &handle,
        NewPartnerBank {
            partner: made.id,
            iban: "DE89370400440532013000".into(),
            holder: None,
            bic: Some("NOPE".into()),
        },
    )
    .await
    .expect_err("before the duplicate, the BIC is refused");
    assert_eq!(refused.code, "partners.bad_bic");
    Ok(())
}

#[tokio::test]
async fn each_scheme_is_stored_once_and_a_gln_is_0088() -> Result<()> {
    let handle = ready().await?;
    let samples = [
        ("0088", "1234567890128"),
        ("0208", "0123456749"),
        ("9952", "1111111114"),
    ];
    for (scheme, id) in samples {
        let made = actions::create(
            &handle,
            NewPartner {
                endpoint_scheme: Some(scheme.into()),
                endpoint_id: Some(id.into()),
                gln: (scheme == "0208").then(|| "4000000000006".into()),
                ..named(scheme)
            },
        )
        .await?;
        let address = published::electronic_address(&handle, &made.id)
            .await?
            .expect(scheme);
        assert_eq!(address.scheme, scheme, "a stored address wins over a GLN");
        assert_eq!(address.id, id);
    }
    let gln_only = actions::create(
        &handle,
        NewPartner {
            gln: Some("1234567890128".into()),
            ..named("GLN")
        },
    )
    .await?;
    let address = published::electronic_address(&handle, &gln_only.id)
        .await?
        .expect("gln");
    assert_eq!(address.scheme, "0088");
    assert_eq!(address.id, "1234567890128");
    Ok(())
}
