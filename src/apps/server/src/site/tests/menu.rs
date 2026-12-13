//! The table menu and the kiosk.

use super::*;

/// A QR is in a room anybody may walk into, so one table's orders are
/// counted by the door: the twenty-first ask in a minute is refused
/// (spec 178, A52).
#[tokio::test]
async fn a_table_takes_twenty_orders_a_minute_and_not_the_twenty_first() {
    let _menu_count = MENU_ASKS_LOCK.lock().await;
    let key = format!("a-table:{}", xlarge_platform::ids::new_id());
    let now = chrono::Utc::now().timestamp();
    for at in 0..MENU_PER_MINUTE {
        assert!(menu_allowed(key.clone(), now).await, "ask {at}");
    }
    assert!(!menu_allowed(key, now).await, "the twenty-first is refused");
}

/// Opening the page spends the same minute as ordering, and one table
/// does not spend another's (spec 178, A52).
#[tokio::test]
async fn the_public_menu_page_is_rate_limited() {
    let _menu_count = MENU_ASKS_LOCK.lock().await;
    let db = xlarge_platform::db::Db::in_memory()
        .await
        .expect("a database")
        .with_clock(
            xlarge_platform::clock::Clock::fixed("2026-11-14T10:00:30Z").expect("a fixed instant"),
        );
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
    .await
    .expect("acme");
    let app = app_router(api_for(
        db,
        Served::ByHost {
            domain: "lab.test".into(),
        },
        Some("sites.test"),
    ));
    let path = format!("/menu/{}", xlarge_platform::ids::new_id());
    for at in 0..MENU_PER_MINUTE {
        let (status, _, _) = send(&app, "GET", "acme.sites.test", &path, "en").await;
        assert_ne!(status, 429, "ask {at} is still inside the minute");
    }
    let (status, _, body) = send(&app, "GET", "acme.sites.test", &path, "en").await;
    assert_eq!(status, 429);
    assert!(body.contains("Too many orders from this table"), "{body}");
    let response = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri(&path)
                .header("host", "acme.sites.test")
                .header("content-type", "application/x-www-form-urlencoded")
                .body(Body::from("sku=PAPER&qty=1"))
                .expect("a request"),
        )
        .await
        .expect("a response");
    assert_eq!(
        response.status().as_u16(),
        429,
        "an order shares the page's minute"
    );
    let other = format!("/menu/{}", xlarge_platform::ids::new_id());
    let (status, _, _) = send(&app, "GET", "acme.sites.test", &other, "en").await;
    assert_ne!(status, 429, "another table has its own minute");
}

/// The kiosk page spends its own minute, the same twenty, and says so.
/// One screen does not spend another's (spec 178, pos_self_order).
#[tokio::test]
async fn the_kiosk_page_is_rate_limited_like_the_menu() {
    let _menu_count = MENU_ASKS_LOCK.lock().await;
    let db = xlarge_platform::db::Db::in_memory()
        .await
        .expect("a database")
        .with_clock(
            xlarge_platform::clock::Clock::fixed("2026-11-14T10:00:30Z").expect("a fixed instant"),
        );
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
    .await
    .expect("acme");
    let app = app_router(api_for(
        db,
        Served::ByHost {
            domain: "lab.test".into(),
        },
        Some("sites.test"),
    ));
    let path = format!("/kiosk/{}", xlarge_platform::ids::new_id());
    for at in 0..MENU_PER_MINUTE {
        let (status, _, _) = send(&app, "GET", "acme.sites.test", &path, "en").await;
        assert_ne!(status, 429, "ask {at} is still inside the minute");
    }
    let (status, _, body) = send(&app, "GET", "acme.sites.test", &path, "en").await;
    assert_eq!(status, 429);
    assert!(body.contains("Too many orders from this screen"), "{body}");
    let other = format!("/kiosk/{}", xlarge_platform::ids::new_id());
    let (status, _, _) = send(&app, "GET", "acme.sites.test", &other, "en").await;
    assert_ne!(status, 429, "another screen has its own minute");
}

/// A restaurant that is this server's only workspace has no site host.
/// A guest's POST still reaches the table menu (spec 178, A52). On a
/// server of many, the same address stays the signed-in app.
#[tokio::test]
async fn a_single_workspace_serves_its_table_menu_without_a_site_host() {
    let db = xlarge_platform::db::Db::in_memory()
        .await
        .expect("a database");
    xlarge_platform::tenant::create(
        &db,
        xlarge_platform::tenant::NewTenant {
            key: "dev".into(),
            name: "Dev".into(),
            timezone: None,
            base_currency: None,
            state: None,
        },
    )
    .await
    .expect("dev");
    let tenant = xlarge_platform::db::TenantId::parse("dev").expect("dev");
    let alone = app_router(api_for(db.clone(), Served::One(tenant), None));
    let path = format!("/menu/{}", xlarge_platform::ids::new_id());
    let (status, content_type, body) =
        post_form(&alone, "127.0.0.1:3001", &path, "en", "sku=PAPER&qty=1").await;
    assert!(
        content_type.starts_with("text/html"),
        "{status} {content_type} {body}"
    );
    assert!(
        body.contains("That order could not be taken") || body.contains("Page not found"),
        "{status} {body}"
    );
    let many = app_router(api_for(
        db,
        Served::ByHost {
            domain: "lab.test".into(),
        },
        Some("sites.test"),
    ));
    let (status, _, body) =
        post_form(&many, "127.0.0.1:3001", &path, "en", "sku=PAPER&qty=1").await;
    let menu = body.contains("That order could not be taken");
    let missing = body.contains("<title>Page not found</title>");
    assert!(
        !menu && !missing,
        "an app host on a server of many is not the menu: {status} {body}"
    );
}

/// Ninety seconds with nobody touching the kiosk returns it to idle.
#[test]
fn the_kiosk_screen_resets_after_ninety_seconds() {
    assert_eq!(xlarge_module_pos::published::KIOSK_IDLE_SECONDS, 90);
    let html = kiosk_document("en", "till-token", "Order here", "<p>Idle</p>");
    assert!(html.contains("data-idle=\"90\""), "{html}");
    assert!(html.contains("data-home=\"/kiosk/till-token\""), "{html}");
    // The script is a file of its own, never inline.
    assert!(html.contains("<script src=\"/kiosk/script.js\">"), "{html}");
    assert!(KIOSK_SCRIPT.contains("getAttribute(\"data-idle\")"));
    assert!(KIOSK_SCRIPT.contains("seconds * 1000"));
    assert!(KIOSK_SCRIPT.contains("kiosk-start"));
}
