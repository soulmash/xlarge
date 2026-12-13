//! The headers a door puts on its answers (security review 2026-11-27,
//! finding 4): no page may be framed by another site,
//! the add-in page only by the mail hosts, every page runs scripts and makes
//! calls only from its own origin, and the transport headers ride along. The
//! tests use the client fallback, which is where every HTML answer of a
//! served product comes from.

use std::collections::BTreeMap;

use axum::body::Body;
use axum::http::{HeaderMap, Request, StatusCode};
use axum::response::IntoResponse;
use tower::ServiceExt;

fn folder() -> std::path::PathBuf {
    let folder =
        std::env::temp_dir().join(format!("xlarge-headers-{}", xlarge_platform::ids::new_id()));
    std::fs::create_dir_all(folder.join("assets")).expect("an assets folder");
    std::fs::create_dir_all(folder.join("addin")).expect("an addin folder");
    std::fs::write(folder.join("index.html"), "<div id=root></div>").expect("a page");
    std::fs::write(folder.join("addin/taskpane.html"), "<div>mail</div>").expect("a pane");
    std::fs::write(folder.join("assets/app.js"), "console.log(1)").expect("a script");
    folder
}

async fn fetch(app: axum::Router, uri: &str) -> (StatusCode, HeaderMap) {
    let response = app
        .oneshot(
            Request::builder()
                .uri(uri)
                .body(Body::empty())
                .expect("a request"),
        )
        .await
        .expect("a response");
    (response.status(), response.headers().clone())
}

fn header(headers: &HeaderMap, name: &str) -> Option<String> {
    headers
        .get(name)
        .and_then(|value| value.to_str().ok())
        .map(str::to_string)
}

#[tokio::test]
async fn a_page_may_not_be_framed_and_the_headers_are_on_every_answer() {
    let folder = folder();
    let app = xlarge_door::http::with_client(axum::Router::new(), &folder);

    let (status, headers) = fetch(app.clone(), "/").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(header(&headers, "x-frame-options").as_deref(), Some("DENY"));
    assert!(
        header(&headers, "content-security-policy")
            .is_some_and(|value| value.contains("frame-ancestors 'none'"))
    );
    assert_eq!(
        header(&headers, "referrer-policy").as_deref(),
        Some("no-referrer")
    );
    assert_eq!(
        header(&headers, "x-content-type-options").as_deref(),
        Some("nosniff")
    );
    // A plain-HTTP answer does not promise HSTS.
    assert_eq!(header(&headers, "strict-transport-security"), None);

    // An https answer does, and the word of the proxy in front counts, since
    // TLS ends before the door.
    let (_, secure) = fetch(app.clone(), "https://acme.example/").await;
    assert_eq!(
        header(&secure, "strict-transport-security").as_deref(),
        Some("max-age=31536000")
    );
    // The proxy in front says the caller came over https; that is the only
    // way a door behind TLS knows.
    let forwarded = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/")
                .header("x-forwarded-proto", "https")
                .body(Body::empty())
                .expect("a request"),
        )
        .await
        .expect("a response");
    assert_eq!(
        header(forwarded.headers(), "strict-transport-security").as_deref(),
        Some("max-age=31536000")
    );

    // The mail add-in is a task pane inside Outlook: its page names the mail
    // hosts, and has no X-Frame-Options, which cannot name an origin.
    let (status, pane) = fetch(app.clone(), "/addin/taskpane.html").await;
    assert_eq!(status, StatusCode::OK);
    let policy = header(&pane, "content-security-policy").expect("a policy");
    assert!(policy.contains("https://outlook.office.com"), "{policy}");
    assert!(!policy.contains("frame-ancestors 'none'"), "{policy}");
    assert_eq!(header(&pane, "x-frame-options"), None);

    // A script is not a page and carries no frame policy, but the transport
    // headers are on every answer.
    let (status, script) = fetch(app, "/assets/app.js").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(header(&script, "content-security-policy"), None);
    assert_eq!(
        header(&script, "referrer-policy").as_deref(),
        Some("no-referrer")
    );
    assert_eq!(
        header(&script, "x-content-type-options").as_deref(),
        Some("nosniff")
    );

    std::fs::remove_dir_all(&folder).ok();
}

/// The policy of an answer, directive by directive.
fn policy(headers: &HeaderMap) -> BTreeMap<String, Vec<String>> {
    let value = header(headers, "content-security-policy").expect("a policy");
    value
        .split(';')
        .map(str::trim)
        .filter(|part| !part.is_empty())
        .map(|part| {
            let mut words = part.split_whitespace().map(str::to_string);
            let name = words.next().expect("a directive");
            (name, words.collect())
        })
        .collect()
}

/// The policy of the client's page, the HTML answer every screen starts from.
async fn page_policy() -> BTreeMap<String, Vec<String>> {
    let folder = folder();
    let app = xlarge_door::http::with_client(axum::Router::new(), &folder);
    let (status, headers) = fetch(app, "/").await;
    std::fs::remove_dir_all(&folder).ok();
    assert_eq!(status, StatusCode::OK);
    policy(&headers)
}

fn sources<'a>(policy: &'a BTreeMap<String, Vec<String>>, name: &str) -> &'a [String] {
    policy
        .get(name)
        .map(Vec::as_slice)
        .unwrap_or_else(|| panic!("{name} in {policy:?}"))
}

#[tokio::test]
async fn a_page_loads_everything_from_its_own_origin_by_default() {
    let policy = page_policy().await;
    assert_eq!(sources(&policy, "default-src"), ["'self'"]);
}

#[tokio::test]
async fn a_page_runs_only_its_own_scripts_and_never_text_as_code() {
    let policy = page_policy().await;
    let script = sources(&policy, "script-src");
    assert_eq!(script[0], "'self'");
    assert!(
        !script.iter().any(|word| word == "'unsafe-inline'"),
        "{script:?}"
    );
    assert!(
        !script.iter().any(|word| word == "'unsafe-eval'"),
        "{script:?}"
    );
    // The camera's barcode reader is WebAssembly from this origin; compiling
    // it is the one thing allowed beyond 'self', and it runs no text.
    assert!(
        script
            .iter()
            .all(|word| word == "'self'" || word == "'wasm-unsafe-eval'"),
        "{script:?}"
    );
}

#[tokio::test]
async fn a_page_calls_only_its_own_origin_and_the_signing_program() {
    let policy = page_policy().await;
    let connect = sources(&policy, "connect-src");
    assert_eq!(connect[0], "'self'");
    // The qualified-signature program listens on the person's own computer
    // (spec 159). Nothing else, and no wildcard or bare scheme.
    assert_eq!(connect[1..], ["http://127.0.0.1:9376"], "{connect:?}");
}

#[tokio::test]
async fn a_page_embeds_no_plugin() {
    let policy = page_policy().await;
    assert_eq!(sources(&policy, "object-src"), ["'none'"]);
}

#[tokio::test]
async fn a_page_cannot_move_its_relative_addresses() {
    let policy = page_policy().await;
    assert_eq!(sources(&policy, "base-uri"), ["'none'"]);
}

#[tokio::test]
async fn a_page_posts_forms_only_to_its_own_origin() {
    let policy = page_policy().await;
    assert_eq!(sources(&policy, "form-action"), ["'self'"]);
}

#[tokio::test]
async fn a_page_draws_pictures_fonts_and_styles_the_client_needs() {
    let policy = page_policy().await;
    // A chart's SVG is a data: address, a file shown from memory a blob:.
    assert_eq!(sources(&policy, "img-src"), ["'self'", "data:", "blob:"]);
    assert_eq!(sources(&policy, "font-src"), ["'self'"]);
    // The templates carry style attributes; a style runs nothing.
    assert_eq!(sources(&policy, "style-src"), ["'self'", "'unsafe-inline'"]);
    // An export's preview is a blob: frame.
    assert_eq!(sources(&policy, "frame-src"), ["'self'", "blob:"]);
}

#[tokio::test]
async fn a_page_is_framed_by_nobody() {
    let policy = page_policy().await;
    assert_eq!(sources(&policy, "frame-ancestors"), ["'none'"]);
}

#[tokio::test]
async fn the_mail_pane_keeps_its_frame_hosts_and_loads_only_office_besides_itself() {
    let folder = folder();
    let app = xlarge_door::http::with_client(axum::Router::new(), &folder);
    let (status, pane) = fetch(app.clone(), "/addin/taskpane.html").await;
    assert_eq!(status, StatusCode::OK);
    let policy = policy(&pane);
    assert_eq!(
        sources(&policy, "frame-ancestors"),
        [
            "https://outlook.office.com",
            "https://outlook.office365.com",
            "https://outlook.live.com",
            "https://outlook-sdf.office.com",
        ]
    );
    assert_eq!(
        sources(&policy, "script-src"),
        ["'self'", "https://appsforoffice.microsoft.com"]
    );
    assert_eq!(sources(&policy, "connect-src"), ["'self'"]);
    assert_eq!(sources(&policy, "default-src"), ["'self'"]);
    assert_eq!(sources(&policy, "object-src"), ["'none'"]);
    assert_eq!(sources(&policy, "base-uri"), ["'none'"]);
    assert_eq!(sources(&policy, "form-action"), ["'self'"]);
    assert_eq!(header(&pane, "x-frame-options"), None);

    // Office's origin is the pane's alone.
    let (_, page) = fetch(app, "/").await;
    let page = header(&page, "content-security-policy").expect("a policy");
    assert!(!page.contains("appsforoffice"), "{page}");
    assert!(!page.contains("outlook"), "{page}");
    std::fs::remove_dir_all(&folder).ok();
}

#[tokio::test]
async fn a_published_site_runs_only_its_own_scripts_and_shows_any_picture() {
    async fn published() -> axum::response::Response {
        let mut response = axum::response::Html("<p>A site</p>").into_response();
        response
            .extensions_mut()
            .insert(xlarge_door::http::PublishedSite);
        response
    }
    let folder = folder();
    let app = xlarge_door::http::with_client(
        axum::Router::new().route("/about", axum::routing::get(published)),
        &folder,
    );
    let (status, headers) = fetch(app, "/about").await;
    std::fs::remove_dir_all(&folder).ok();
    assert_eq!(status, StatusCode::OK);
    let policy = policy(&headers);
    assert_eq!(sources(&policy, "script-src"), ["'self'"]);
    assert_eq!(sources(&policy, "connect-src"), ["'self'"]);
    assert_eq!(sources(&policy, "object-src"), ["'none'"]);
    assert_eq!(sources(&policy, "base-uri"), ["'none'"]);
    assert_eq!(sources(&policy, "form-action"), ["'self'"]);
    assert_eq!(sources(&policy, "frame-ancestors"), ["'none'"]);
    assert!(
        sources(&policy, "img-src")
            .iter()
            .any(|word| word == "https:")
    );
    assert_eq!(header(&headers, "x-frame-options").as_deref(), Some("DENY"));
}

#[tokio::test]
async fn a_json_answer_carries_no_page_policy() {
    async fn answer() -> axum::Json<serde_json::Value> {
        axum::Json(serde_json::json!({ "ok": true }))
    }
    let folder = folder();
    let app = xlarge_door::http::with_client(
        axum::Router::new().route("/api/v1/thing", axum::routing::get(answer)),
        &folder,
    );
    let (status, headers) = fetch(app, "/api/v1/thing").await;
    std::fs::remove_dir_all(&folder).ok();
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        header(&headers, "content-type").as_deref(),
        Some("application/json")
    );
    // As before the policy: the transport headers, and no page headers.
    assert_eq!(header(&headers, "content-security-policy"), None);
    assert_eq!(header(&headers, "x-frame-options"), None);
    assert_eq!(
        header(&headers, "referrer-policy").as_deref(),
        Some("no-referrer")
    );
    assert_eq!(
        header(&headers, "x-content-type-options").as_deref(),
        Some("nosniff")
    );
    assert_eq!(header(&headers, "strict-transport-security"), None);
}
