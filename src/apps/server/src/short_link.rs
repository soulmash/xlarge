//! A short link, opened with no session (spec 178).
//!
//! `GET /s/<code>` on a workspace's address. The answer is the page the link
//! names. The count goes up by one. Nothing of who opened it is read.

use axum::Router;
use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Redirect, Response};
use axum::routing::get;
use xlarge_door::http::Api;
use xlarge_platform::context::Ctx;

pub fn router(api: Api) -> Router {
    Router::new()
        .route("/s/{code}", get(go))
        .route_layer(axum::middleware::from_fn_with_state(
            api.clone(),
            xlarge_door::workspaces::one_turn_each,
        ))
        .with_state(api)
}

/// The workspace the host names, as its machine.
async fn workspace(api: &Api, headers: &HeaderMap) -> Option<Ctx> {
    let tenant = api.served.workspace_of(headers).ok()?;
    Ctx::system(&api.db, &api.files, tenant.as_str()).await.ok()
}

/// Where an open sends the reader: the page, and nothing else.
fn redirect(url: &str) -> Response {
    Redirect::to(url).into_response()
}

/// `GET /s/<code>`: one added to the count, then the page.
async fn go(State(api): State<Api>, headers: HeaderMap, Path(code): Path<String>) -> Response {
    let Some(ctx) = workspace(&api, &headers).await else {
        return StatusCode::NOT_FOUND.into_response();
    };
    match xlarge_platform::links::open(ctx.handle(), &code).await {
        Ok(Some(url)) => redirect(&url),
        Ok(None) => StatusCode::NOT_FOUND.into_response(),
        Err(err) => {
            tracing::warn!(code = %err.code, "a short link was not opened");
            StatusCode::SERVICE_UNAVAILABLE.into_response()
        }
    }
}

#[cfg(test)]
mod tests {
    use axum::http::{StatusCode, header};

    #[test]
    fn opening_answers_with_the_page_and_nothing_else() {
        let response = super::redirect("https://example.com/a");
        assert_eq!(response.status(), StatusCode::SEE_OTHER);
        assert_eq!(
            response
                .headers()
                .get(header::LOCATION)
                .map(|value| value.as_bytes()),
            Some(&b"https://example.com/a"[..])
        );
    }
}
