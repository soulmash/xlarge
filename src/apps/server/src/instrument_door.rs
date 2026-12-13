//! The instrument door (spec 096): where an instrument's own small program
//! sends what it read.
//!
//! - `POST /instrument/v1/readings`, with `Authorization: Bearer xli_…`, the
//!   key of one channel: `{readings: [{value, measuredAt, sequence}]}`, up
//!   to five hundred, each kept or refused on its own and answered by its
//!   place in the batch. A reading with no sequence is refused. The same
//!   sequence on that channel is kept once.
//!
//! A key is one channel's, made by a manager on the channel's screen and
//! shown once; only its digest is kept, and it writes that channel's readings
//! and nothing else. It is looked up in the workspace the host names (ADR
//! 0026), so another workspace's key opens nothing here. A channel may send
//! 120 requests a minute. Codes and parameters, never prose.
//!
//! Off unless the server is started with `XLARGE_INSTRUMENT_DOOR=on` and the
//! workspace's owner opened it; off, every request answers as an address
//! nobody serves.
//!
//! The channels, their keys and the readings are the module's that owns them;
//! the door asks it through the platform's readings port
//! (`xlarge_platform::readings_sink`, spec 207 step 1.1) and names no module.
//! A build that wires no sink serves nothing here. It is a core extension
//! point: whichever module of the build answers the port is served, and its
//! own walks are that module's (spec 207 step 2.4).

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{LazyLock, Mutex};

use axum::extract::State;
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::post;
use axum::{Json, Router};
use chrono::{DateTime, Utc};
use serde_json::json;
use xlarge_door::http::Api;
use xlarge_platform::context::Ctx;
use xlarge_platform::error::AppError;
use xlarge_platform::readings_sink;

static OPEN: AtomicBool = AtomicBool::new(false);

/// Whether this server opens the instrument door: set once at start, from
/// `XLARGE_INSTRUMENT_DOOR`.
pub fn open() -> bool {
    OPEN.load(Ordering::Relaxed)
}

pub fn set_open(open: bool) {
    OPEN.store(open, Ordering::Relaxed);
}

/// How many requests one channel may make in a minute.
pub const PER_CHANNEL_PER_MINUTE: usize = 120;

/// The most a request's body may be: five hundred readings and room to spare.
pub const MOST_BYTES: usize = 256 * 1024;

static CALLS: LazyLock<Mutex<HashMap<String, Vec<DateTime<Utc>>>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

/// Whether one more call fits the channel's minute, counting it when it does.
fn fits(key: String, now: DateTime<Utc>) -> bool {
    let mut calls = CALLS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    note(&mut calls, key, now)
}

/// Count `key` when it still fits. A channel that has gone quiet is dropped,
/// the way sign-up drops an address that has gone quiet.
fn note(calls: &mut HashMap<String, Vec<DateTime<Utc>>>, key: String, now: DateTime<Utc>) -> bool {
    let minute_ago = now - chrono::Duration::minutes(1);
    calls.retain(|_, times| {
        times.retain(|at| *at > minute_ago);
        !times.is_empty()
    });
    let seen = calls.entry(key).or_default();
    if seen.len() >= PER_CHANNEL_PER_MINUTE {
        return false;
    }
    seen.push(now);
    true
}

pub fn router(api: Api) -> Router {
    Router::new()
        .route("/instrument/v1/readings", post(readings_sent))
        .route_layer(axum::middleware::from_fn_with_state(
            api.clone(),
            xlarge_door::workspaces::one_turn_each,
        ))
        .with_state(api)
}

/// The product's code, with its parameters, and a status.
fn refused(err: AppError) -> Response {
    let status = StatusCode::from_u16(err.status).unwrap_or(StatusCode::BAD_REQUEST);
    if status.is_server_error() {
        tracing::error!(code = %err.code, "the instrument door could not answer");
        return (status, Json(json!({ "code": err.code }))).into_response();
    }
    let mut said = json!({ "code": err.code });
    if !err.params.is_empty() {
        said["params"] = json!(err.params);
    }
    (status, Json(said)).into_response()
}

async fn readings_sent(
    State(api): State<Api>,
    headers: HeaderMap,
    body: axum::body::Bytes,
) -> Response {
    match answered(&api, &headers, &body).await {
        Ok(answer) => Json(answer).into_response(),
        Err(err) => refused(err),
    }
}

async fn answered(
    api: &Api,
    headers: &HeaderMap,
    body: &[u8],
) -> xlarge_platform::error::Result<serde_json::Value> {
    // A build that mounts no module taking readings serves nothing here.
    let Some(sink) = readings_sink::sink() else {
        return Err(AppError::not_found("workspace.no_such_module"));
    };
    let module = sink.module();
    let closed = || AppError::not_found(format!("{module}.instrument_door_closed"));
    if !open() {
        return Err(closed());
    }
    let tenant = api.served.workspace_of(headers).map_err(|_| closed())?;
    let live = xlarge_platform::entitlement::live(&api.db, tenant.as_str()).await?;
    if !live.contains(module) {
        return Err(closed());
    }
    let handle = api.db.tenant(&tenant).await?;
    let unknown = || AppError::unauthorized(format!("{module}.unknown_key"));
    let key = xlarge_door::http::bearer(headers).ok_or_else(unknown)?;
    let keyed = sink
        .channel_of_key(&handle, key)
        .await?
        .ok_or_else(unknown)?;
    if !sink.door_open_for(&handle, &keyed.company).await? {
        return Err(closed());
    }
    // A trial that left the module read-only refuses the write here too, and
    // the instrument's program is asked to come back later.
    let ctx = Ctx::system(&api.db, &api.files, tenant.as_str()).await?;
    ctx.refuse_read_only(module, sink.action())
        .map_err(|err| AppError::busy(err.code).with("module", module))?;
    let now = api.db.clock().now();
    if !fits(format!("{}:{}", tenant.as_str(), keyed.channel), now) {
        return Err(AppError::too_many(format!("{module}.too_many_calls")));
    }
    if body.len() > MOST_BYTES {
        return Err(AppError::new(format!("{module}.too_many_readings"))
            .with("most", sink.most_in_a_batch()));
    }
    let arrived = sink.arrive(&ctx, &keyed, body).await?;
    // By its shape: how many, never the values.
    tracing::info!(
        channel = %keyed.channel,
        kept = arrived.kept,
        refused = arrived.refused,
        duplicates = arrived.duplicates,
        "an instrument sent readings"
    );
    Ok(arrived.answer)
}

#[cfg(test)]
mod tests {
    use super::note;
    use chrono::{DateTime, Utc};
    use std::collections::HashMap;

    fn at(text: &str) -> DateTime<Utc> {
        text.parse().expect("an instant")
    }

    #[test]
    fn a_channel_past_its_minute_is_dropped_when_another_is_counted() {
        let mut calls = HashMap::new();
        let first = at("2026-06-01T12:00:00Z");
        assert!(note(&mut calls, "acme:channel-1".into(), first));
        let later = at("2026-06-01T12:01:01Z");
        assert!(note(&mut calls, "acme:channel-2".into(), later));
        assert!(
            !calls.contains_key("acme:channel-1"),
            "a quiet channel stays in the map"
        );
        assert!(calls.contains_key("acme:channel-2"));
    }
}
