//! A workspace's door for agents outside (spec 036, ADR 0035): what Claude at
//! claude.ai, or any MCP client, reaches a workspace at.
//!
//! - `/.well-known/oauth-protected-resource` (RFC 9728) and
//!   `/.well-known/oauth-authorization-server` (RFC 8414) say where to sign in.
//! - `/oauth/register` lets a program register itself (RFC 7591); it is given
//!   an id and no secret.
//! - `/oauth/authorize` checks what was asked, keeps it, and sends the browser
//!   to the product's own consent screen (`/#connect=<id>`), where the person
//!   signs in with the product's own sign-in, its second step included.
//! - `/oauth/token` turns a code, with its PKCE verifier, into an access token
//!   and a refresh token, and a refresh token into the next pair.
//! - `/mcp` speaks MCP over Streamable HTTP, without sessions and without a
//!   stream: every request is a POST answered with one JSON object. It accepts
//!   a connector's access token and nothing else, and a connector's access
//!   token is accepted nowhere else (`xlarge_door::http::context_of`).
//!
//! All of it answers only where the server offers connectors and the
//! workspace's owner opened it; anywhere else, as an address nobody serves.

use axum::Json;
use axum::Router;
use axum::extract::{Form, Query, State};
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Redirect, Response};
use axum::routing::{get, post};
use serde::Deserialize;
use serde_json::{Value, json};
use xlarge_door::http::Api;
use xlarge_platform::connector;
use xlarge_platform::context::Ctx;
use xlarge_platform::db::{Handle, TenantId};
use xlarge_platform::error::AppError;

use crate::mcp;

/// The routes, each answered for the workspace its host names and in its turn.
pub fn router(api: Api) -> Router {
    router_with(api, crate::connector_burst::Burst::system())
}

/// The routes, with the burst `/mcp` is held to (spec 211 §7): the machine's
/// clock for a server, a hand-moved one for a walk.
pub(crate) fn router_with(api: Api, burst: crate::connector_burst::Burst) -> Router {
    let limited = crate::connector_burst::Limited {
        served: api.served.clone(),
        burst,
    };
    Router::new()
        .route(
            "/.well-known/oauth-protected-resource",
            get(resource_metadata),
        )
        .route(
            "/.well-known/oauth-protected-resource/mcp",
            get(resource_metadata),
        )
        .route(
            "/.well-known/oauth-authorization-server",
            get(server_metadata),
        )
        .route("/oauth/register", post(register))
        .route("/oauth/authorize", get(authorize))
        .route("/oauth/token", post(token))
        .route("/mcp", post(speak).get(no_stream).delete(no_stream))
        .route_layer(axum::middleware::from_fn_with_state(
            api.clone(),
            xlarge_door::workspaces::one_turn_each,
        ))
        // Added last, so it runs first: the burst is asked before the turn,
        // which reads the workspace's record, and before `speak` looks the
        // bearer up.
        .route_layer(axum::middleware::from_fn_with_state(
            limited,
            crate::connector_burst::limit,
        ))
        .with_state(api)
}

/// Where a request is: its workspace, that workspace's database, and the
/// origin it was reached at. Nothing at all where connectors are not open.
struct Here {
    tenant: TenantId,
    handle: Handle,
    origin: String,
}

async fn here(api: &Api, headers: &HeaderMap) -> Option<Here> {
    if !connector::server().open {
        return None;
    }
    let tenant = api.served.workspace_of(headers).ok()?;
    let handle = api.db.tenant(&tenant).await.ok()?;
    if !connector::is_open(&handle).await.unwrap_or(false) {
        return None;
    }
    let host = headers
        .get(header::HOST)
        .and_then(|host| host.to_str().ok())
        .unwrap_or_default();
    Some(Here {
        tenant,
        handle,
        origin: connector::origin_of(host),
    })
}

/// What every route answers where connectors are not open.
fn closed() -> Response {
    (
        StatusCode::NOT_FOUND,
        Json(AppError::not_found("connector.closed")),
    )
        .into_response()
}

fn resource_of(origin: &str) -> String {
    format!("{origin}/mcp")
}

fn metadata_of(origin: &str) -> String {
    format!("{origin}/.well-known/oauth-protected-resource/mcp")
}

/// Where to sign in for this workspace's MCP endpoint (RFC 9728), and the
/// scopes it offers (spec 211): each one names a set of the person's rights,
/// and the person ticks which of those asked for are lent.
async fn resource_metadata(State(api): State<Api>, headers: HeaderMap) -> Response {
    let here = match here(&api, &headers).await {
        Some(here) => here,
        None => return closed(),
    };
    Json(json!({
        "resource": resource_of(&here.origin),
        "authorization_servers": [here.origin],
        "bearer_methods_supported": ["header"],
        "scopes_supported": connector::scopes_supported(),
        "resource_name": "Yerly XL"
    }))
    .into_response()
}

/// How to sign in (RFC 8414): a code with PKCE, programs that register
/// themselves and hold no secret, and the issuer named in every answer.
async fn server_metadata(State(api): State<Api>, headers: HeaderMap) -> Response {
    let here = match here(&api, &headers).await {
        Some(here) => here,
        None => return closed(),
    };
    let origin = &here.origin;
    Json(json!({
        "issuer": origin,
        "authorization_endpoint": format!("{origin}/oauth/authorize"),
        "token_endpoint": format!("{origin}/oauth/token"),
        "registration_endpoint": format!("{origin}/oauth/register"),
        "response_types_supported": ["code"],
        "grant_types_supported": ["authorization_code", "refresh_token"],
        "code_challenge_methods_supported": ["S256"],
        "token_endpoint_auth_methods_supported": ["none"],
        "scopes_supported": connector::scopes_supported(),
        "authorization_response_iss_parameter_supported": true
    }))
    .into_response()
}

/// An OAuth refusal: its code in the RFC's words, and a status.
fn oauth_error(status: StatusCode, error: &str) -> Response {
    let mut response = (status, Json(json!({ "error": error }))).into_response();
    response
        .headers_mut()
        .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    response
}

/// The RFC's word for one of the product's refusals.
fn oauth_word(err: &AppError) -> (StatusCode, &'static str) {
    match err.code.as_str() {
        "oauth.invalid_grant" => (StatusCode::BAD_REQUEST, "invalid_grant"),
        "oauth.invalid_redirect_uri" => (StatusCode::BAD_REQUEST, "invalid_redirect_uri"),
        "oauth.invalid_client_metadata" => (StatusCode::BAD_REQUEST, "invalid_client_metadata"),
        "oauth.invalid_scope" => (StatusCode::BAD_REQUEST, "invalid_scope"),
        "oauth.too_many_clients" => (StatusCode::TOO_MANY_REQUESTS, "temporarily_unavailable"),
        _ => (StatusCode::INTERNAL_SERVER_ERROR, "server_error"),
    }
}

#[derive(Debug, Deserialize)]
struct Registering {
    #[serde(default)]
    redirect_uris: Vec<String>,
    #[serde(default)]
    client_name: Option<String>,
}

/// A program registers itself (RFC 7591), and is told what it was given: an
/// id, no secret, a code with PKCE and refresh tokens. A program that asked to
/// hold a secret is told it holds none, which the RFC allows.
async fn register(State(api): State<Api>, headers: HeaderMap, body: axum::body::Bytes) -> Response {
    let here = match here(&api, &headers).await {
        Some(here) => here,
        None => return closed(),
    };
    let Ok(asked) = serde_json::from_slice::<Registering>(&body) else {
        return oauth_error(StatusCode::BAD_REQUEST, "invalid_client_metadata");
    };
    let name = asked.client_name.unwrap_or_default();
    match connector::register(&here.handle, &name, &asked.redirect_uris).await {
        Ok(client) => {
            tracing::info!(
                tenant = here.tenant.as_str(),
                client = client.id,
                "a program registered itself for the connector"
            );
            let mut response = (
                StatusCode::CREATED,
                Json(json!({
                    "client_id": client.id,
                    "client_id_issued_at": client.created_at.timestamp(),
                    "client_name": client.name,
                    "redirect_uris": client.redirect_uris,
                    "grant_types": ["authorization_code", "refresh_token"],
                    "response_types": ["code"],
                    "token_endpoint_auth_method": "none"
                })),
            )
                .into_response();
            response
                .headers_mut()
                .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
            response
        }
        Err(err) => {
            let (status, word) = oauth_word(&err);
            oauth_error(status, word)
        }
    }
}

#[derive(Debug, Deserialize)]
struct Authorizing {
    response_type: Option<String>,
    client_id: Option<String>,
    redirect_uri: Option<String>,
    code_challenge: Option<String>,
    code_challenge_method: Option<String>,
    state: Option<String>,
    resource: Option<String>,
    scope: Option<String>,
}

/// A program asks for a person's consent. Before its address is known to be
/// its own, a refusal is said here and the browser goes nowhere; after, the
/// program is told at its address, as the RFC says.
async fn authorize(
    State(api): State<Api>,
    headers: HeaderMap,
    Query(asked): Query<Authorizing>,
) -> Response {
    let here = match here(&api, &headers).await {
        Some(here) => here,
        None => return closed(),
    };
    let refused_here =
        |code: &str| (StatusCode::BAD_REQUEST, Json(AppError::new(code))).into_response();
    let Some(client_id) = asked.client_id.as_deref() else {
        return refused_here("oauth.invalid_client");
    };
    let client = match connector::client(&here.handle, client_id).await {
        Ok(Some(client)) => client,
        Ok(None) => return refused_here("oauth.invalid_client"),
        Err(err) => return xlarge_door::http::ApiError::from(err).into_response(),
    };
    // The address to send the person back to: the one asked for when the
    // program registered it, or its only one when none was asked for.
    let redirect = match asked.redirect_uri.as_deref() {
        Some(asked) if connector::sends_back_to(&client.redirect_uris, asked) => asked.to_string(),
        None if client.redirect_uris.len() == 1 => client.redirect_uris[0].clone(),
        _ => return refused_here("oauth.invalid_redirect_uri"),
    };
    let tell = |error: &str| match connector::sent_back(
        &redirect,
        &[("error", error)],
        asked.state.as_deref(),
        &here.origin,
    ) {
        Ok(url) => Redirect::to(&url).into_response(),
        Err(_) => refused_here("oauth.invalid_redirect_uri"),
    };
    if asked.response_type.as_deref() != Some("code") {
        return tell("unsupported_response_type");
    }
    let challenge = match (
        asked.code_challenge.as_deref(),
        asked.code_challenge_method.as_deref(),
    ) {
        (Some(challenge), Some("S256")) if (43..=128).contains(&challenge.len()) => challenge,
        _ => return tell("invalid_request"),
    };
    if let Some(resource) = asked.resource.as_deref()
        && !names_this_resource(resource, &here.origin)
    {
        return tell("invalid_target");
    }
    if asked.state.as_ref().is_some_and(|state| state.len() > 500) {
        return tell("invalid_request");
    }
    // A scope this workspace does not offer is refused, never dropped: a
    // program that asked for more than it is shown must hear so (RFC 6749
    // §4.1.2.1). None asked is reading, as before scopes.
    if asked.scope.as_ref().is_some_and(|scope| scope.len() > 2000) {
        return tell("invalid_scope");
    }
    let Ok(scopes) = connector::asked_scopes(asked.scope.as_deref()) else {
        return tell("invalid_scope");
    };
    let id = match connector::ask(
        &here.handle,
        &connector::Asked {
            client: client.id,
            redirect_uri: redirect.clone(),
            state: asked.state.clone(),
            challenge: challenge.to_string(),
            issuer: here.origin.clone(),
            scopes,
        },
    )
    .await
    {
        Ok(id) => id,
        Err(_) => return tell("server_error"),
    };
    // After the `#`, where no server and no log sees it; the client takes it
    // out of the address before anything else happens.
    Redirect::to(&format!("/#connect={id}")).into_response()
}

/// Whether a resource a program named is this workspace's MCP endpoint, or
/// the workspace itself.
fn names_this_resource(resource: &str, origin: &str) -> bool {
    let resource = resource.trim_end_matches('/').to_ascii_lowercase();
    resource == resource_of(origin) || resource == origin
}

#[derive(Debug, Deserialize)]
struct Exchanging {
    grant_type: Option<String>,
    code: Option<String>,
    redirect_uri: Option<String>,
    client_id: Option<String>,
    code_verifier: Option<String>,
    refresh_token: Option<String>,
    resource: Option<String>,
}

/// A code for tokens, or a refresh token for the next ones (RFC 6749 §4.1.3,
/// §6). Form-encoded in, JSON out, and never cached.
async fn token(
    State(api): State<Api>,
    headers: HeaderMap,
    Form(asked): Form<Exchanging>,
) -> Response {
    let here = match here(&api, &headers).await {
        Some(here) => here,
        None => return closed(),
    };
    if let Some(resource) = asked.resource.as_deref()
        && !names_this_resource(resource, &here.origin)
    {
        return oauth_error(StatusCode::BAD_REQUEST, "invalid_target");
    }
    let Some(client) = asked.client_id.as_deref() else {
        return oauth_error(StatusCode::UNAUTHORIZED, "invalid_client");
    };
    match connector::client(&here.handle, client).await {
        Ok(Some(_)) => {}
        Ok(None) => return oauth_error(StatusCode::UNAUTHORIZED, "invalid_client"),
        Err(_) => return oauth_error(StatusCode::INTERNAL_SERVER_ERROR, "server_error"),
    }
    let issued = match asked.grant_type.as_deref() {
        Some("authorization_code") => {
            let (Some(code), Some(redirect), Some(verifier)) = (
                asked.code.as_deref(),
                asked.redirect_uri.as_deref(),
                asked.code_verifier.as_deref(),
            ) else {
                return oauth_error(StatusCode::BAD_REQUEST, "invalid_request");
            };
            connector::exchange(&here.handle, code, client, redirect, verifier).await
        }
        Some("refresh_token") => {
            let Some(refresh) = asked.refresh_token.as_deref() else {
                return oauth_error(StatusCode::BAD_REQUEST, "invalid_request");
            };
            connector::refresh(&here.handle, refresh, client).await
        }
        _ => return oauth_error(StatusCode::BAD_REQUEST, "unsupported_grant_type"),
    };
    match issued {
        Ok(tokens) => {
            tracing::info!(
                tenant = here.tenant.as_str(),
                client,
                "a connector was given tokens"
            );
            let mut response = Json(tokens).into_response();
            let kept = response.headers_mut();
            kept.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
            kept.insert(header::PRAGMA, HeaderValue::from_static("no-cache"));
            response
        }
        Err(err) => {
            let (status, word) = oauth_word(&err);
            oauth_error(status, word)
        }
    }
}

/// This revision has no stream to open and no session to end.
async fn no_stream() -> Response {
    let mut response = StatusCode::METHOD_NOT_ALLOWED.into_response();
    response
        .headers_mut()
        .insert(header::ALLOW, HeaderValue::from_static("POST"));
    response
}

/// The origins a browser may call this from: the workspace's own, and
/// Claude's. A request with no `Origin` is a program's, not a page's.
fn origin_allowed(headers: &HeaderMap, own: &str) -> bool {
    match headers
        .get(header::ORIGIN)
        .and_then(|origin| origin.to_str().ok())
    {
        None => true,
        Some(origin) => {
            let origin = origin.trim_end_matches('/').to_ascii_lowercase();
            origin == own || origin == "https://claude.ai" || origin == "https://claude.com"
        }
    }
}

/// Asked to sign in: a `401` that says where (RFC 9728 §5.1), which is what
/// starts a client's sign-in.
fn sign_in_first(origin: &str) -> Response {
    let mut response = (
        StatusCode::UNAUTHORIZED,
        Json(json!({ "jsonrpc": "2.0", "error": { "code": -32001, "message": "sign in first" } })),
    )
        .into_response();
    if let Ok(value) = HeaderValue::from_str(&format!(
        "Bearer resource_metadata=\"{}\"",
        metadata_of(origin)
    )) {
        response
            .headers_mut()
            .insert(header::WWW_AUTHENTICATE, value);
    }
    response
}

/// A header the request carries, as a string.
fn header_of<'a>(headers: &'a HeaderMap, name: &str) -> Option<&'a str> {
    headers.get(name).and_then(|value| value.to_str().ok())
}

/// The headers the newer revision mirrors from the body, checked against it:
/// what an intermediary routed on must be what this server runs.
fn headers_match(headers: &HeaderMap, request: &Value, revision: &str) -> bool {
    if header_of(headers, "mcp-protocol-version") != Some(revision) {
        return false;
    }
    let method = request.get("method").and_then(Value::as_str).unwrap_or("");
    if header_of(headers, "mcp-method") != Some(method) {
        return false;
    }
    if matches!(method, "tools/call" | "resources/read" | "prompts/get") {
        let params = request.get("params");
        let named = params
            .and_then(|params| params.get("name").or_else(|| params.get("uri")))
            .and_then(Value::as_str);
        let said = header_of(headers, "mcp-name").and_then(connector::header_value);
        if named.is_none() || said.as_deref() != named {
            return false;
        }
    }
    true
}

/// One JSON-RPC message, answered as JSON with the status the transport
/// gives it.
fn answered(status: StatusCode, message: Value) -> Response {
    (status, Json(message)).into_response()
}

/// MCP over Streamable HTTP, for a connector's access token.
async fn speak(State(api): State<Api>, headers: HeaderMap, body: axum::body::Bytes) -> Response {
    let here = match here(&api, &headers).await {
        Some(here) => here,
        None => return closed(),
    };
    if !origin_allowed(&headers, &here.origin) {
        return answered(
            StatusCode::FORBIDDEN,
            json!({ "jsonrpc": "2.0", "error": { "code": mcp::NOT_A_REQUEST, "message": "not from here" } }),
        );
    }
    // A connector's token, and nothing else: a person's session or a key is
    // not for this door, as a connector's token is for no other.
    let Some(token) = xlarge_door::http::bearer(&headers) else {
        return sign_in_first(&here.origin);
    };
    let ctx = match Ctx::open(&api.db, &api.files, here.tenant.as_str(), token).await {
        Ok(ctx) if ctx.principal().connector.is_some() => ctx,
        _ => return sign_in_first(&here.origin),
    };
    let request: Value = match serde_json::from_slice(&body) {
        Ok(request) => request,
        Err(_) => {
            return answered(
                StatusCode::BAD_REQUEST,
                mcp::error_for(Value::Null, mcp::NOT_JSON, "that was not JSON"),
            );
        }
    };
    if !request.is_object() || request.get("method").and_then(Value::as_str).is_none() {
        return answered(
            StatusCode::BAD_REQUEST,
            mcp::error_for(
                Value::Null,
                mcp::NOT_A_REQUEST,
                "one request or notification",
            ),
        );
    }
    let modern = mcp::revision_of(&request).map(str::to_string);
    if let Some(revision) = &modern
        && mcp::REVISIONS.contains(&revision.as_str())
        && !headers_match(&headers, &request, revision)
    {
        let id = request.get("id").cloned().unwrap_or(Value::Null);
        return answered(
            StatusCode::BAD_REQUEST,
            mcp::error_for(id, -32020, "the headers do not match the body"),
        );
    }
    // A notification is accepted and answered with nothing.
    if request.get("id").is_none() {
        return StatusCode::ACCEPTED.into_response();
    }
    let level = match connector::setting(&here.handle).await {
        Ok(setting) => setting.level(),
        Err(err) => return xlarge_door::http::ApiError::from(err).into_response(),
    };
    let tools = tools(&api);
    let caller = mcp::Caller::Connector { ctx: &ctx, level };
    let Some(reply) = tools.answer(&caller, &request).await else {
        return StatusCode::ACCEPTED.into_response();
    };
    let status = match reply["error"]["code"].as_i64() {
        Some(mcp::UNSUPPORTED_VERSION) | Some(mcp::NOT_JSON) | Some(mcp::NOT_A_REQUEST) => {
            StatusCode::BAD_REQUEST
        }
        // A method this server does not do is a 404 in the revision that says
        // so; the older one is told in a 200.
        Some(mcp::NO_SUCH_METHOD) if modern.is_some() => StatusCode::NOT_FOUND,
        _ => StatusCode::OK,
    };
    answered(status, reply)
}

/// The build's actions as tools, made once: the same registry for the life of
/// the process.
fn tools(api: &Api) -> &'static mcp::Tools {
    static TOOLS: std::sync::OnceLock<mcp::Tools> = std::sync::OnceLock::new();
    TOOLS.get_or_init(|| mcp::Tools::new(api.registry.clone()))
}
