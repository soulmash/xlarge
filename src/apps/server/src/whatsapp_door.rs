//! WhatsApp's inbound door (spec 175). Meta calls `GET` and `POST`
//! `/api/v1/whatsapp`. The bytes of a POST are handed on unchanged: the
//! signature is over those bytes, and parsing them first would refuse a
//! genuine call. The flood guard (spec 169) counts this path. The website
//! form's daily cap does not.

use axum::Router;
use axum::body::Bytes;
use axum::extract::{Query, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use serde::Deserialize;
use xlarge_door::http::Api;
use xlarge_module_crm::inbound::{self, DoorAnswer};
use xlarge_platform::context::Ctx;

const MOST_BODY: usize = 1024 * 1024;

pub fn router(api: Api) -> Router {
    Router::new()
        .route(
            "/api/v1/whatsapp",
            get(verify)
                .post(receive)
                .layer(axum::extract::DefaultBodyLimit::max(MOST_BODY)),
        )
        .route_layer(axum::middleware::from_fn_with_state(
            api.clone(),
            xlarge_door::workspaces::one_turn_each,
        ))
        .with_state(api)
}

#[derive(Deserialize)]
struct Hub {
    #[serde(default, rename = "hub.mode")]
    mode: Option<String>,
    #[serde(default, rename = "hub.verify_token")]
    token: Option<String>,
    #[serde(default, rename = "hub.challenge")]
    challenge: Option<String>,
}

async fn here(api: &Api, headers: &HeaderMap) -> Option<Ctx> {
    let tenant = api.served.workspace_of(headers).ok()?;
    let live = xlarge_platform::entitlement::live(&api.db, tenant.as_str())
        .await
        .ok()?;
    if !live.iter().any(|module| module == "crm") {
        return None;
    }
    Ctx::system(&api.db, &api.files, tenant.as_str()).await.ok()
}

fn reply(answer: DoorAnswer) -> Response {
    let status = StatusCode::from_u16(answer.status).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR);
    if answer.plain {
        let mut response = (status, answer.body).into_response();
        response.headers_mut().insert(
            header::CONTENT_TYPE,
            axum::http::HeaderValue::from_static("text/plain; charset=utf-8"),
        );
        response
    } else {
        status.into_response()
    }
}

async fn verify(State(api): State<Api>, headers: HeaderMap, Query(hub): Query<Hub>) -> Response {
    let Some(ctx) = here(&api, &headers).await else {
        return StatusCode::NOT_FOUND.into_response();
    };
    match inbound::verify(
        ctx.handle(),
        hub.mode.as_deref(),
        hub.token.as_deref(),
        hub.challenge.as_deref(),
    )
    .await
    {
        Ok(answer) => reply(answer),
        Err(err) => {
            tracing::debug!(code = err.code.as_str(), "whatsapp.refused");
            StatusCode::SERVICE_UNAVAILABLE.into_response()
        }
    }
}

async fn receive(State(api): State<Api>, headers: HeaderMap, body: Bytes) -> Response {
    let Some(ctx) = here(&api, &headers).await else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let signature = headers
        .get("x-hub-signature-256")
        .and_then(|value| value.to_str().ok());
    match inbound::post(&ctx, &api.registry, &body, signature).await {
        Ok(answer) => reply(answer),
        Err(err) => {
            tracing::debug!(code = err.code.as_str(), "whatsapp.not_kept");
            StatusCode::SERVICE_UNAVAILABLE.into_response()
        }
    }
}
