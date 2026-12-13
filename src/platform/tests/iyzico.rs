//! The iyzico port and its fake (spec 171): IYZWSv2, initialize and
//! retrieve, the webhook V3 header, sandbox and live hosts. Amounts are
//! whole kuruş.

use xlarge_platform::error::Result;
use xlarge_platform::iyzico::{self, LIVE_HOST, SANDBOX_HOST, fake::Fake, webhook_ok};

#[test]
fn the_amount_string_is_exact_for_the_listed_lira() {
    assert_eq!(iyzico::amount_string(1).expect("0.01"), "0.01");
    assert_eq!(iyzico::amount_string(34_900).expect("349"), "349.00");
    assert_eq!(iyzico::amount_string(249_000).expect("2490"), "2490.00");
    assert_eq!(iyzico::amount_string(2_999_000).expect("29990"), "29990.00");
    assert_eq!(iyzico::amount_kurus("0.01").expect("back"), 1);
    assert_eq!(iyzico::amount_kurus("349.00").expect("back"), 34_900);
    assert_eq!(iyzico::amount_kurus("349.0").expect("one place"), 34_900);
    assert_eq!(iyzico::amount_kurus("2490.00").expect("back"), 249_000);
    assert_eq!(iyzico::amount_kurus("29990.00").expect("back"), 2_999_000);
    assert!(iyzico::amount_string(-1).is_err());
    assert!(iyzico::amount_kurus("349").is_err());
    assert!(iyzico::amount_kurus("3.4e2").is_err());
}

#[test]
fn iyzws_v2_signs_the_random_key_the_path_and_the_body() {
    let keys = iyzico::Keys::new("api-key", "secret").expect("keys");
    let body = br#"{"conversationId":"ord-1"}"#;
    let header = iyzico::authorization(&keys, "rnd-1", iyzico::INIT_PATH, body);
    assert!(header.starts_with("IYZWSv2 "));
    assert!(iyzico::authorization_ok(
        &keys,
        &header,
        iyzico::INIT_PATH,
        body
    ));
    assert!(!iyzico::authorization_ok(
        &keys,
        &header,
        iyzico::RETRIEVE_PATH,
        body
    ));
    assert!(!iyzico::authorization_ok(
        &keys,
        &header,
        iyzico::INIT_PATH,
        b"{}"
    ));
    let other = iyzico::Keys::new("api-key", "other").expect("other");
    assert!(!iyzico::authorization_ok(
        &other,
        &header,
        iyzico::INIT_PATH,
        body
    ));
}

#[test]
fn a_webhook_with_a_wrong_or_missing_header_is_refused() {
    let secret = b"webhook-secret";
    let header =
        iyzico::webhook_signature(secret, "CHECKOUT_FORM_AUTH", "pay-1", "ord-1", "SUCCESS");
    assert!(webhook_ok(
        secret,
        Some(&header),
        "CHECKOUT_FORM_AUTH",
        "pay-1",
        "ord-1",
        "SUCCESS"
    ));
    assert!(
        !webhook_ok(
            secret,
            None,
            "CHECKOUT_FORM_AUTH",
            "pay-1",
            "ord-1",
            "SUCCESS"
        ),
        "missing"
    );
    assert!(
        !webhook_ok(
            secret,
            Some(""),
            "CHECKOUT_FORM_AUTH",
            "pay-1",
            "ord-1",
            "SUCCESS"
        ),
        "empty"
    );
    assert!(
        !webhook_ok(
            secret,
            Some("deadbeef"),
            "CHECKOUT_FORM_AUTH",
            "pay-1",
            "ord-1",
            "SUCCESS"
        ),
        "wrong"
    );
    assert!(!webhook_ok(
        secret,
        Some(&header),
        "CHECKOUT_FORM_AUTH",
        "pay-1",
        "ord-1",
        "FAILURE"
    ));
}

#[test]
fn sandbox_and_live_hosts_are_the_iyzico_ones() {
    assert_eq!(iyzico::host_of(false), SANDBOX_HOST);
    assert_eq!(iyzico::host_of(true), LIVE_HOST);
    assert_eq!(iyzico::base(false), "https://sandbox-api.iyzipay.com");
    assert_eq!(iyzico::base(true), "https://api.iyzipay.com");
    assert!(!iyzico::live_from(None));
    assert!(!iyzico::live_from(Some("off")));
    assert!(iyzico::live_from(Some("on")));
}

#[test]
fn keys_do_not_show_in_debug() {
    let keys = iyzico::Keys::new("visible-key", "visible-secret").expect("keys");
    let shown = format!("{keys:?}");
    assert_eq!(shown, "Keys");
    assert!(!shown.contains("visible-key"));
    assert!(!shown.contains("visible-secret"));
}

#[tokio::test]
async fn the_fake_initializes_and_retrieves_a_month() -> Result<()> {
    let fake = Fake::new("api-key", "secret")?;
    let egress = fake.egress();
    let keys = fake.keys();
    let started =
        iyzico::initialize(&egress, &keys, false, &Fake::checkout("ord-month", 34_900)).await?;
    assert!(!started.token.is_empty());
    assert!(started.payment_page_url.contains(&started.token));
    let found = iyzico::retrieve(&egress, &keys, false, &started.token, "ord-month").await?;
    assert_eq!(found.conversation_id, "ord-month");
    assert_eq!(found.payment_status, "SUCCESS");
    assert_eq!(found.paid_kurus, 34_900);

    let live = iyzico::initialize(&egress, &keys, true, &Fake::checkout("ord-live", 1)).await?;
    let live_found = iyzico::retrieve(&egress, &keys, true, &live.token, "ord-live").await?;
    assert_eq!(live_found.paid_kurus, 1);

    let header = fake.webhook_header("CHECKOUT_FORM_AUTH", "pay-1", "ord-month", "SUCCESS");
    assert!(webhook_ok(
        keys.secret(),
        Some(&header),
        "CHECKOUT_FORM_AUTH",
        "pay-1",
        "ord-month",
        "SUCCESS"
    ));
    Ok(())
}

#[tokio::test]
async fn the_fake_refuses_a_wrong_signature() -> Result<()> {
    let fake = Fake::new("api-key", "secret")?;
    let other = iyzico::Keys::new("api-key", "other")?;
    let err = iyzico::initialize(
        &fake.egress(),
        &other,
        false,
        &Fake::checkout("ord-bad", 100),
    )
    .await
    .expect_err("wrong secret");
    assert_eq!(err.code, "iyzico.refused");
    Ok(())
}
