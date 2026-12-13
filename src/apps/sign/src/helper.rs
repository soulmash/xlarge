//! The walk's signer. It speaks the local signer's paths and holds the card.
//! The product signer is a different program; this one exists so the screen
//! can be walked without a card.

use std::collections::HashMap;
use std::net::Ipv4Addr;
use std::sync::{Arc, Mutex};

use axum::Json;
use axum::Router;
use axum::extract::State;
use axum::http::{HeaderMap, HeaderName, HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use serde::Deserialize;
use serde_json::{Value, json};
use xlarge_platform::ids;
use xlarge_qualified::{Card, FakeCard};

use crate::fixture::CardMaterial;

pub(crate) const PORT: u16 = 9376;

pub(crate) fn url() -> String {
    format!("http://127.0.0.1:{PORT}")
}

struct Held {
    code: &'static str,
    cert: Vec<u8>,
    card: FakeCard,
}

/// Listen until the process ends. The keys live only in `cards`. The result
/// is sent once the port is open, so the caller does not serve before it.
pub(crate) fn start(cards: Vec<CardMaterial>) -> Result<(), String> {
    let (started, started_rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("the signer helper runtime");
        runtime.block_on(async move {
            let listener = match tokio::net::TcpListener::bind((Ipv4Addr::LOCALHOST, PORT)).await {
                Ok(listener) => listener,
                Err(err) => {
                    let _ = started.send(Err(format!("127.0.0.1:{PORT} is not free: {err}")));
                    return;
                }
            };
            let app = router(cards);
            let _ = started.send(Ok(()));
            let _ = axum::serve(listener, app).await;
        });
    });
    started_rx
        .recv()
        .unwrap_or_else(|_| Err("the signer helper stopped before it listened".to_string()))
}

#[derive(Clone)]
struct AppState {
    cards: Arc<Vec<Held>>,
    paired: Arc<Mutex<HashMap<String, usize>>>,
}

fn router(cards: Vec<CardMaterial>) -> Router {
    let cards = cards
        .into_iter()
        .map(|card| Held {
            code: card.code,
            cert: card.cert,
            card: FakeCard::from_pkcs8(&card.pkcs8).expect("the fixture card"),
        })
        .collect();
    let state = AppState {
        cards: Arc::new(cards),
        paired: Arc::new(Mutex::new(HashMap::new())),
    };
    Router::new()
        .route("/pair", post(pair).options(preflight))
        .route("/certificate", get(certificate).options(preflight))
        .route("/sign", post(sign).options(preflight))
        .route("/walk", post(walk))
        .route("/health", get(health))
        .with_state(state)
}

async fn health() -> &'static str {
    "ok"
}

fn allowed(headers: &HeaderMap) -> bool {
    let origin = headers
        .get(header::ORIGIN)
        .and_then(|value| value.to_str().ok())
        .unwrap_or("");
    let host = headers
        .get(header::HOST)
        .and_then(|value| value.to_str().ok())
        .unwrap_or("");
    (origin.starts_with("http://127.0.0.1:") || origin.starts_with("http://localhost:"))
        && (host.starts_with("127.0.0.1:") || host.starts_with("localhost:"))
}

fn origin_of(headers: &HeaderMap) -> HeaderValue {
    headers
        .get(header::ORIGIN)
        .cloned()
        .unwrap_or_else(|| HeaderValue::from_static("http://127.0.0.1"))
}

fn with_cors(
    status: StatusCode,
    origin: HeaderValue,
    body: Vec<u8>,
    content: &'static str,
) -> Response {
    let mut response = Response::new(axum::body::Body::from(body));
    *response.status_mut() = status;
    let headers = response.headers_mut();
    headers.insert(header::ACCESS_CONTROL_ALLOW_ORIGIN, origin);
    headers.insert(
        header::ACCESS_CONTROL_ALLOW_METHODS,
        HeaderValue::from_static("GET, POST, OPTIONS"),
    );
    headers.insert(
        header::ACCESS_CONTROL_ALLOW_HEADERS,
        HeaderValue::from_static("content-type, authorization"),
    );
    headers.insert(
        HeaderName::from_static("access-control-allow-private-network"),
        HeaderValue::from_static("true"),
    );
    headers.insert(header::CONTENT_TYPE, HeaderValue::from_static(content));
    response
}

fn refused() -> Response {
    (
        StatusCode::FORBIDDEN,
        "this page is not allowed to use the signer",
    )
        .into_response()
}

async fn preflight(headers: HeaderMap) -> Response {
    if !allowed(&headers) {
        return refused();
    }
    with_cors(
        StatusCode::NO_CONTENT,
        origin_of(&headers),
        Vec::new(),
        "text/plain",
    )
}

#[derive(Deserialize)]
struct PairBody {
    code: String,
}

async fn pair(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(body): Json<PairBody>,
) -> Response {
    if !allowed(&headers) {
        return refused();
    }
    let Some(index) = state
        .cards
        .iter()
        .position(|card| card.code == body.code.trim())
    else {
        return refused();
    };
    let token = ids::new_id();
    state
        .paired
        .lock()
        .expect("the pairing table")
        .insert(token.clone(), index);
    json_ok(&headers, json!({ "token": token }))
}

fn json_ok(headers: &HeaderMap, body: Value) -> Response {
    let bytes = serde_json::to_vec(&body).expect("the helper answer is json");
    with_cors(
        StatusCode::OK,
        origin_of(headers),
        bytes,
        "application/json",
    )
}

fn bearer(headers: &HeaderMap) -> Option<&str> {
    headers
        .get(header::AUTHORIZATION)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.strip_prefix("Bearer "))
}

fn paired_index(state: &AppState, headers: &HeaderMap) -> Option<usize> {
    let token = bearer(headers)?;
    state
        .paired
        .lock()
        .expect("the pairing table")
        .get(token)
        .copied()
}

async fn certificate(State(state): State<AppState>, headers: HeaderMap) -> Response {
    if !allowed(&headers) {
        return refused();
    }
    let Some(held) = held(&state, &headers) else {
        return refused();
    };
    json_ok(&headers, json!({ "certificate": hex::encode(&held.cert) }))
}

fn held<'a>(state: &'a AppState, headers: &HeaderMap) -> Option<&'a Held> {
    state.cards.get(paired_index(state, headers)?)
}

#[derive(Deserialize)]
struct SignBody {
    document_name: String,
    digest: String,
}

/// The walk's own switch. The product signer has no such path. Origin may
/// be absent: Playwright's request does not send one. A foreign origin or
/// a foreign host is refused, and an unknown mode changes nothing.
fn walk_host(headers: &HeaderMap) -> bool {
    let host = headers
        .get(header::HOST)
        .and_then(|value| value.to_str().ok())
        .unwrap_or("");
    let local = host.starts_with("127.0.0.1:") || host.starts_with("localhost:");
    if !local {
        return false;
    }
    match headers
        .get(header::ORIGIN)
        .and_then(|value| value.to_str().ok())
    {
        None => true,
        Some(origin) => {
            origin.starts_with("http://127.0.0.1:") || origin.starts_with("http://localhost:")
        }
    }
}

fn apply_walk(stamps: Option<&str>, account: Option<&str>) -> Result<(), &'static str> {
    let silent = match stamps {
        None => None,
        Some("silent") => Some(true),
        Some("answering") => Some(false),
        Some(_) => return Err("the stamp mode is not known"),
    };
    let missing = match account {
        None => None,
        Some("missing") => Some(true),
        Some("present") => Some(false),
        Some(_) => return Err("the account mode is not known"),
    };
    if let Some(silent) = silent {
        crate::set_stamps_silent(silent);
    }
    if let Some(missing) = missing {
        crate::set_account_missing(missing);
    }
    Ok(())
}

#[derive(Deserialize)]
struct WalkBody {
    stamps: Option<String>,
    account: Option<String>,
}

async fn walk(headers: HeaderMap, Json(body): Json<WalkBody>) -> Response {
    if !walk_host(&headers) {
        return refused();
    }
    if let Err(message) = apply_walk(body.stamps.as_deref(), body.account.as_deref()) {
        return (StatusCode::BAD_REQUEST, message).into_response();
    }
    json_ok(&headers, json!({ "ok": true }))
}

async fn sign(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(body): Json<SignBody>,
) -> Response {
    if !allowed(&headers) {
        return refused();
    }
    if body.document_name.trim().is_empty() {
        return (StatusCode::BAD_REQUEST, "the document has no name").into_response();
    }
    let Some(held) = held(&state, &headers) else {
        return refused();
    };
    let Ok(bytes) = hex::decode(body.digest.trim()) else {
        return refused();
    };
    let Ok(digest) = <[u8; 32]>::try_from(bytes.as_slice()) else {
        return refused();
    };
    // A non-empty document name is the confirmation. The walk has no window.
    let Ok(signature) = held.card.sign_digest(&digest) else {
        return refused();
    };
    json_ok(&headers, json!({ "signature": hex::encode(signature) }))
}
