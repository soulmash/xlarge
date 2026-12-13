//! Who is calling: the proxy's header and port, the connection's address, and the rate each caller is held to.
#![cfg(test)]

use crate::walk_helpers::*;

/// The header is the proxy's word and nobody else's (spec 014, the
/// company's C3): somebody who reaches the server past it is the address
/// they come from, whatever they wrote.
#[tokio::test]
async fn the_header_is_read_only_from_the_proxy_named() {
    use xlarge_door::http::{ClientHeader, TrustedProxy, caller};
    let mut headers = HeaderMap::new();
    headers.insert("x-forwarded-for", "203.0.113.7".parse().expect("a value"));
    let header = ClientHeader {
        name: HeaderName::from_static("x-forwarded-for"),
        proxy: TrustedProxy::named("192.0.2.1"),
        port: None,
    };
    let from = |at: &str| at.parse::<SocketAddr>().ok();

    assert_eq!(
        caller(Some(&header), &headers, from("192.0.2.1:443")).await,
        "203.0.113.7"
    );
    assert_eq!(
        caller(Some(&header), &headers, from("192.0.2.66:443")).await,
        "192.0.2.66"
    );
    // The same address written the IPv6 way is the same proxy.
    assert_eq!(
        caller(Some(&header), &headers, from("[::ffff:192.0.2.1]:443")).await,
        "203.0.113.7"
    );

    // By name, as the server's edge network gives it.
    let local = ClientHeader {
        name: HeaderName::from_static("x-forwarded-for"),
        proxy: TrustedProxy::named("localhost"),
        port: None,
    };
    assert_eq!(
        caller(Some(&local), &headers, from("127.0.0.1:443")).await,
        "203.0.113.7"
    );
    assert_eq!(
        caller(Some(&local), &headers, from("192.0.2.66:443")).await,
        "192.0.2.66"
    );
}

/// The caller's source port is the proxy's word under the same rule as
/// the address (Yerly's spec 029): from the proxy, the port header; from
/// anybody else, the connection's own port, whatever they wrote; from a
/// proxy that names no port header, none, since the connection's port is
/// the proxy's.
#[tokio::test]
async fn the_port_is_read_only_from_the_proxy_named() {
    use xlarge_door::http::{Client, ClientHeader, TrustedProxy, caller_with_port};
    let mut headers = HeaderMap::new();
    headers.insert("x-forwarded-for", "203.0.113.7".parse().expect("a value"));
    headers.insert("x-client-port", "1, 51234".parse().expect("a value"));
    let header = ClientHeader {
        name: HeaderName::from_static("x-forwarded-for"),
        proxy: TrustedProxy::named("192.0.2.1"),
        port: Some(HeaderName::from_static("x-client-port")),
    };
    let from = |at: &str| at.parse::<SocketAddr>().ok();
    let client = |address: &str, port: Option<u16>| Client {
        address: address.to_string(),
        port,
    };
    assert_eq!(
        caller_with_port(Some(&header), &headers, from("192.0.2.1:443")).await,
        client("203.0.113.7", Some(51234)),
        "the proxy's word, its last value"
    );
    assert_eq!(
        caller_with_port(Some(&header), &headers, from("192.0.2.66:40000")).await,
        client("192.0.2.66", Some(40000)),
        "not the proxy: the connection's own port"
    );
    assert_eq!(
        caller_with_port(None, &headers, from("192.0.2.66:40001")).await,
        client("192.0.2.66", Some(40001)),
        "no proxy at all"
    );
    let silent = ClientHeader {
        port: None,
        ..header.clone()
    };
    assert_eq!(
        caller_with_port(Some(&silent), &headers, from("192.0.2.1:443")).await,
        client("203.0.113.7", None),
        "the proxy's own port is nobody's"
    );
    headers.insert("x-client-port", "not a port".parse().expect("a value"));
    assert_eq!(
        caller_with_port(Some(&header), &headers, from("192.0.2.1:443")).await,
        client("203.0.113.7", None)
    );
}

#[test]
fn the_caller_is_the_connection_unless_a_proxy_is_named() {
    let peer: Option<SocketAddr> = "192.0.2.10:443".parse().ok();
    let mut headers = HeaderMap::new();
    headers.insert(
        "x-forwarded-for",
        "203.0.113.7, 198.51.100.9".parse().expect("a value"),
    );
    let named = HeaderName::from_static("x-forwarded-for");

    // Not named: whatever the caller wrote into it is only a header.
    assert_eq!(client_of(&headers, peer, None), "192.0.2.10");
    // Named: the last address in it, which is the one the proxy added.
    assert_eq!(client_of(&headers, peer, Some(&named)), "198.51.100.9");
    // Named and missing — somebody reaching the server past the proxy.
    assert_eq!(
        client_of(&HeaderMap::new(), peer, Some(&named)),
        "192.0.2.10"
    );
    assert_eq!(client_of(&HeaderMap::new(), None, None), "unknown");
}

/// A hundred requests a minute from one caller, and the next is refused
/// with the seconds to wait (spec 023); another caller is counted apart,
/// and the dictionaries are not counted at all.
#[tokio::test]
async fn the_hundred_and_first_request_in_a_minute_is_refused() {
    let server = ready().await;
    let owner = server.owner().await;
    let app = limited(
        Api {
            db: server.db.clone(),
            files: server.files.clone(),
            registry: modules::registry().expect("a registry"),
            served: crate::workspaces::Served::One(server.tenant.clone()),
            turns: crate::workspaces::Turns::default(),
            demo: None,
            sign_up: None,
            client_header: None,
            legal: None,
            site_domain: None,
        },
        100,
    );
    let ask = |token: Option<String>, uri: &'static str| {
        let app = app.clone();
        async move {
            let mut request = Request::builder().uri(uri);
            if let Some(token) = token {
                request = request.header("authorization", format!("Bearer {token}"));
            }
            app.oneshot(request.body(Body::empty()).expect("a request"))
                .await
                .expect("a response")
        }
    };
    // The count is a minute's: begin it well inside one, so the hundred
    // and first is not the first of the next.
    // On a loaded machine the hundred requests can outlast the minute they
    // began in; that round proves nothing, so it is run again in a fresh
    // minute (2026-11-12: six builds beside the suite).
    let mut refused = None;
    for _round in 0..3 {
        let second = chrono::Utc::now().timestamp().rem_euclid(60);
        if second >= 45 || refused.is_some() {
            tokio::time::sleep(std::time::Duration::from_secs((61 - second) as u64)).await;
        }
        let minute = chrono::Utc::now().timestamp().div_euclid(60);
        for n in 1..=100 {
            let answer = ask(Some(owner.clone()), "/api/v1/surface/shell.dashboard").await;
            assert_ne!(answer.status().as_u16(), 429, "request {n}");
        }
        let last = ask(Some(owner.clone()), "/api/v1/surface/shell.dashboard").await;
        let same_minute = chrono::Utc::now().timestamp().div_euclid(60) == minute;
        refused = Some(last);
        if same_minute {
            break;
        }
    }
    let refused = refused.expect("a round ran");
    assert_eq!(refused.status().as_u16(), 429);
    let wait: i64 = refused.headers()["retry-after"]
        .to_str()
        .expect("seconds")
        .parse()
        .expect("a number");
    assert!((1..=60).contains(&wait), "{wait}");
    let body = axum::body::to_bytes(refused.into_body(), 1 << 16)
        .await
        .expect("a body");
    let body: serde_json::Value = serde_json::from_slice(&body).expect("JSON");
    assert_eq!(body["code"], "rate.limited");
    // A caller with no session is counted apart from the one that has
    // run out, and the words of a page are never what runs out.
    assert_ne!(
        ask(None, "/api/v1/surface/shell.dashboard")
            .await
            .status()
            .as_u16(),
        429
    );
    for _ in 0..150 {
        assert_eq!(ask(None, "/api/v1/i18n/en").await.status().as_u16(), 200);
        assert_eq!(ask(None, "/api/v1/languages").await.status().as_u16(), 200);
    }
}
