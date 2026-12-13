//! A connector's tokens at the edges of what they were given for (spec 211
//! §5 and §14): a token of one workspace is nothing at another's address on
//! the same server, and a refresh token the person ends from their own
//! security page stops the connector at its next call.
//!
//! Its own file, beside `connector_walks.rs`, so the walks of one server and
//! two workspaces build their own server: `many_at`, where a request reaches
//! its workspace by the address it arrived at.
#![cfg(test)]

use axum::Router;
use axum::body::Body;
use axum::http::Request;
use serde_json::{Value, json};
use tower::ServiceExt;
use xlarge_platform::db::{Db, TenantId};
use xlarge_platform::identity::{self, Role};

use crate::walk_helpers::{at, many_at, no_network};

const ACME: &str = "acme.lab.test";
const GLOBEX: &str = "globex.lab.test";
const CLAUDE: &str = "https://claude.ai/api/mcp/auth_callback";
const VERIFIER: &str = "a-verifier-long-enough-to-be-one-of-forty-three-characters";

/// Connectors offered by this server, said as `connector_walks.rs` says it,
/// so no test's settings depend on which ran first.
fn offered() {
    xlarge_platform::connector::configure(xlarge_platform::connector::Server {
        open: true,
        domain: None,
        port: 3001,
        hosted: false,
    });
}

/// The origin a host is reached at, as the connector names it.
fn origin(host: &str) -> String {
    xlarge_platform::connector::origin_of(host)
}

fn urlencode(text: &str) -> String {
    text.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => {
                (b as char).to_string()
            }
            _ => format!("%{b:02X}"),
        })
        .collect()
}

/// A request to one host, and its answer's status, headers and body.
async fn send(router: &Router, request: Request<Body>) -> (u16, axum::http::HeaderMap, Value) {
    let response = router.clone().oneshot(request).await.expect("a response");
    let status = response.status().as_u16();
    let headers = response.headers().clone();
    let bytes = axum::body::to_bytes(response.into_body(), 1 << 22)
        .await
        .expect("a body");
    (
        status,
        headers,
        serde_json::from_slice(&bytes).unwrap_or(Value::Null),
    )
}

async fn sign_in(router: &Router, host: &str, email: &str, password: &str) -> String {
    let (status, grant) = at(
        router,
        host,
        "auth.sign_in",
        json!({ "email": email, "password": password }),
        None,
    )
    .await;
    assert_eq!(status, 200, "{host}: {grant}");
    grant["token"].as_str().expect("a session").to_string()
}

async fn owner(router: &Router, host: &str) -> String {
    sign_in(router, host, "owner@example.com", "a long enough password").await
}

/// The owner opens the workspace's door for connectors.
async fn open_it(router: &Router, host: &str, owner: &str) {
    let (status, shown) = at(
        router,
        host,
        "agents.set_connector",
        json!({ "open": true, "version": 0 }),
        Some(owner),
    )
    .await;
    assert_eq!(status, 200, "{host}: {shown}");
}

/// Somebody of this role in the workspace at this host, signed in.
async fn joins(router: &Router, db: &Db, host: &str, tenant: &str, role: Role) -> String {
    let email = format!("{role}@example.com");
    let password = "a long enough password for anyone";
    let owner = owner(router, host).await;
    let (status, invited) = at(
        router,
        host,
        "identity.invite",
        json!({ "email": email, "name": role.as_str(), "role": role.as_str() }),
        Some(&owner),
    )
    .await;
    assert_eq!(status, 200, "{invited}");
    let handle = db
        .tenant(&TenantId::parse(tenant).expect("a key"))
        .await
        .expect("a handle");
    identity::set_password(&handle, &email, password)
        .await
        .expect("a password");
    sign_in(router, host, &email, password).await
}

/// A program registers itself at this host; its id.
async fn register(router: &Router, host: &str) -> String {
    let (status, _, client) = send(
        router,
        Request::builder()
            .method("POST")
            .uri("/oauth/register")
            .header("host", host)
            .header("content-type", "application/json")
            .body(Body::from(
                json!({ "client_name": "Claude", "redirect_uris": [CLAUDE],
                        "token_endpoint_auth_method": "none" })
                .to_string(),
            ))
            .expect("a request"),
    )
    .await;
    assert_eq!(status, 201, "{host}: {client}");
    client["client_id"].as_str().expect("an id").to_string()
}

/// The token endpoint at this host, with this form.
async fn exchange(router: &Router, host: &str, form: &str) -> (u16, Value) {
    let (status, _, said) = send(
        router,
        Request::builder()
            .method("POST")
            .uri("/oauth/token")
            .header("host", host)
            .header("content-type", "application/x-www-form-urlencoded")
            .body(Body::from(form.to_string()))
            .expect("a request"),
    )
    .await;
    (status, said)
}

fn refreshing(token: &str, client: &str) -> String {
    format!("grant_type=refresh_token&refresh_token={token}&client_id={client}")
}

/// One MCP request at this host, in the newer revision's shape.
async fn speak(
    router: &Router,
    host: &str,
    token: &str,
    method: &str,
    params: Value,
) -> (u16, Value) {
    let mut params = params;
    params["_meta"] = json!({ "io.modelcontextprotocol/protocolVersion": "2026-07-28" });
    let mut request = Request::builder()
        .method("POST")
        .uri("/mcp")
        .header("host", host)
        .header("content-type", "application/json")
        .header("accept", "application/json, text/event-stream")
        .header("mcp-protocol-version", "2026-07-28")
        .header("mcp-method", method)
        .header("authorization", format!("Bearer {token}"));
    if let Some(name) = params.get("name").and_then(Value::as_str) {
        request = request.header("mcp-name", name);
    }
    let body = json!({ "jsonrpc": "2.0", "id": 7, "method": method, "params": params });
    let (status, _, said) = send(
        router,
        request
            .body(Body::from(body.to_string()))
            .expect("a request"),
    )
    .await;
    (status, said)
}

/// A program holding tokens for one person of one workspace.
struct Connected {
    client: String,
    access: String,
    refresh: String,
    connector: String,
}

/// Everything up to a program holding tokens for this person, at this host.
async fn connect(router: &Router, host: &str, person: &str) -> Connected {
    let client = register(router, host).await;
    let query = format!(
        "response_type=code&client_id={client}&redirect_uri={}&code_challenge={}&code_challenge_method=S256&state=xyz&resource={}",
        urlencode(CLAUDE),
        xlarge_platform::connector::challenge_of(VERIFIER),
        urlencode(&format!("{}/mcp", origin(host))),
    );
    let (status, headers, _) = send(
        router,
        Request::builder()
            .uri(format!("/oauth/authorize?{query}"))
            .header("host", host)
            .body(Body::empty())
            .expect("a request"),
    )
    .await;
    assert!((300..400).contains(&status), "{status}");
    let location = headers["location"].to_str().expect("an address");
    let request = location
        .strip_prefix("/#connect=")
        .unwrap_or_else(|| panic!("sent to the consent screen: {location}"));
    let (status, agreed) = at(
        router,
        host,
        "agents.connect",
        json!({ "id": request }),
        Some(person),
    )
    .await;
    assert_eq!(status, 200, "{agreed}");
    let link = agreed["secretLink"].as_str().expect("where to go next");
    let code = link
        .split_once('?')
        .and_then(|(_, query)| query.split('&').find_map(|pair| pair.strip_prefix("code=")))
        .expect("a code");
    let (status, tokens) = exchange(
        router,
        host,
        &format!(
            "grant_type=authorization_code&code={code}&redirect_uri={}&client_id={client}&code_verifier={VERIFIER}&resource={}",
            urlencode(CLAUDE),
            urlencode(&format!("{}/mcp", origin(host)))
        ),
    )
    .await;
    assert_eq!(status, 200, "{tokens}");
    Connected {
        client,
        access: tokens["access_token"]
            .as_str()
            .expect("an access token")
            .into(),
        refresh: tokens["refresh_token"]
            .as_str()
            .expect("a refresh token")
            .into(),
        connector: agreed["connector"]["id"]
            .as_str()
            .expect("a connector")
            .into(),
    }
}

/// The names of the partners a session at this host lists.
async fn partners(router: &Router, host: &str, session: &str) -> Vec<String> {
    let (status, listed) = at(router, host, "partners.list", json!({}), Some(session)).await;
    assert_eq!(status, 200, "{host}: {listed}");
    listed["rows"]
        .as_array()
        .expect("rows")
        .iter()
        .filter_map(|row| row["name"].as_str().map(str::to_string))
        .collect()
}

/// **A connector's token from workspace A is nothing at workspace B's
/// address** (spec 211 §5, §14): on one server with both doors open, A's
/// access token at B's `/mcp` is the `401` that says to sign in, and B is
/// left as it was; A's refresh token at B's token endpoint is refused, under
/// A's program (unknown at B) and under one B knows, and is still A's to
/// spend at A afterwards.
#[tokio::test]
async fn a_connector_token_from_one_workspace_is_refused_at_another_workspaces_host() {
    offered();
    no_network();
    let (router, _db, _files) = many_at(None).await;
    let acme_owner = owner(&router, ACME).await;
    let globex_owner = owner(&router, GLOBEX).await;
    open_it(&router, ACME, &acme_owner).await;
    open_it(&router, GLOBEX, &globex_owner).await;
    let connected = connect(&router, ACME, &acme_owner).await;

    // At its own address the token is the connector's.
    let (status, listed) = speak(&router, ACME, &connected.access, "tools/list", json!({})).await;
    assert_eq!(status, 200, "{listed}");

    // At the other workspace's address, the same token is nobody's.
    for (method, params) in [
        ("tools/list", json!({})),
        (
            "tools/call",
            json!({ "name": "partners_create",
                    "arguments": { "name": "Carried Across", "kind": "customer" } }),
        ),
    ] {
        let (status, refused) = speak(&router, GLOBEX, &connected.access, method, params).await;
        assert_eq!(status, 401, "{method} at globex: {refused}");
        assert_eq!(refused["error"]["code"], -32001, "{refused}");
    }
    assert!(
        !partners(&router, GLOBEX, &globex_owner)
            .await
            .iter()
            .any(|name| name == "Carried Across"),
        "a token of acme wrote at globex"
    );
    let (status, theirs) = at(
        &router,
        GLOBEX,
        "agents.connectors",
        json!({}),
        Some(&globex_owner),
    )
    .await;
    assert_eq!(status, 200, "{theirs}");
    assert_eq!(
        theirs.as_array().map(Vec::len),
        Some(0),
        "globex has no connector: {theirs}"
    );

    // A's refresh token at B's token endpoint: A's program is unknown there,
    // and under a program B knows the token is no grant of B's.
    let (status, refused) = exchange(
        &router,
        GLOBEX,
        &refreshing(&connected.refresh, &connected.client),
    )
    .await;
    assert_eq!(
        (status, refused["error"].as_str()),
        (401, Some("invalid_client")),
        "{refused}"
    );
    let globex_client = register(&router, GLOBEX).await;
    let (status, refused) = exchange(
        &router,
        GLOBEX,
        &refreshing(&connected.refresh, &globex_client),
    )
    .await;
    assert_eq!(
        (status, refused["error"].as_str()),
        (400, Some("invalid_grant")),
        "{refused}"
    );

    // Neither try spent it: at its own address it is still A's next pair.
    let (status, next) = exchange(
        &router,
        ACME,
        &refreshing(&connected.refresh, &connected.client),
    )
    .await;
    assert_eq!(status, 200, "{next}");
    let (status, _) = speak(
        &router,
        GLOBEX,
        next["access_token"]
            .as_str()
            .expect("the next access token"),
        "tools/list",
        json!({}),
    )
    .await;
    assert_eq!(status, 401, "the next access token is acme's alone too");
}

/// **A refresh token the person ends from their security page stops the
/// connector's next call with `401`** (spec 211 §14): a person connects
/// Claude, Claude refreshes once so a newer refresh token exists, the person
/// ends it the way their account's connectors screen does
/// (`agents.connected`'s button, `agents.disconnect`), and the connector's
/// next `/mcp` call is `401`, and the first and the newest refresh tokens are
/// both `invalid_grant`.
#[tokio::test]
async fn a_refresh_token_revoked_from_the_security_page_stops_the_next_call_with_401() {
    offered();
    no_network();
    let (router, db, _files) = many_at(None).await;
    let owner = owner(&router, ACME).await;
    open_it(&router, ACME, &owner).await;
    let staff = joins(&router, &db, ACME, "acme", Role::Staff).await;
    let connected = connect(&router, ACME, &staff).await;

    // Claude refreshes once: the first refresh token is spent, a newer one
    // and a newer access token are held.
    let (status, next) = exchange(
        &router,
        ACME,
        &refreshing(&connected.refresh, &connected.client),
    )
    .await;
    assert_eq!(status, 200, "{next}");
    let newest = next["refresh_token"]
        .as_str()
        .expect("the newer refresh token")
        .to_string();
    let access = next["access_token"]
        .as_str()
        .expect("the newer access token")
        .to_string();
    let (status, listed) = speak(&router, ACME, &access, "tools/list", json!({})).await;
    assert_eq!(
        status, 200,
        "the connector works before it is ended: {listed}"
    );

    // The person's security page: their connectors, one of them, and its
    // button, which names this action (agents-connected.toml).
    let (status, mine) = at(&router, ACME, "agents.connectors", json!({}), Some(&staff)).await;
    assert_eq!(status, 200, "{mine}");
    assert_eq!(mine.as_array().map(Vec::len), Some(1), "{mine}");
    let (status, shown) = at(
        &router,
        ACME,
        "agents.connected",
        json!({ "id": connected.connector }),
        Some(&staff),
    )
    .await;
    assert_eq!(status, 200, "{shown}");
    let (status, ended) = at(
        &router,
        ACME,
        "agents.disconnect",
        json!({ "id": connected.connector }),
        Some(&staff),
    )
    .await;
    assert_eq!(status, 200, "{ended}");
    assert!(ended["disconnectedAt"].is_string(), "{ended}");

    // The connector's next call, with the newest access token it holds.
    let (status, refused) = speak(&router, ACME, &access, "tools/list", json!({})).await;
    assert_eq!(status, 401, "the next call after revoking: {refused}");
    let (status, refused) = speak(&router, ACME, &connected.access, "tools/list", json!({})).await;
    assert_eq!(status, 401, "the first access token too: {refused}");
    for (which, token) in [("first", connected.refresh.as_str()), ("newest", &newest)] {
        let (status, refused) =
            exchange(&router, ACME, &refreshing(token, &connected.client)).await;
        assert_eq!(
            (status, refused["error"].as_str()),
            (400, Some("invalid_grant")),
            "the {which} refresh token: {refused}"
        );
    }
}
