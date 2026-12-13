//! Signing up on the site (spec 178, B14): the portal's own entitlement, one
//! answer for every address, and a partner only after the mail is answered.

use super::*;

async fn ready(granted: bool) -> (xlarge_platform::db::Db, Router) {
    let db = xlarge_platform::db::Db::in_memory()
        .await
        .expect("a database");
    xlarge_platform::tenant::create(
        &db,
        xlarge_platform::tenant::NewTenant {
            key: "acme".into(),
            name: "Acme".into(),
            timezone: Some("UTC".into()),
            base_currency: None,
            state: None,
        },
    )
    .await
    .expect("the workspace");
    let tenant = xlarge_platform::db::TenantId::parse("acme").expect("acme");
    let handle = db.tenant(&tenant).await.expect("the workspace");
    xlarge_platform::identity::migrate(&handle)
        .await
        .expect("identity");
    xlarge_module_partners::migrate(&handle)
        .await
        .expect("partners");
    xlarge_module_uom::migrate(&handle).await.expect("units");
    xlarge_module_tax::migrate(&handle).await.expect("taxes");
    xlarge_module_currency::migrate(&handle)
        .await
        .expect("currencies");
    xlarge_module_products::migrate(&handle)
        .await
        .expect("products");
    xlarge_module_sales::migrate(&handle).await.expect("sales");
    xlarge_module_sales::extend(&handle).await.expect("sales");
    xlarge_module_stock::migrate(&handle).await.expect("stock");
    xlarge_module_stock::extend(&handle).await.expect("stock");
    xlarge_module_customer_portal::migrate(&handle)
        .await
        .expect("the portal");
    for module in ["partners", "sales", "stock"] {
        xlarge_platform::entitlement::grant(&db, "acme", module, None, None)
            .await
            .expect("a grant");
    }
    if granted {
        xlarge_platform::entitlement::grant(&db, "acme", "customer_portal", None, None)
            .await
            .expect("the portal");
    }
    xlarge_module_partners::actions::create(
        &handle,
        serde_json::from_value(serde_json::json!({
            "name": "Deniz Su", "kind": "customer", "email": "deniz@example.com"
        }))
        .expect("a partner"),
    )
    .await
    .expect("a customer on file");
    let app = app_router(api_for(
        db.clone(),
        Served::ByHost {
            domain: "lab.test".into(),
        },
        Some("sites.test"),
    ));
    (db, app)
}

async fn partners_named(db: &xlarge_platform::db::Db, address: &str) -> usize {
    let tenant = xlarge_platform::db::TenantId::parse("acme").expect("acme");
    let handle = db.tenant(&tenant).await.expect("the workspace");
    let mut response = handle
        .conn()
        .query(
            "RETURN array::len(SELECT id FROM partner
             WHERE string::lowercase(email ?? '') = $address)",
        )
        .bind(("address", address.to_string()))
        .await
        .expect("a count");
    let count: Option<usize> = response.take(0).expect("a count");
    count.unwrap_or_default()
}

async fn mailed(db: &xlarge_platform::db::Db, address: &str) -> Vec<String> {
    let tenant = xlarge_platform::db::TenantId::parse("acme").expect("acme");
    let handle = db.tenant(&tenant).await.expect("the workspace");
    let mut response = handle
        .conn()
        .query("SELECT VALUE body FROM mail WHERE address = $address")
        .bind(("address", address.to_string()))
        .await
        .expect("the mails");
    response.take(0).expect("the mails")
}

const HOST: &str = "acme.sites.test";

/// A workspace without the portal has no sign-up page, and a post there
/// makes nobody.
#[tokio::test]
async fn sign_up_is_not_there_without_the_portal() {
    let (db, app) = ready(false).await;
    let (status, _, _) = send(&app, "GET", HOST, "/account/sign-up", "en").await;
    assert_eq!(status, 404);
    let (status, _, _) = post_form(
        &app,
        HOST,
        "/account/sign-up",
        "en",
        "name=Ada&email=ada%40example.com&accepted=yes",
    )
    .await;
    assert_eq!(status, 404);
    assert_eq!(partners_named(&db, "ada@example.com").await, 0);
    assert!(mailed(&db, "ada@example.com").await.is_empty());
    let (status, _, _) = send(&app, "GET", HOST, "/account/sign-up/confirm?t=abc", "en").await;
    assert_eq!(status, 404);
    let (status, _, _) = post_form(&app, HOST, "/account/sign-up/confirm", "en", "t=abc").await;
    assert_eq!(status, 404);
}

/// An address on file and a new one get the same page. Neither page holds
/// a link; the new address gets one by mail, and the partner and the portal
/// link are made only when that mail is answered.
#[tokio::test]
async fn sign_up_answers_alike_and_waits_for_the_mail() {
    let (db, app) = ready(true).await;
    let (status, _, page) = send(&app, "GET", HOST, "/account/sign-up", "en").await;
    assert_eq!(status, 200, "{page}");

    let known = post_form(
        &app,
        HOST,
        "/account/sign-up",
        "en",
        "name=Deniz&email=deniz%40example.com&accepted=yes",
    )
    .await;
    let unknown = post_form(
        &app,
        HOST,
        "/account/sign-up",
        "en",
        "name=Ada&email=ada%40example.com&accepted=yes",
    )
    .await;
    assert_eq!(known.0, 200, "{}", known.2);
    assert_eq!(known, unknown, "the two answers differ");
    assert!(!known.2.contains("#portal="), "{}", known.2);
    assert_eq!(partners_named(&db, "deniz@example.com").await, 1);
    assert_eq!(partners_named(&db, "ada@example.com").await, 0);
    assert!(mailed(&db, "deniz@example.com").await.is_empty());
    let mails = mailed(&db, "ada@example.com").await;
    assert_eq!(mails.len(), 1);
    let marker = "https://acme.sites.test/account/sign-up/confirm?t=";
    let at = mails[0].find(marker).expect("a confirm link");
    let token: String = mails[0][at + marker.len()..]
        .chars()
        .take_while(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
        .collect();

    // Opening the mailed link spends nothing: a mail scanner opens links.
    let (status, _, gate) = send(
        &app,
        "GET",
        HOST,
        &format!("/account/sign-up/confirm?t={token}"),
        "en",
    )
    .await;
    assert_eq!(status, 200, "{gate}");
    assert!(
        gate.contains("action=\"/account/sign-up/confirm\""),
        "{gate}"
    );
    assert!(gate.contains(&format!("value=\"{token}\"")), "{gate}");
    assert_eq!(partners_named(&db, "ada@example.com").await, 0);

    let (status, _, done) = post_form(
        &app,
        HOST,
        "/account/sign-up/confirm",
        "en",
        &format!("t={token}"),
    )
    .await;
    assert_eq!(status, 200, "{done}");
    assert!(done.contains("/#portal="), "{done}");
    assert_eq!(partners_named(&db, "ada@example.com").await, 1);

    let (status, _, again) = post_form(
        &app,
        HOST,
        "/account/sign-up/confirm",
        "en",
        &format!("t={token}"),
    )
    .await;
    assert_eq!(status, 400, "{again}");
    assert!(!again.contains("/#portal="), "{again}");
    assert_eq!(partners_named(&db, "ada@example.com").await, 1);
}
