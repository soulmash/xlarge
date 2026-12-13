//! A workspace as a connector, end to end (spec 036): a program registers
//! itself, a person agrees on the product's own screen, the program trades its
//! code for tokens and calls the workspace over MCP as that person — shown
//! only what their lending names, masked at the owner's level, and every call
//! in the chain with the person, the connector and the lending.
#![cfg(test)]

mod editor;
mod pay;
mod screens;

use axum::body::Body;
use axum::http::Request;
use serde_json::{Value, json};
use xlarge_platform::identity::Role;

use crate::walk_helpers::{Fixture, ready};

const HOST: &str = "acme.localhost:3001";
const ORIGIN: &str = "http://acme.localhost:3001";
const CLAUDE: &str = "https://claude.ai/api/mcp/auth_callback";
const VERIFIER: &str = "a-verifier-long-enough-to-be-one-of-forty-three-characters";

fn challenge() -> String {
    xlarge_platform::connector::challenge_of(VERIFIER)
}

/// Connectors offered by this server, for every test in this process.
fn offered() {
    xlarge_platform::connector::configure(xlarge_platform::connector::Server {
        open: true,
        domain: None,
        port: 3001,
        hosted: false,
    });
}

async fn call(fixture: &Fixture, token: &str, action: &str, context: Value) -> (u16, Value) {
    fixture
        .post(
            json!({ "surfaceId": "", "action": action, "context": context }),
            Some(token),
        )
        .await
}

async fn open_it(fixture: &Fixture, owner: &str) {
    let (status, shown) = call(
        fixture,
        owner,
        "agents.set_connector",
        json!({ "open": true, "version": 0 }),
    )
    .await;
    assert_eq!(status, 200, "{shown}");
    assert_eq!(shown["setting"]["open"], true);
    assert_eq!(
        shown["setting"]["level"], "masked",
        "masked until the owner says otherwise"
    );
}

async fn get(fixture: &Fixture, uri: &str) -> (u16, Value) {
    fixture
        .send_json(
            Request::builder()
                .uri(uri)
                .header("host", HOST)
                .body(Body::empty())
                .expect("a request"),
        )
        .await
}

/// A request and every header of the answer that matters here.
async fn raw(fixture: &Fixture, request: Request<Body>) -> (u16, axum::http::HeaderMap, Value) {
    use tower::ServiceExt;
    let response = fixture.router().oneshot(request).await.expect("a response");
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

async fn register(fixture: &Fixture, uris: &[&str]) -> (u16, Value) {
    fixture
        .send_json(
            Request::builder()
                .method("POST")
                .uri("/oauth/register")
                .header("host", HOST)
                .header("content-type", "application/json")
                .body(Body::from(
                    json!({ "client_name": "Claude", "redirect_uris": uris,
                            "token_endpoint_auth_method": "none" })
                    .to_string(),
                ))
                .expect("a request"),
        )
        .await
}

/// The program asks for a person's consent; the browser is sent on to the
/// product's own screen, and the request's id is what it carries there.
async fn authorize(fixture: &Fixture, client: &str, redirect: &str) -> String {
    authorize_asking(fixture, client, redirect, None).await
}

/// Where asking for consent with these scopes sends the browser.
async fn sent_to(fixture: &Fixture, client: &str, redirect: &str, scope: Option<&str>) -> String {
    let mut query = format!(
        "response_type=code&client_id={client}&redirect_uri={}&code_challenge={}&code_challenge_method=S256&state=xyz&resource={}",
        urlencode(redirect),
        challenge(),
        urlencode(&format!("{ORIGIN}/mcp")),
    );
    if let Some(scope) = scope {
        query.push_str(&format!("&scope={}", urlencode(scope)));
    }
    let (status, headers, _) = raw(
        fixture,
        Request::builder()
            .uri(format!("/oauth/authorize?{query}"))
            .header("host", HOST)
            .body(Body::empty())
            .expect("a request"),
    )
    .await;
    assert!((300..400).contains(&status), "{status}");
    headers["location"]
        .to_str()
        .expect("an address")
        .to_string()
}

/// The program asks for a person's consent with these scopes (spec 211).
async fn authorize_asking(
    fixture: &Fixture,
    client: &str,
    redirect: &str,
    scope: Option<&str>,
) -> String {
    let query = format!(
        "response_type=code&client_id={client}&redirect_uri={}&code_challenge={}&code_challenge_method=S256&state=xyz&resource={}{}",
        urlencode(redirect),
        challenge(),
        urlencode(&format!("{ORIGIN}/mcp")),
        scope
            .map(|scope| format!("&scope={}", urlencode(scope)))
            .unwrap_or_default(),
    );
    let (status, headers, _) = raw(
        fixture,
        Request::builder()
            .uri(format!("/oauth/authorize?{query}"))
            .header("host", HOST)
            .body(Body::empty())
            .expect("a request"),
    )
    .await;
    assert!((300..400).contains(&status), "{status}");
    let location = headers["location"]
        .to_str()
        .expect("an address")
        .to_string();
    location
        .strip_prefix("/#connect=")
        .unwrap_or_else(|| panic!("sent to the consent screen: {location}"))
        .to_string()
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

/// A value of the query of an address.
fn query_value(address: &str, key: &str) -> Option<String> {
    let query = address.split_once('?')?.1;
    query.split('&').find_map(|pair| {
        let (k, v) = pair.split_once('=')?;
        (k == key).then(|| percent_decode(v))
    })
}

fn percent_decode(text: &str) -> String {
    let bytes = text.replace('+', " ").into_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        let byte = (bytes[i] == b'%' && i + 2 < bytes.len())
            .then(|| std::str::from_utf8(&bytes[i + 1..i + 3]).ok())
            .flatten()
            .and_then(|hex| u8::from_str_radix(hex, 16).ok());
        match byte {
            Some(byte) => {
                out.push(byte);
                i += 3;
            }
            None => {
                out.push(bytes[i]);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).to_string()
}

async fn exchange(fixture: &Fixture, form: &str) -> (u16, Value) {
    fixture
        .send_json(
            Request::builder()
                .method("POST")
                .uri("/oauth/token")
                .header("host", HOST)
                .header("content-type", "application/x-www-form-urlencoded")
                .body(Body::from(form.to_string()))
                .expect("a request"),
        )
        .await
}

/// One MCP request: in the newer revision's shape, with the headers it
/// mirrors, or in the older one's.
async fn speak(
    fixture: &Fixture,
    token: Option<&str>,
    method: &str,
    params: Value,
    modern: bool,
) -> (u16, axum::http::HeaderMap, Value) {
    let mut params = params;
    let mut request = Request::builder()
        .method("POST")
        .uri("/mcp")
        .header("host", HOST)
        .header("content-type", "application/json")
        .header("accept", "application/json, text/event-stream");
    if modern {
        params["_meta"] = json!({ "io.modelcontextprotocol/protocolVersion": "2026-07-28" });
        request = request
            .header("mcp-protocol-version", "2026-07-28")
            .header("mcp-method", method);
        if let Some(name) = params.get("name").and_then(Value::as_str) {
            request = request.header("mcp-name", name);
        }
    } else {
        request = request.header("mcp-protocol-version", "2025-06-18");
    }
    if let Some(token) = token {
        request = request.header("authorization", format!("Bearer {token}"));
    }
    let body = json!({ "jsonrpc": "2.0", "id": 7, "method": method, "params": params });
    raw(
        fixture,
        request
            .body(Body::from(body.to_string()))
            .expect("a request"),
    )
    .await
}

/// Everything up to a program holding tokens for one person.
struct Connected {
    client: String,
    access: String,
    refresh: String,
    connector: String,
    person: String,
}

async fn connect(fixture: &Fixture, person: &str) -> Connected {
    connect_granting(fixture, person, None, json!({})).await.0
}

/// A program asks for these scopes, the person agrees ticking what
/// `agreeing` says, and the program trades its code: the tokens' answer too.
async fn connect_granting(
    fixture: &Fixture,
    person: &str,
    scope: Option<&str>,
    agreeing: Value,
) -> (Connected, Value) {
    let (status, client) = register(fixture, &[CLAUDE]).await;
    assert_eq!(status, 201, "{client}");
    let client = client["client_id"].as_str().expect("an id").to_string();
    let request = authorize_asking(fixture, &client, CLAUDE, scope).await;
    let mut agreeing = agreeing;
    agreeing["id"] = json!(request);
    let (status, agreed) = call(fixture, person, "agents.connect", agreeing).await;
    assert_eq!(status, 200, "{agreed}");
    let link = agreed["secretLink"].as_str().expect("where to go next");
    let code = query_value(link, "code").expect("a code");
    let (status, tokens) = exchange(
        fixture,
        &format!(
            "grant_type=authorization_code&code={code}&redirect_uri={}&client_id={client}&code_verifier={VERIFIER}&resource={}",
            urlencode(CLAUDE),
            urlencode(&format!("{ORIGIN}/mcp"))
        ),
    )
    .await;
    assert_eq!(status, 200, "{tokens}");
    let connected = Connected {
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
        person: agreed["connector"]["person"]
            .as_str()
            .expect("a person")
            .into(),
    };
    (connected, tokens)
}

/// **A workspace whose owner has not opened it answers none of it**, and one
/// whose owner has says where to sign in, in the RFCs' words.
#[tokio::test]
async fn a_workspace_answers_as_a_connector_only_once_its_owner_opens_it() {
    offered();
    let fixture = ready().await;
    let owner = fixture.owner().await;
    for uri in [
        "/.well-known/oauth-protected-resource/mcp",
        "/.well-known/oauth-authorization-server",
    ] {
        let (status, said) = get(&fixture, uri).await;
        assert_eq!(status, 404, "{uri}: {said}");
    }
    let (status, _, _) = speak(&fixture, None, "tools/list", json!({}), true).await;
    assert_eq!(status, 404, "closed is closed, signed in or not");

    open_it(&fixture, &owner).await;
    let (status, resource) = get(&fixture, "/.well-known/oauth-protected-resource/mcp").await;
    assert_eq!(status, 200, "{resource}");
    assert_eq!(resource["resource"], format!("{ORIGIN}/mcp"));
    assert_eq!(resource["authorization_servers"], json!([ORIGIN]));
    let (status, server) = get(&fixture, "/.well-known/oauth-authorization-server").await;
    assert_eq!(status, 200, "{server}");
    assert_eq!(
        server["issuer"], ORIGIN,
        "the issuer is the address it was fetched from"
    );
    assert_eq!(server["code_challenge_methods_supported"], json!(["S256"]));
    assert_eq!(
        server["token_endpoint_auth_methods_supported"],
        json!(["none"])
    );
    assert_eq!(
        server["registration_endpoint"],
        format!("{ORIGIN}/oauth/register")
    );

    // Asked without a token, the endpoint says where to sign in: the 401
    // that starts a client's sign-in.
    let (status, headers, _) = speak(&fixture, None, "tools/list", json!({}), true).await;
    assert_eq!(status, 401);
    let challenge = headers["www-authenticate"].to_str().expect("a challenge");
    assert!(
        challenge.contains(&format!(
            "resource_metadata=\"{ORIGIN}/.well-known/oauth-protected-resource/mcp\""
        )),
        "{challenge}"
    );
}

/// **A person lets Claude read for them, and Claude reads what they may read,
/// masked**: the default set lends every read and no write, the tools offered
/// are those, a personal field arrives as a mark, a write is refused as not
/// lent, and the chain names the person, the agent, the lending and the
/// connector for every call — a read by how many records, never what it said.
#[tokio::test]
async fn a_person_lets_claude_read_for_them_and_claude_reads_masked() {
    offered();
    let fixture = ready().await;
    let owner = fixture.owner().await;
    open_it(&fixture, &owner).await;
    let (status, _) = call(
        &fixture,
        &owner,
        "partners.create",
        json!({ "name": "Zephyrine Kimya", "kind": "customer",
                "email": "orders@zephyrine.example", "phone": "+90 212 555 0101" }),
    )
    .await;
    assert_eq!(status, 200);
    let operator = fixture.joins(Role::Operator).await;

    // The consent screen: who is asking, and where the person goes back to.
    let (status, client) = register(&fixture, &[CLAUDE]).await;
    assert_eq!(status, 201, "{client}");
    assert!(
        client.get("client_secret").is_none(),
        "a program holds no secret"
    );
    let client_id = client["client_id"].as_str().expect("an id").to_string();
    let request = authorize(&fixture, &client_id, CLAUDE).await;
    let (status, asking) = call(
        &fixture,
        &operator,
        "agents.connect_request",
        json!({ "id": request }),
    )
    .await;
    assert_eq!(status, 200, "{asking}");
    assert_eq!(asking["client"], "Claude");
    assert_eq!(asking["redirectHost"], "claude.ai");
    assert_eq!(asking["loopback"], false);
    assert_eq!(asking["rights"], "agents.reading");

    // Agreeing sends the browser back with a code, the state and the issuer;
    // the chain keeps the link as a secret.
    let (status, agreed) = call(
        &fixture,
        &operator,
        "agents.connect",
        json!({ "id": request }),
    )
    .await;
    assert_eq!(status, 200, "{agreed}");
    let link = agreed["secretLink"].as_str().expect("where to go next");
    assert!(link.starts_with(CLAUDE), "{link}");
    assert_eq!(query_value(link, "state").as_deref(), Some("xyz"));
    assert_eq!(query_value(link, "iss").as_deref(), Some(ORIGIN));
    let code = query_value(link, "code").expect("a code");
    let handle = fixture.db.tenant(&fixture.tenant).await.expect("a handle");
    let consented = xlarge_platform::audit::head(&handle)
        .await
        .expect("the chain")
        .expect("an entry");
    assert_eq!(consented.action, "agents.connect");
    assert_eq!(
        consented.after.as_ref().expect("an after")["secretLink"],
        "[redacted]",
        "the code is no business of the chain's"
    );
    // A request is answered once.
    let (status, again) = call(
        &fixture,
        &operator,
        "agents.connect",
        json!({ "id": request }),
    )
    .await;
    assert_ne!(status, 200, "{again}");

    // The code, with a wrong verifier, is refused; with the right one, it is
    // tokens; spent, it is refused, however it is brought.
    let form = |verifier: &str| {
        format!(
            "grant_type=authorization_code&code={code}&redirect_uri={}&client_id={client_id}&code_verifier={verifier}",
            urlencode(CLAUDE)
        )
    };
    let (status, wrong) = exchange(
        &fixture,
        &form("another-verifier-long-enough-to-be-one-of-forty-three"),
    )
    .await;
    assert_eq!(
        (status, wrong["error"].as_str()),
        (400, Some("invalid_grant"))
    );
    // A wrong verifier spends the code: a guess is not a second try.
    let (status, spent) = exchange(&fixture, &form(VERIFIER)).await;
    assert_eq!(
        (status, spent["error"].as_str()),
        (400, Some("invalid_grant")),
        "{spent}"
    );

    // Again, rightly this time.
    let connected = connect(&fixture, &operator).await;

    // The older revision's handshake, answered in its own shape.
    let (status, _, hello) = speak(
        &fixture,
        Some(&connected.access),
        "initialize",
        json!({ "protocolVersion": "2025-06-18", "capabilities": {},
                "clientInfo": { "name": "claude-ai", "version": "1" } }),
        false,
    )
    .await;
    assert_eq!(status, 200, "{hello}");
    assert_eq!(hello["result"]["protocolVersion"], "2025-06-18");
    assert!(hello["result"].get("resultType").is_none(), "{hello}");

    // The tools offered are the reads this person may make, and only those.
    let (status, _, listed) = speak(
        &fixture,
        Some(&connected.access),
        "tools/list",
        json!({}),
        true,
    )
    .await;
    assert_eq!(status, 200, "{listed}");
    assert_eq!(listed["result"]["cacheScope"], "private");
    let names: Vec<&str> = listed["result"]["tools"]
        .as_array()
        .expect("tools")
        .iter()
        .map(|tool| tool["name"].as_str().expect("a name"))
        .collect();
    assert!(names.contains(&"partners_list"), "{names:?}");
    for never in [
        "partners_create",
        "agents_lend",
        "support_threads",
        "apikeys_list",
    ] {
        assert!(!names.contains(&never), "{never} offered: {names:?}");
    }

    // A read: the partner is there, and its personal fields are marks.
    let (status, _, read) = speak(
        &fixture,
        Some(&connected.access),
        "tools/call",
        json!({ "name": "partners_list", "arguments": {} }),
        true,
    )
    .await;
    assert_eq!(status, 200, "{read}");
    assert_eq!(read["result"]["isError"], false, "{read}");
    let text = read["result"]["structuredContent"].to_string();
    assert!(!text.contains("orders@zephyrine.example"), "{text}");
    assert!(!text.contains("555 0101"), "{text}");
    assert!(text.contains("[masked]"), "{text}");

    // A write is refused as not lent, in the product's own words.
    let (status, _, write) = speak(
        &fixture,
        Some(&connected.access),
        "tools/call",
        json!({ "name": "partners_create", "arguments": { "name": "Should not exist" } }),
        true,
    )
    .await;
    assert_eq!(status, 200, "{write}");
    assert_eq!(write["result"]["isError"], true);
    assert_eq!(
        write["result"]["structuredContent"]["code"],
        "agent.not_lent"
    );

    // The chain: the read, by the person, through an agent, under the lending,
    // through this connector.
    let entry = xlarge_platform::audit::head(&handle)
        .await
        .expect("the chain")
        .expect("an entry");
    assert_eq!(entry.action, "partners.list");
    assert_eq!(entry.actor, connected.person);
    assert_eq!(entry.kind, "agent");
    assert!(entry.lending.is_some(), "{entry:?}");
    assert_eq!(
        entry.connector.as_deref(),
        Some(connected.connector.as_str())
    );
    assert!(
        entry.after.as_ref().expect("an after")["records"]
            .as_u64()
            .is_some_and(|records| records >= 1),
        "{entry:?}"
    );
    assert!(
        matches!(
            xlarge_platform::audit::verify(&handle)
                .await
                .expect("a verdict"),
            xlarge_platform::audit::Verdict::Whole { .. }
        ),
        "the chain is whole with the connector in it"
    );

    // The owner turns the level to whole: the agent is shown the answer.
    let (_, shown) = call(&fixture, &owner, "agents.connector", json!({})).await;
    let version = shown["setting"]["version"].clone();
    let (status, _) = call(
        &fixture,
        &owner,
        "agents.set_connector",
        json!({ "level": "full", "version": version }),
    )
    .await;
    assert_eq!(status, 200);
    let (_, _, whole) = speak(
        &fixture,
        Some(&connected.access),
        "tools/call",
        json!({ "name": "partners_list", "arguments": {} }),
        true,
    )
    .await;
    assert!(
        whole["result"]["structuredContent"]
            .to_string()
            .contains("orders@zephyrine.example"),
        "{whole}"
    );
}

/// **A connector's token opens its own door and no other, and a person's
/// session opens no connector's.**
#[tokio::test]
async fn a_connectors_token_is_for_its_own_door_alone() {
    offered();
    let fixture = ready().await;
    let owner = fixture.owner().await;
    open_it(&fixture, &owner).await;
    let connected = connect(&fixture, &owner).await;

    let (status, refused) = call(&fixture, &connected.access, "partners.list", json!({})).await;
    assert_eq!(status, 403, "{refused}");
    assert_eq!(refused["code"], "identity.not_a_session");

    let (status, _, _) = speak(&fixture, Some(&owner), "tools/list", json!({}), true).await;
    assert_eq!(status, 401, "a person's session is no connector's token");
}

/// **A refresh token is spent once and hands out the next; disconnecting ends
/// the access token at once and the refresh tokens with it.**
#[tokio::test]
async fn a_refresh_token_is_spent_once_and_disconnecting_ends_everything() {
    offered();
    let fixture = ready().await;
    let owner = fixture.owner().await;
    open_it(&fixture, &owner).await;
    let staff = fixture.joins(Role::Staff).await;
    let connected = connect(&fixture, &staff).await;
    let refresh = |token: &str| {
        format!(
            "grant_type=refresh_token&refresh_token={token}&client_id={}",
            connected.client
        )
    };
    let (status, next) = exchange(&fixture, &refresh(&connected.refresh)).await;
    assert_eq!(status, 200, "{next}");
    let (status, again) = exchange(&fixture, &refresh(&connected.refresh)).await;
    assert_eq!(
        (status, again["error"].as_str()),
        (400, Some("invalid_grant"))
    );

    // The person ends it from their own list.
    let (status, mine) = call(&fixture, &staff, "agents.connectors", json!({})).await;
    assert_eq!(status, 200, "{mine}");
    assert_eq!(mine.as_array().map(Vec::len), Some(1));
    let (status, ended) = call(
        &fixture,
        &staff,
        "agents.disconnect",
        json!({ "id": connected.connector }),
    )
    .await;
    assert_eq!(status, 200, "{ended}");
    assert!(ended["disconnectedAt"].is_string());

    let (status, _, _) = speak(
        &fixture,
        Some(&connected.access),
        "tools/list",
        json!({}),
        true,
    )
    .await;
    assert_eq!(status, 401, "the access token ended at once");
    let newest = next["refresh_token"]
        .as_str()
        .expect("the next refresh token");
    let (status, _) = exchange(&fixture, &refresh(newest)).await;
    assert_eq!(status, 400, "and the refresh token with it");
}

/// **The newer revision's headers must say what its body says**, and a
/// revision this server does not speak is refused with the ones it does.
#[tokio::test]
async fn the_newer_revisions_headers_are_checked_against_its_body() {
    offered();
    let fixture = ready().await;
    let owner = fixture.owner().await;
    open_it(&fixture, &owner).await;
    let connected = connect(&fixture, &owner).await;

    let body = json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/call",
                       "params": { "name": "partners_list", "arguments": {},
                                   "_meta": { "io.modelcontextprotocol/protocolVersion": "2026-07-28" } } });
    let (status, _, mismatch) = raw(
        &fixture,
        Request::builder()
            .method("POST")
            .uri("/mcp")
            .header("host", HOST)
            .header("authorization", format!("Bearer {}", connected.access))
            .header("mcp-protocol-version", "2026-07-28")
            .header("mcp-method", "tools/call")
            .header("mcp-name", "partners_create")
            .body(Body::from(body.to_string()))
            .expect("a request"),
    )
    .await;
    assert_eq!(status, 400);
    assert_eq!(mismatch["error"]["code"], -32020);

    let old = json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/list",
                      "params": { "_meta": { "io.modelcontextprotocol/protocolVersion": "2030-01-01" } } });
    let (status, _, refused) = raw(
        &fixture,
        Request::builder()
            .method("POST")
            .uri("/mcp")
            .header("host", HOST)
            .header("authorization", format!("Bearer {}", connected.access))
            .header("mcp-protocol-version", "2030-01-01")
            .header("mcp-method", "tools/list")
            .body(Body::from(old.to_string()))
            .expect("a request"),
    )
    .await;
    assert_eq!(status, 400, "{refused}");
    assert_eq!(refused["error"]["code"], -32022);
    assert_eq!(refused["error"]["data"]["requested"], "2030-01-01");

    let (status, _, _) = raw(
        &fixture,
        Request::builder()
            .uri("/mcp")
            .header("host", HOST)
            .body(Body::empty())
            .expect("a request"),
    )
    .await;
    assert_eq!(status, 405, "no stream to open in this revision");
}

/// **A program is sent back only where it registered**: another address is
/// refused at the door and the browser goes nowhere; a loopback address
/// matches on any port, as a program on somebody's machine draws one anew.
#[tokio::test]
async fn a_program_is_sent_back_only_where_it_registered() {
    offered();
    let fixture = ready().await;
    let owner = fixture.owner().await;
    open_it(&fixture, &owner).await;
    let (status, client) = register(&fixture, &["http://localhost/callback"]).await;
    assert_eq!(status, 201, "{client}");
    let client = client["client_id"].as_str().expect("an id").to_string();

    let (status, _, refused) = raw(
        &fixture,
        Request::builder()
            .uri(format!(
                "/oauth/authorize?response_type=code&client_id={client}&redirect_uri={}&code_challenge={}&code_challenge_method=S256",
                urlencode("https://evil.example/callback"),
                challenge()
            ))
            .header("host", HOST)
            .body(Body::empty())
            .expect("a request"),
    )
    .await;
    assert_eq!(status, 400, "{refused}");

    let request = authorize(&fixture, &client, "http://localhost:53123/callback").await;
    let (status, asking) = call(
        &fixture,
        &owner,
        "agents.connect_request",
        json!({ "id": request }),
    )
    .await;
    assert_eq!(status, 200, "{asking}");
    assert_eq!(asking["loopback"], true, "the screen warns");

    let (status, unregistered) = register(&fixture, &["http://claude.ai/callback"]).await;
    assert_eq!(status, 400, "plain http to somewhere else: {unregistered}");
}

/// **The set a connector is lent unless its person chooses another reads and
/// never writes**, and holds none of the machinery of trust nor anybody's
/// conversations with the team.
#[test]
fn the_reading_set_reads_and_never_writes() {
    let registry = crate::modules::registry().expect("a registry");
    let set = registry
        .rights(xlarge_platform::connector::READING)
        .expect("the reading set");
    assert!(set.actions.len() > 50, "{}", set.actions.len());
    for name in &set.actions {
        let def = registry.get(name).expect("an action");
        assert_eq!(
            def.kind,
            xlarge_platform::registry::ActionKind::Read,
            "{name}"
        );
        assert!(
            !xlarge_platform::connector::NEVER_LENT
                .iter()
                .any(|prefix| name.starts_with(prefix)),
            "{name}"
        );
    }
    if std::env::var("SHOW_READING").is_ok() {
        let mut by_module = std::collections::BTreeMap::<&str, Vec<&str>>::new();
        for name in &set.actions {
            by_module
                .entry(name.split('.').next().unwrap_or(""))
                .or_default()
                .push(name);
        }
        for (module, names) in by_module {
            println!("{module}: {}", names.join(" "));
        }
    }
}

/// **A code is spent once, however many bring it at the same moment**, and so
/// is a refresh token: eight at once, one set of tokens (ADR 0014; the guard
/// is the one statement that writes the code's own record as spent).
#[tokio::test]
async fn eight_bringing_one_code_at_once_get_one_set_of_tokens() {
    offered();
    let fixture = std::sync::Arc::new(ready().await);
    let owner = fixture.owner().await;
    open_it(&fixture, &owner).await;
    let (_, client) = register(&fixture, &[CLAUDE]).await;
    let client = client["client_id"].as_str().expect("an id").to_string();
    let request = authorize(&fixture, &client, CLAUDE).await;
    let (_, agreed) = call(&fixture, &owner, "agents.connect", json!({ "id": request })).await;
    let code = query_value(agreed["secretLink"].as_str().expect("a link"), "code").expect("a code");
    let form = format!(
        "grant_type=authorization_code&code={code}&redirect_uri={}&client_id={client}&code_verifier={VERIFIER}",
        urlencode(CLAUDE)
    );
    let race = |form: String| {
        let tries: Vec<_> = (0..8)
            .map(|_| {
                let fixture = fixture.clone();
                let form = form.clone();
                tokio::spawn(async move { exchange(&fixture, &form).await })
            })
            .collect();
        async move {
            let mut answers = Vec::new();
            for one in tries {
                answers.push(one.await.expect("a try"));
            }
            answers
        }
    };
    let answers = race(form).await;
    let won: Vec<&Value> = answers
        .iter()
        .filter(|(status, _)| *status == 200)
        .map(|(_, body)| body)
        .collect();
    assert_eq!(won.len(), 1, "{answers:?}");

    let refresh = won[0]["refresh_token"].as_str().expect("a refresh token");
    let answers = race(format!(
        "grant_type=refresh_token&refresh_token={refresh}&client_id={client}"
    ))
    .await;
    assert_eq!(
        answers.iter().filter(|(status, _)| *status == 200).count(),
        1,
        "{answers:?}"
    );
}

// ---------------------------------------------------------------------------
// Scopes (spec 211 §2): a connector holds a lending per scope its person
// ticked, reading and each module it may write.

/// The scopes in one metadata document, in its order.
fn scopes_in(said: &Value) -> Vec<String> {
    said["scopes_supported"]
        .as_array()
        .unwrap_or_else(|| panic!("scopes_supported: {said}"))
        .iter()
        .map(|scope| scope.as_str().expect("a scope").to_string())
        .collect()
}

/// A tool's answer: whether it was refused, and in what words.
fn refusal(answer: &Value) -> (bool, String) {
    (
        answer["result"]["isError"] == true,
        answer["result"]["structuredContent"]["code"]
            .as_str()
            .unwrap_or_default()
            .to_string(),
    )
}

/// The lending a connector holds of one set, by id.
async fn lending_of(fixture: &Fixture, person: &str, connector: &str, rights: &str) -> String {
    let (status, held) = call(
        fixture,
        person,
        "agents.connected",
        json!({ "id": connector }),
    )
    .await;
    assert_eq!(status, 200, "{held}");
    held["lendings"]
        .as_array()
        .unwrap_or_else(|| panic!("its lendings: {held}"))
        .iter()
        .find(|lent| lent["rights"] == rights)
        .and_then(|lent| lent["id"].as_str())
        .unwrap_or_else(|| panic!("no {rights} in {held}"))
        .to_string()
}

/// **Both metadata documents list the scopes**: reading first, then one
/// write scope per module with writes to lend, each the name of a set the
/// registry made, and none for the machinery of trust.
#[tokio::test]
async fn scopes_supported_is_in_both_metadata_documents() {
    offered();
    let fixture = ready().await;
    let owner = fixture.owner().await;
    open_it(&fixture, &owner).await;
    let registry = crate::modules::registry().expect("a registry");
    let (_, resource) = get(&fixture, "/.well-known/oauth-protected-resource/mcp").await;
    let (_, server) = get(&fixture, "/.well-known/oauth-authorization-server").await;
    let (resource, server) = (scopes_in(&resource), scopes_in(&server));
    assert_eq!(resource, server, "the two documents say the same");
    assert_eq!(resource.first().map(String::as_str), Some("xl.read"));
    for module in ["crm", "partners", "sales"] {
        assert!(
            resource.contains(&format!("xl.write.{module}")),
            "{module}: {resource:?}"
        );
    }
    for scope in &resource[1..] {
        let module = scope.strip_prefix("xl.write.").expect("a write scope");
        let set = registry
            .rights(&format!("{module}.agent_writes"))
            .unwrap_or_else(|| panic!("{scope} lends no set"));
        for name in &set.actions {
            let def = registry.get(name).expect("an action");
            assert_eq!(
                def.kind,
                xlarge_platform::registry::ActionKind::Write,
                "{name}"
            );
            assert_eq!(xlarge_platform::entitlement::module_of(name), module);
        }
    }
    for never in ["agents", "auth", "identity", "audit", "apikeys"] {
        assert!(
            !resource.contains(&format!("xl.write.{never}")),
            "{never}: {resource:?}"
        );
    }
}

/// **A scope this workspace does not offer is refused as `invalid_scope`**,
/// at the program's own address, never quietly dropped; one it offers, and
/// none at all, go on to the consent screen.
#[tokio::test]
async fn an_unknown_scope_is_refused_as_invalid_scope() {
    offered();
    let fixture = ready().await;
    let owner = fixture.owner().await;
    open_it(&fixture, &owner).await;
    let (_, client) = register(&fixture, &[CLAUDE]).await;
    let client = client["client_id"].as_str().expect("an id").to_string();
    for unknown in [
        "xl.read xl.write.nowhere",
        "xl.admin",
        "xl.write.",
        "xl.write.crm.more",
        "agents.reading",
    ] {
        let location = sent_to(&fixture, &client, CLAUDE, Some(unknown)).await;
        assert!(location.starts_with(CLAUDE), "{unknown}: {location}");
        assert_eq!(
            query_value(&location, "error").as_deref(),
            Some("invalid_scope"),
            "{unknown}: {location}"
        );
        assert_eq!(query_value(&location, "state").as_deref(), Some("xyz"));
    }
    for known in [None, Some("xl.read"), Some("xl.read xl.write.crm")] {
        let location = sent_to(&fixture, &client, CLAUDE, known).await;
        assert!(location.starts_with("/#connect="), "{known:?}: {location}");
    }
}

/// **A token granted `xl.read` alone is refused every write with
/// `agent.not_lent`**: every write of the build, called through the door. A
/// write only a guest's pass or a customer's portal makes is refused as
/// such first, and one of a module this workspace does not have is refused
/// as not enabled first; nothing written goes through.
#[tokio::test]
async fn a_token_granted_reading_alone_is_refused_every_write() {
    offered();
    let fixture = ready().await;
    let owner = fixture.owner().await;
    open_it(&fixture, &owner).await;
    let (connected, tokens) = connect_granting(&fixture, &owner, Some("xl.read"), json!({})).await;
    assert_eq!(tokens["scope"], "xl.read", "{tokens}");
    let registry = crate::modules::registry().expect("a registry");
    let handle = fixture.db.tenant(&fixture.tenant).await.expect("a handle");
    let entries = xlarge_platform::audit::all(&handle)
        .await
        .expect("the chain")
        .len();
    let mut not_lent = 0;
    for def in registry
        .iter()
        .filter(|def| def.kind == xlarge_platform::registry::ActionKind::Write)
    {
        let (status, _, answer) = speak(
            &fixture,
            Some(&connected.access),
            "tools/call",
            json!({ "name": def.name.replace('.', "_"), "arguments": {} }),
            true,
        )
        .await;
        assert_eq!(status, 200, "{}: {answer}", def.name);
        let (refused, code) = refusal(&answer);
        assert!(refused, "{} went through: {answer}", def.name);
        if xlarge_platform::permission::is_for_a_guest(def.permission) {
            assert_eq!(code, "guest.only_for_a_guest", "{}", def.name);
        } else if def.permission.ends_with(".portal") {
            assert_eq!(code, "portal.only_for_a_customer", "{}", def.name);
        } else if code == "entitlement.not_enabled" {
            // A module of the build this workspace does not have.
        } else {
            assert_eq!(code, "agent.not_lent", "{}", def.name);
            not_lent += 1;
        }
    }
    assert!(not_lent > 100, "{not_lent}");
    assert_eq!(
        xlarge_platform::audit::all(&handle)
            .await
            .expect("the chain")
            .len(),
        entries,
        "nothing refused is in the chain"
    );
}

/// **A token with `xl.write.crm` writes CRM and nothing else**: it is offered
/// CRM's writes and no other module's, a lead it makes is in the chain under
/// the CRM lending, a read still spends reading, and another module's write
/// is refused as not lent.
#[tokio::test]
async fn a_token_with_crm_writes_writes_crm_and_is_refused_a_write_elsewhere() {
    offered();
    let fixture = ready().await;
    let owner = fixture.owner().await;
    open_it(&fixture, &owner).await;
    let operator = fixture.joins(Role::Operator).await;
    let (connected, tokens) = connect_granting(
        &fixture,
        &operator,
        Some("xl.read xl.write.crm"),
        json!({ "writes": ["xl.write.crm"] }),
    )
    .await;
    assert_eq!(tokens["scope"], "xl.read xl.write.crm", "{tokens}");

    let (_, _, listed) = speak(
        &fixture,
        Some(&connected.access),
        "tools/list",
        json!({}),
        true,
    )
    .await;
    let names: Vec<&str> = listed["result"]["tools"]
        .as_array()
        .expect("tools")
        .iter()
        .map(|tool| tool["name"].as_str().expect("a name"))
        .collect();
    assert!(names.contains(&"crm_create"), "{names:?}");
    assert!(names.contains(&"partners_list"), "{names:?}");
    assert!(!names.contains(&"partners_create"), "{names:?}");

    let (_, _, made) = speak(
        &fixture,
        Some(&connected.access),
        "tools/call",
        json!({ "name": "crm_create", "arguments": { "title": "Chemistry fair" } }),
        true,
    )
    .await;
    assert_eq!(refusal(&made), (false, String::new()), "{made}");
    let handle = fixture.db.tenant(&fixture.tenant).await.expect("a handle");
    let entry = xlarge_platform::audit::head(&handle)
        .await
        .expect("the chain")
        .expect("an entry");
    assert_eq!(entry.action, "crm.create");
    assert_eq!(entry.kind, "agent");
    assert_eq!(entry.actor, connected.person);
    let crm = lending_of(
        &fixture,
        &operator,
        &connected.connector,
        "crm.agent_writes",
    )
    .await;
    let reading = lending_of(&fixture, &operator, &connected.connector, "agents.reading").await;
    assert_ne!(crm, reading, "a lending each, each with its own rate");
    assert_eq!(
        entry.lending.as_deref(),
        Some(crm.as_str()),
        "the chain names the lending used"
    );
    assert_eq!(
        entry.connector.as_deref(),
        Some(connected.connector.as_str())
    );

    let (_, _, read) = speak(
        &fixture,
        Some(&connected.access),
        "tools/call",
        json!({ "name": "partners_list", "arguments": {} }),
        true,
    )
    .await;
    assert!(!refusal(&read).0, "{read}");
    let entry = xlarge_platform::audit::head(&handle)
        .await
        .expect("the chain")
        .expect("an entry");
    assert_eq!(entry.action, "partners.list");
    assert_eq!(entry.lending.as_deref(), Some(reading.as_str()));

    let (_, _, elsewhere) = speak(
        &fixture,
        Some(&connected.access),
        "tools/call",
        json!({ "name": "partners_create", "arguments": { "name": "Should not exist" } }),
        true,
    )
    .await;
    assert_eq!(
        refusal(&elsewhere),
        (true, "agent.not_lent".to_string()),
        "{elsewhere}"
    );
}

/// **A scope never widens a role**: a person whose role may read CRM and not
/// write it lends `xl.write.crm`, and its agent is refused CRM's writes in the
/// role's words, and is not offered them.
#[tokio::test]
async fn a_person_whose_role_cannot_write_crm_is_refused_even_with_crm_writes() {
    offered();
    let fixture = ready().await;
    let owner = fixture.owner().await;
    open_it(&fixture, &owner).await;
    let staff = fixture.joins(Role::Staff).await;
    let (connected, tokens) = connect_granting(
        &fixture,
        &staff,
        Some("xl.read xl.write.crm"),
        json!({ "writes": ["xl.write.crm"] }),
    )
    .await;
    assert_eq!(tokens["scope"], "xl.read xl.write.crm", "{tokens}");
    let (_, _, refused) = speak(
        &fixture,
        Some(&connected.access),
        "tools/call",
        json!({ "name": "crm_create", "arguments": { "title": "Chemistry fair" } }),
        true,
    )
    .await;
    assert_eq!(
        refusal(&refused),
        (true, "action.not_allowed".to_string()),
        "{refused}"
    );
    let (_, _, listed) = speak(
        &fixture,
        Some(&connected.access),
        "tools/list",
        json!({}),
        true,
    )
    .await;
    assert!(
        !listed["result"]["tools"]
            .to_string()
            .contains("\"crm_create\""),
        "{listed}"
    );
}

/// **The consent screen can grant less than was asked, and the token says
/// what was granted**: the program asks to read and to write CRM and
/// partners; the screen offers reading ticked and each module none chosen;
/// a module not asked for, and nothing at all, are refused; the person ticks
/// CRM alone, and the token's `scope`, at the code and at every refresh,
/// names reading and CRM.
#[tokio::test]
async fn the_consent_screen_grants_less_than_asked_and_the_token_says_so() {
    offered();
    let fixture = ready().await;
    let owner = fixture.owner().await;
    open_it(&fixture, &owner).await;
    let operator = fixture.joins(Role::Operator).await;
    let (_, client) = register(&fixture, &[CLAUDE]).await;
    let client = client["client_id"].as_str().expect("an id").to_string();
    let request = authorize_asking(
        &fixture,
        &client,
        CLAUDE,
        Some("xl.read xl.write.crm xl.write.partners xl.write.crm"),
    )
    .await;

    let (status, asking) = call(
        &fixture,
        &operator,
        "agents.connect_request",
        json!({ "id": request }),
    )
    .await;
    assert_eq!(status, 200, "{asking}");
    assert_eq!(
        asking["scopes"],
        json!(["xl.read", "xl.write.crm", "xl.write.partners"]),
        "each once"
    );
    assert_eq!(asking["asksToWrite"], true);
    let (status, offered_modules) = call(
        &fixture,
        &operator,
        "agents.connect_scopes",
        json!({ "id": request }),
    )
    .await;
    assert_eq!(status, 200, "{offered_modules}");
    assert_eq!(
        offered_modules,
        json!([
            { "scope": "xl.write.crm", "module": "crm" },
            { "scope": "xl.write.partners", "module": "partners" }
        ])
    );
    // The screen itself: reading ticked, and the modules to choose from.
    let (status, screen) = call(
        &fixture,
        &operator,
        "screen:agents.connect",
        json!({ "id": request }),
    )
    .await;
    assert_eq!(status, 200, "{screen}");
    let drawn = screen.to_string();
    for part in [
        "agents.field.connect_reading",
        "agents.field.connect_writes",
        "xl.write.partners",
    ] {
        assert!(drawn.contains(part), "{part}: {drawn}");
    }

    for (agreeing, code) in [
        (
            json!({ "writes": ["xl.write.stock"] }),
            "agent.scope_not_asked",
        ),
        (
            json!({ "writes": ["xl.read.payroll"] }),
            "agent.scope_not_asked",
        ),
        (json!({ "reading": false }), "agent.nothing_granted"),
    ] {
        let mut agreeing = agreeing;
        agreeing["id"] = json!(request);
        let (status, refused) = call(&fixture, &operator, "agents.connect", agreeing).await;
        assert_eq!(
            (status, refused["code"].as_str()),
            (400, Some(code)),
            "{refused}"
        );
    }

    let (status, agreed) = call(
        &fixture,
        &operator,
        "agents.connect",
        json!({ "id": request, "reading": true, "writes": ["xl.write.crm"] }),
    )
    .await;
    assert_eq!(status, 200, "{agreed}");
    assert_eq!(
        agreed["connector"]["lendings"].as_array().map(|lent| lent
            .iter()
            .map(|one| one["rights"].clone())
            .collect::<Vec<_>>()),
        Some(vec![json!("agents.reading"), json!("crm.agent_writes")])
    );
    let code = query_value(agreed["secretLink"].as_str().expect("a link"), "code").expect("a code");
    let (status, tokens) = exchange(
        &fixture,
        &format!(
            "grant_type=authorization_code&code={code}&redirect_uri={}&client_id={client}&code_verifier={VERIFIER}",
            urlencode(CLAUDE)
        ),
    )
    .await;
    assert_eq!(status, 200, "{tokens}");
    assert_eq!(tokens["scope"], "xl.read xl.write.crm");
    let refresh = tokens["refresh_token"].as_str().expect("a refresh token");
    let (status, next) = exchange(
        &fixture,
        &format!("grant_type=refresh_token&refresh_token={refresh}&client_id={client}"),
    )
    .await;
    assert_eq!(status, 200, "{next}");
    assert_eq!(next["scope"], "xl.read xl.write.crm");

    let access = tokens["access_token"].as_str().expect("an access token");
    let (_, _, partners) = speak(
        &fixture,
        Some(access),
        "tools/call",
        json!({ "name": "partners_create", "arguments": { "name": "Should not exist" } }),
        true,
    )
    .await;
    assert_eq!(
        refusal(&partners),
        (true, "agent.not_lent".to_string()),
        "asked for and not granted is not lent: {partners}"
    );
}

/// **A connector agreed before scopes still reads**: kept with its one
/// lending and no list, it reads as `xl.read` alone, writes nothing, and its
/// refresh names that scope.
#[tokio::test]
async fn an_old_one_lending_connector_still_reads() {
    offered();
    let fixture = ready().await;
    let owner = fixture.owner().await;
    open_it(&fixture, &owner).await;
    let connected = connect(&fixture, &owner).await;
    let handle = fixture.db.tenant(&fixture.tenant).await.expect("a handle");
    // Written again as a connector was before scopes: no `lendings`.
    handle
        .conn()
        .query(
            "LET $was = (SELECT * OMIT lendings FROM ONLY type::record('connector', $id));
             DELETE type::record('connector', $id);
             CREATE type::record('connector', $id) CONTENT $was;",
        )
        .bind(("id", connected.connector.clone()))
        .await
        .and_then(|response| response.check())
        .expect("the old shape");
    let mut found = handle
        .conn()
        .query("SELECT VALUE lendings FROM ONLY type::record('connector', $id)")
        .bind(("id", connected.connector.clone()))
        .await
        .expect("the row");
    let lendings: Option<Value> = found.take(0).expect("a value");
    assert!(
        lendings.is_none_or(|lendings| lendings.is_null()),
        "kept as before scopes"
    );
    // The migration is this build's schema arriving at that workspace, as
    // an upgrade brings it: applied over the old row, twice, it leaves the
    // row as it was and the connector working.
    for _ in 0..2 {
        handle
            .conn()
            .query(format!("DELETE {}", xlarge_platform::schema::VERSION_TABLE))
            .await
            .and_then(|response| response.check())
            .expect("the versions forgotten");
        let applied = crate::admin::bring_up_to_date(&handle)
            .await
            .expect("the schema applied again");
        assert!(applied > 0, "nothing was applied again");
    }
    let mut found = handle
        .conn()
        .query("SELECT rights, lendings FROM ONLY type::record('connector', $id)")
        .bind(("id", connected.connector.clone()))
        .await
        .expect("the row");
    let kept: Option<Value> = found.take(0).expect("a value");
    let kept = kept.expect("the connector survives the migration");
    assert_eq!(kept["rights"], "agents.reading", "{kept}");
    assert!(
        kept["lendings"].is_null(),
        "the migration left the old shape: {kept}"
    );

    let (_, _, read) = speak(
        &fixture,
        Some(&connected.access),
        "tools/call",
        json!({ "name": "partners_list", "arguments": {} }),
        true,
    )
    .await;
    assert!(!refusal(&read).0, "{read}");
    let (_, _, write) = speak(
        &fixture,
        Some(&connected.access),
        "tools/call",
        json!({ "name": "crm_create", "arguments": { "title": "Chemistry fair" } }),
        true,
    )
    .await;
    assert_eq!(
        refusal(&write),
        (true, "agent.not_lent".to_string()),
        "{write}"
    );
    let (status, next) = exchange(
        &fixture,
        &format!(
            "grant_type=refresh_token&refresh_token={}&client_id={}",
            connected.refresh, connected.client
        ),
    )
    .await;
    assert_eq!(status, 200, "{next}");
    assert_eq!(next["scope"], "xl.read");
    let (status, mine) = call(&fixture, &owner, "agents.connectors", json!({})).await;
    assert_eq!(status, 200, "{mine}");
    assert_eq!(mine.as_array().map(Vec::len), Some(1), "{mine}");
}

/// The structured answer a connector's tool call came back with, refused
/// calls named.
async fn tool(fixture: &Fixture, access: &str, name: &str, arguments: Value) -> Value {
    let (status, _, answer) = speak(
        fixture,
        Some(access),
        "tools/call",
        json!({ "name": name, "arguments": arguments }),
        true,
    )
    .await;
    assert_eq!(status, 200, "{answer}");
    assert_eq!(answer["result"]["isError"], false, "{name}: {answer}");
    answer["result"]["structuredContent"]["data"].clone()
}

/// The owner turns the connector's level to masked or whole.
async fn set_level(fixture: &Fixture, owner: &str, level: &str) {
    let (_, shown) = call(fixture, owner, "agents.connector", json!({})).await;
    let version = shown["setting"]["version"].clone();
    let (status, set) = call(
        fixture,
        owner,
        "agents.set_connector",
        json!({ "level": level, "version": version }),
    )
    .await;
    assert_eq!(status, 200, "{set}");
    assert_eq!(set["setting"]["level"], level, "{set}");
}

/// **A special field is a mark to an outside agent at every level, "whole"
/// included** (spec 211 §6): the owner, a health reader, connects; the
/// incident's health fields reach the agent as `[masked]` and the rest in
/// clear, at masked and at whole, while the owner's own session reads the
/// injury. (The ohs module itself gives an agent no health details; the mark
/// stands over that, and says nothing of whether there was an injury.) The
/// opening path (the owner's art. 6 act and the connector's named
/// consent) is not built: it waits for the lawyer's art. 6 text.
#[tokio::test]
async fn a_health_field_is_masked_to_a_connector_at_every_level_and_the_rest_reads_in_clear() {
    offered();
    let fixture = ready().await;
    for module in ["ohs", "work_orders", "employees", "departments"] {
        xlarge_platform::entitlement::grant(
            &fixture.db,
            fixture.tenant.as_str(),
            module,
            None,
            None,
        )
        .await
        .expect("granted");
    }
    let owner = fixture.owner().await;
    open_it(&fixture, &owner).await;
    let (status, reported) = call(
        &fixture,
        &owner,
        "ohs.report",
        json!({ "kind": "injury", "occurredAt": "2020-03-04T10:30",
                "what": "A pallet slipped", "hurtOther": "A visiting driver",
                "injury": "A crushed left thumb" }),
    )
    .await;
    assert_eq!(status, 200, "{reported}");
    let id = reported["id"].as_str().expect("an id").to_string();
    let code = reported["code"].as_str().expect("a number").to_string();
    let (status, named) = call(
        &fixture,
        &owner,
        "ohs.add_health_reader",
        json!({ "person": "owner@example.com" }),
    )
    .await;
    assert_eq!(status, 200, "{named}");
    // The owner's own session reads the injury: the mark is the connector's.
    let (status, own) = call(&fixture, &owner, "ohs.get", json!({ "id": id })).await;
    assert_eq!(status, 200, "{own}");
    assert_eq!(own["injury"], "A crushed left thumb", "{own}");

    let connected = connect(&fixture, &owner).await;
    for level in ["masked", "full"] {
        set_level(&fixture, &owner, level).await;
        let shown = tool(&fixture, &connected.access, "ohs_get", json!({ "id": id })).await;
        assert_eq!(shown["injury"], "[masked]", "{level}: {shown}");
        assert_eq!(shown["hurtOther"], "[masked]", "{level}: {shown}");
        assert_eq!(shown["hurtEmployee"], "[masked]", "{level}: {shown}");
        assert_eq!(shown["what"], "A pallet slipped", "{level}: {shown}");
        assert_eq!(shown["code"], code.as_str(), "{level}: {shown}");
        let text = shown.to_string();
        assert!(
            !text.contains("crushed") && !text.contains("visiting driver"),
            "{level}: {text}"
        );
        let listed = tool(&fixture, &connected.access, "ohs_list", json!({})).await;
        let text = listed.to_string();
        assert!(text.contains("A pallet slipped"), "{level}: {text}");
        assert!(
            !text.contains("crushed") && !text.contains("visiting driver"),
            "{level}: {text}"
        );
    }
    // Every category is closed on this server until its opening path is built.
    for category in xlarge_platform::special::Special::ALL {
        assert!(!xlarge_platform::special::is_open(category), "{category:?}");
    }
}

/// A month's run worked out for one person on a 40,000 gross: the run's id.
async fn a_worked_run(fixture: &Fixture, owner: &str) -> String {
    for module in ["payroll", "employees"] {
        xlarge_platform::entitlement::grant(
            &fixture.db,
            fixture.tenant.as_str(),
            module,
            None,
            None,
        )
        .await
        .expect("granted");
    }
    let act = |action: &'static str, context: Value| async move {
        let (status, answer) = call(fixture, owner, action, context).await;
        assert_eq!(status, 200, "{action}: {answer}");
        answer
    };
    act("payroll.load_file", json!({ "file": "tr-2026" })).await;
    act(
        "payroll.accept",
        json!({ "from": "2026-01-01", "until": "2026-12-31" }),
    )
    .await;
    let employee = act("employees.create", json!({ "name": "Ayla Payroll" })).await["id"]
        .as_str()
        .expect("an employee")
        .to_string();
    act(
        "payroll.add_card",
        json!({ "employee": employee, "fromOn": "2026-01-01", "gross": "40000" }),
    )
    .await;
    let run = act("payroll.create_run", json!({ "month": "2026-03" })).await;
    let id = run["id"].as_str().expect("a run").to_string();
    act(
        "payroll.work_out",
        json!({ "id": id, "version": run["version"] }),
    )
    .await;
    id
}

/// **`payroll.run`'s salary fields are masked to an outside agent by
/// default** (spec 211 §6, Question 6): it stays a read, and a connector at the
/// owner's default level is shown each line's and the run's pay as marks.
#[tokio::test]
async fn a_connector_calling_payroll_run_sees_the_salary_fields_masked() {
    offered();
    let fixture = ready().await;
    let owner = fixture.owner().await;
    open_it(&fixture, &owner).await;
    let run = a_worked_run(&fixture, &owner).await;
    let connected = connect(&fixture, &owner).await;
    let shown = tool(
        &fixture,
        &connected.access,
        "payroll_run",
        json!({ "id": run }),
    )
    .await;
    let line = &shown["items"][0];
    for field in [
        "gross",
        "net",
        "totalPay",
        "incomeTax",
        "employerCost",
        "employeeSgk",
    ] {
        assert_eq!(line[field], "[masked]", "{field}: {shown}");
    }
    for field in [
        "totalPay",
        "net",
        "incomeTax",
        "employerCost",
        "socialSecurity",
    ] {
        assert_eq!(shown[field], "[masked]", "the run's {field}: {shown}");
    }
    assert_eq!(shown["month"], "2026-03", "{shown}");
    assert_eq!(line["employeeName"], "Ayla Payroll", "{shown}");
    assert!(!shown.to_string().contains("40000"), "{shown}");
}

/// **A person's own session calling `payroll.run` sees the salary in
/// clear**, as before the connector's marks.
#[tokio::test]
async fn a_persons_own_session_calling_payroll_run_sees_the_salary_in_clear() {
    offered();
    let fixture = ready().await;
    let owner = fixture.owner().await;
    let run = a_worked_run(&fixture, &owner).await;
    let (status, own) = call(&fixture, &owner, "payroll.run", json!({ "id": run })).await;
    assert_eq!(status, 200, "{own}");
    let line = &own["items"][0];
    assert!(
        line["gross"]
            .as_str()
            .is_some_and(|gross| gross.starts_with("40000")),
        "{own}"
    );
    for field in ["gross", "net", "totalPay", "incomeTax", "employerCost"] {
        assert_ne!(line[field], "[masked]", "{field}: {own}");
        assert!(!line[field].is_null(), "{field}: {own}");
    }
    assert!(!own.to_string().contains("[masked]"), "{own}");
}
