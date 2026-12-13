//! A signature or a certificate, checked with no session (spec 098, spec 099).
//!
//! `GET /verify/signature/<id>` and `GET /verify/coa/<code>` on a workspace's
//! address. Each calls the public read of that name when the workspace has
//! the module. A build that has neither answers that this is not one of its
//! records. The page shows only the fields that read chose to show.

use std::net::SocketAddr;

use axum::Router;
use axum::extract::{ConnectInfo, Path, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use xlarge_door::http::Api;

pub fn router(api: Api) -> Router {
    Router::new()
        .route("/verify/{kind}/{code}", get(page))
        .route_layer(axum::middleware::from_fn_with_state(
            api.clone(),
            xlarge_door::workspaces::one_turn_each,
        ))
        .with_state(api)
}

fn action_of(kind: &str) -> Option<&'static str> {
    match kind {
        "signature" => Some("esign.verify"),
        "coa" => Some("coa.verify"),
        "calibration" => Some("refstd.verify"),
        _ => None,
    }
}

/// The language the browser asks for, of the registry's (spec 210): the
/// platform's `negotiate` over `Accept-Language` alone, as a page a browser
/// opens carries no client header.
fn language(headers: &HeaderMap) -> String {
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

fn word(dict: &serde_json::Value, key: &str, fallback: &str) -> String {
    dict.get(key)
        .and_then(serde_json::Value::as_str)
        .unwrap_or(fallback)
        .to_string()
}

/// Fields a verification may show. Anything else the action answered — an
/// address, a customer — is left off the page.
const SHOWN: &[(&str, &str)] = &[
    ("signerName", "Signed by"),
    ("meaning", "Meaning"),
    ("documentKind", "Document"),
    ("documentId", "Document"),
    ("number", "Number"),
    ("revision", "Revision"),
    ("currentRevision", "Current revision"),
    ("lot", "Lot"),
    ("day", "Day"),
    ("replaced", "Replaced"),
    ("at", "When"),
    ("digest", "Digest"),
    ("algorithm", "Algorithm"),
    ("kind", "Kind"),
    ("publicKey", "Public key"),
    ("signature", "Signature"),
    ("equipment", "Instrument"),
];

fn shown_value(value: &serde_json::Value) -> Option<String> {
    match value {
        serde_json::Value::String(text) if !text.is_empty() => Some(text.clone()),
        serde_json::Value::Number(number) => Some(number.to_string()),
        serde_json::Value::Bool(flag) => Some(flag.to_string()),
        _ => None,
    }
}

fn page_of(dict: &serde_json::Value, lang: &str, heading: &str, said: &str, rows: &str) -> String {
    let title = escaped(&word(dict, "esign.page.title", "Verification"));
    format!(
        "<!doctype html><html lang=\"{lang}\"><head><meta charset=\"utf-8\">\
         <meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\
         <meta name=\"robots\" content=\"noindex\">\
         <title>{title}</title><style>\
         body{{font-family:system-ui,sans-serif;margin:0;padding:16px;color:#1f2937;background:#fff}}\
         main{{max-width:40rem}}\
         dt{{margin-top:12px;font-weight:600}}\
         dd{{margin:0;overflow-wrap:anywhere}}\
         </style></head><body><main>\
         <h1>{heading}</h1><p role=\"status\">{said}</p>{rows}</main></body></html>",
        lang = escaped(lang),
        heading = escaped(heading),
        said = escaped(said),
    )
}

fn rows_of(dict: &serde_json::Value, value: &serde_json::Value) -> String {
    let mut rows = String::from("<dl>");
    for (key, fallback) in SHOWN {
        let Some(text) = value.get(*key).and_then(shown_value) else {
            continue;
        };
        let label = word(dict, &format!("esign.page.{key}"), fallback);
        rows.push_str("<dt>");
        rows.push_str(&escaped(&label));
        rows.push_str("</dt><dd>");
        rows.push_str(&escaped(&text));
        rows.push_str("</dd>");
    }
    rows.push_str("</dl>");
    rows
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

fn wants_json(headers: &HeaderMap) -> bool {
    headers
        .get(header::ACCEPT)
        .and_then(|value| value.to_str().ok())
        .is_some_and(|value| value.contains("application/json"))
}

fn missing(headers: &HeaderMap, dict: &serde_json::Value) -> Response {
    if wants_json(headers) {
        return (
            StatusCode::NOT_FOUND,
            [(header::CACHE_CONTROL, "no-store")],
            axum::Json(serde_json::json!({ "found": false })),
        )
            .into_response();
    }
    let said = word(
        dict,
        "esign.page.missing",
        "This is not one of this workspace.",
    );
    html(
        StatusCode::NOT_FOUND,
        page_of(
            dict,
            &language(headers),
            &word(dict, "esign.page.title", "Verification"),
            &said,
            "",
        ),
    )
}

/// `GET /verify/{kind}/{code}`. The code is a public id, never a bearer, and
/// it is not written to the log.
async fn page(
    State(api): State<Api>,
    headers: HeaderMap,
    peer: Option<axum::Extension<ConnectInfo<SocketAddr>>>,
    Path((kind, code)): Path<(String, String)>,
) -> Response {
    let lang = language(&headers);
    let dict = xlarge_door::product()
        .dictionary(&lang)
        .unwrap_or_else(|_| serde_json::json!({}));
    let Some(action) = action_of(&kind) else {
        return missing(&headers, &dict);
    };
    if code.is_empty() || code.len() > 80 || !code.chars().all(|c| c.is_ascii_alphanumeric()) {
        return missing(&headers, &dict);
    }
    let tenant = match api.served.workspace_of(&headers) {
        Ok(tenant) => tenant,
        Err(_) => return missing(&headers, &dict),
    };
    let client = xlarge_door::http::caller(
        api.client_header.as_ref(),
        &headers,
        peer.map(|axum::Extension(ConnectInfo(at))| at),
    )
    .await;
    match xlarge_door::http::answer_a_stranger(
        &api.db,
        &api.files,
        &api.registry,
        tenant.as_str(),
        &client,
        action,
        serde_json::json!({ "id": code }),
    )
    .await
    {
        Ok(value) => {
            if wants_json(&headers) {
                return (
                    StatusCode::OK,
                    [(header::CACHE_CONTROL, "no-store")],
                    axum::Json(value),
                )
                    .into_response();
            }
            let said = word(
                &dict,
                "esign.page.found",
                "This record is this workspace's.",
            );
            html(
                StatusCode::OK,
                page_of(
                    &dict,
                    &lang,
                    &word(&dict, "esign.page.title", "Verification"),
                    &said,
                    &rows_of(&dict, &value),
                ),
            )
        }
        Err(err) if err.status == 404 || err.code == "action.unknown" => missing(&headers, &dict),
        Err(err) => {
            tracing::warn!(code = %err.code, "a verification was not answered");
            StatusCode::SERVICE_UNAVAILABLE.into_response()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What this page answered for each `Accept-Language` before the
    /// platform's `negotiate` (spec 210 step 1); the move keeps every answer.
    #[test]
    fn the_verify_page_s_language_answers_what_it_answered_before() {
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
            assert_eq!(language(&headers), answered, "{asked:?}");
        }
    }

    /// The page says an older revision was replaced, and it does not print a
    /// customer or a result the action happened to answer (spec 099).
    #[test]
    fn a_replaced_certificate_says_so_and_leaves_the_customer_off() {
        let value = serde_json::json!({
            "number": "COA-000001",
            "revision": 1,
            "currentRevision": 2,
            "lot": "PAINT-1-B7",
            "day": "2026-10-22",
            "replaced": true,
            "customer": "Acme Kimya",
            "frozen": "7.1 ± 0.2",
        });
        let dict = serde_json::json!({});
        let rows = rows_of(&dict, &value);
        assert!(rows.contains("Replaced"));
        assert!(rows.contains(">true<"));
        assert!(rows.contains("COA-000001"));
        assert!(rows.contains("PAINT-1-B7"));
        assert!(!rows.contains("Acme"));
        assert!(!rows.contains("7.1"));
        let page = page_of(
            &dict,
            "en",
            "Verification",
            "This record is this workspace's.",
            &rows,
        );
        assert!(page.contains("Replaced"));
        assert!(page.contains("<html lang=\"en\">"));
        assert!(!page.contains("Acme"));
        assert!(!page.contains("7.1"));
    }

    /// A calibration certificate is checked by its own kind. The page names
    /// the instrument and leaves the customer off (spec 105).
    #[test]
    fn a_calibration_check_names_the_instrument_and_leaves_the_customer_off() {
        assert_eq!(action_of("calibration"), Some("refstd.verify"));
        let value = serde_json::json!({
            "number": "CAL-000001",
            "revision": 1,
            "currentRevision": 1,
            "lot": "BAL-1",
            "equipment": "BAL-1",
            "day": "2026-10-22",
            "replaced": false,
            "customer": "Acme Kimya",
        });
        let rows = rows_of(&serde_json::json!({}), &value);
        assert!(rows.contains("Instrument"));
        assert!(rows.contains("BAL-1"));
        assert!(rows.contains("CAL-000001"));
        assert!(!rows.contains("Acme"));
    }
}
