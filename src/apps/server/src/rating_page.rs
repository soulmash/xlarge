//! A rating link, opened with no session (spec 178).
//!
//! `GET /rate/<token>/<score>` on a workspace's address. The first open
//! records that score. A later open says so and changes nothing. Nothing of
//! who opened it is read.

use axum::Router;
use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use xlarge_door::http::Api;
use xlarge_platform::context::Ctx;
use xlarge_platform::rating::Outcome;

pub fn router(api: Api) -> Router {
    Router::new()
        .route("/rate/{token}/{score}", get(go))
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

/// The language the browser asks for, of the registry's (spec 210): the
/// platform's `negotiate` over `Accept-Language` alone, as a page a browser
/// opens carries no client header.
fn language_of(headers: &HeaderMap) -> String {
    xlarge_platform::i18n::negotiate_browser(headers)
        .tag
        .clone()
}

fn escaped(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

/// The page: a heading and one sentence. No script, and nothing of the link.
fn drawn(lang: &str, said: &str) -> String {
    let title = escaped(&xlarge_platform::i18n::say(lang, "rating.page.title", &[]));
    let body = escaped(&xlarge_platform::i18n::say(
        lang,
        &format!("rating.page.{said}"),
        &[],
    ));
    format!(
        "<!doctype html><html lang=\"{lang}\"><head><meta charset=\"utf-8\">\
         <meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\
         <meta name=\"robots\" content=\"noindex\">\
         <title>{title}</title><style>\
         body{{font-family:system-ui,sans-serif;margin:0;padding:16px;color:#1f2937;background:#fff}}\
         main{{max-width:480px}}\
         </style></head><body><main>\
         <h1>{title}</h1><p role=\"status\">{body}</p></main></body></html>",
        lang = escaped(lang),
    )
}

fn html(status: StatusCode, body: String) -> Response {
    (
        status,
        [
            (header::CONTENT_TYPE, "text/html; charset=utf-8"),
            (header::CACHE_CONTROL, "no-store"),
        ],
        body,
    )
        .into_response()
}

/// `GET /rate/<token>/<score>`: one score, recorded once.
async fn go(
    State(api): State<Api>,
    headers: HeaderMap,
    Path((token, score)): Path<(String, String)>,
) -> Response {
    let lang = language_of(&headers);
    let Some(ctx) = workspace(&api, &headers).await else {
        return html(StatusCode::NOT_FOUND, drawn(&lang, "unknown"));
    };
    let Ok(score) = score.parse::<i64>() else {
        return html(StatusCode::NOT_FOUND, drawn(&lang, "unknown"));
    };
    if !(1..=5).contains(&score) {
        return html(StatusCode::NOT_FOUND, drawn(&lang, "unknown"));
    }
    match xlarge_platform::rating::open(ctx.handle(), &token, score).await {
        Ok(Outcome::Kept) => html(StatusCode::OK, drawn(&lang, "thanks")),
        Ok(Outcome::Again) => html(StatusCode::OK, drawn(&lang, "again")),
        Ok(Outcome::Missing) => html(StatusCode::NOT_FOUND, drawn(&lang, "unknown")),
        Err(err) => {
            tracing::warn!(code = %err.code, "a rating was not kept");
            StatusCode::SERVICE_UNAVAILABLE.into_response()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::drawn;
    use axum::http::HeaderMap;

    /// What this page answered for each `Accept-Language` before the
    /// platform's `negotiate` (spec 210 step 1); the move keeps every answer.
    #[test]
    fn the_rating_page_s_language_answers_what_it_answered_before() {
        let cases: [(Option<&str>, &str); 14] = [
            (None, "en"),
            (Some(""), "en"),
            (Some("tr"), "tr"),
            (Some("TR"), "tr"),
            (Some(" de "), "de"),
            (Some("tr-TR,tr;q=0.9,en-US;q=0.8,en;q=0.7"), "tr"),
            (Some("de-DE,de;q=0.9,en;q=0.8"), "de"),
            (Some("de-CH"), "de"),
            (Some("en-GB,en;q=0.9"), "en"),
            (Some("fr-FR,fr;q=0.9,de;q=0.8"), "de"),
            (Some("fr"), "en"),
            (Some("pt-BR,pt;q=0.9"), "en"),
            (Some("*"), "en"),
            (Some("zz, tr"), "tr"),
        ];
        for (asked, answered) in cases {
            let mut headers = HeaderMap::new();
            if let Some(asked) = asked {
                headers.insert(
                    axum::http::header::ACCEPT_LANGUAGE,
                    asked.parse().expect("a header value"),
                );
            }
            assert_eq!(super::language_of(&headers), answered, "{asked:?}");
        }
    }

    #[test]
    fn the_page_is_a_sentence_and_has_no_script() {
        let page = drawn("en", "thanks");
        assert!(!page.to_ascii_lowercase().contains("<script"));
        assert!(page.contains("lang=\"en\""));
        assert!(page.contains("Thank you"));
        let german = drawn("de", "again");
        assert!(german.contains("lang=\"de\""));
        assert!(german.contains("bereits"));
    }
}
