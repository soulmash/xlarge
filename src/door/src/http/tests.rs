use super::*;
use xlarge_platform::report::{Block, Column, Table};

/// `GET /api/v1/languages` is the registry: a tag, an endonym, a
/// direction and a status for each language, in the file's order, and
/// cacheable by anybody.
#[tokio::test]
async fn the_languages_answer_is_the_registry() {
    let response = languages().await;
    assert_eq!(response.status().as_u16(), 200);
    assert_eq!(
        response
            .headers()
            .get(axum::http::header::CACHE_CONTROL)
            .and_then(|value| value.to_str().ok()),
        Some("public, max-age=3600")
    );
    let body = axum::body::to_bytes(response.into_body(), 1 << 16)
        .await
        .expect("a body");
    let body: serde_json::Value = serde_json::from_slice(&body).expect("JSON");
    let listed = body["languages"].as_array().expect("a list");
    let tags: Vec<&str> = listed.iter().filter_map(|l| l["tag"].as_str()).collect();
    assert_eq!(tags, ["en", "tr", "de"]);
    for language in listed {
        let mut keys: Vec<&String> = language.as_object().expect("an object").keys().collect();
        keys.sort();
        assert_eq!(
            keys,
            ["direction", "endonym", "status", "tag"],
            "{language}"
        );
        assert_eq!(language["direction"], "ltr");
        assert_eq!(language["status"], "shipped");
        let tag = language["tag"].as_str().unwrap_or_default();
        let registered = xlarge_platform::i18n::registry()
            .find(tag)
            .expect("a registered tag");
        assert_eq!(language["endonym"], registered.endonym.as_str());
    }
    assert_eq!(listed[0]["endonym"], "English");
    assert_eq!(listed[2]["endonym"], "Deutsch");
}

/// What the door answered for each pair of `x-xl-language` and
/// `Accept-Language` before the platform's `negotiate` (spec 210 step 1);
/// the move keeps every answer.
#[test]
fn the_door_s_language_answers_what_it_answered_before() {
    let cases: [(Option<&str>, Option<&str>, &str); 20] = [
        (None, None, "en"),
        (Some("tr"), None, "tr"),
        (Some("de"), None, "de"),
        (Some("en"), None, "en"),
        (Some("tr"), Some("de"), "tr"),
        (Some("en"), Some("tr"), "en"),
        (Some("de"), Some("en-US,en;q=0.9"), "de"),
        (Some("TR"), None, "tr"),
        (None, Some("tr"), "tr"),
        (None, Some("tr-TR,tr;q=0.9,en-US;q=0.8,en;q=0.7"), "tr"),
        (None, Some("de-DE,de;q=0.9,en;q=0.8"), "de"),
        (None, Some("de-CH"), "de"),
        (None, Some("en-GB,en;q=0.9"), "en"),
        (None, Some("fr-FR,fr;q=0.9,de;q=0.8"), "de"),
        (None, Some("fr"), "en"),
        (None, Some("pt-BR,pt;q=0.9"), "en"),
        (None, Some("*"), "en"),
        (None, Some(""), "en"),
        (None, Some(" de "), "de"),
        (None, Some("zz, tr"), "tr"),
    ];
    for (client, browser, answered) in cases {
        let mut headers = HeaderMap::new();
        if let Some(client) = client {
            headers.insert("x-xl-language", client.parse().expect("a header value"));
        }
        if let Some(browser) = browser {
            headers.insert(
                axum::http::header::ACCEPT_LANGUAGE,
                browser.parse().expect("a header value"),
            );
        }
        assert_eq!(language_of(&headers), answered, "{client:?} {browser:?}");
    }
}

#[test]
fn busy_says_when_to_ask_again() {
    let answered = ApiError::from(AppError::busy("db.busy")).into_response();
    assert_eq!(answered.status().as_u16(), 503);
    assert_eq!(
        answered
            .headers()
            .get(axum::http::header::RETRY_AFTER)
            .map(|v| v.as_bytes()),
        Some(&b"1"[..])
    );
    let refused = ApiError::from(AppError::conflict("sales.stale")).into_response();
    assert!(
        refused
            .headers()
            .get(axum::http::header::RETRY_AFTER)
            .is_none()
    );
}

#[tokio::test]
async fn a_server_error_says_its_code_and_not_its_detail() {
    let response = ApiError::from(
        AppError::internal("invoice.facturx_failed")
            .with("detail", "the renderer said SECRET")
            .with("because", "SECRET"),
    )
    .into_response();
    assert_eq!(response.status().as_u16(), 500);
    let body = axum::body::to_bytes(response.into_body(), 1 << 16)
        .await
        .expect("a body");
    let said: serde_json::Value = serde_json::from_slice(&body).expect("JSON");
    assert_eq!(
        said,
        serde_json::json!({ "code": "invoice.facturx_failed" }),
        "a server error says the code alone"
    );
}

#[test]
fn health_says_degraded_without_naming_an_index_and_stays_ok() {
    assert_eq!(healthy(&[]), "ok");
    let said = healthy(&["t_acme.mail.mail_once".to_string()]);
    assert!(!said.contains("t_acme.mail.mail_once"), "{said}");
    assert!(said.contains("degraded"), "{said}");
    // What `xlarge-server health` and the stacks' health checks read.
    assert!(said.trim_end().ends_with("ok"), "{said}");
}

/// The periods a screen may be read for are the platform's, word for
/// word: the catalog checks a screen against its copy (spec 038).
#[test]
fn the_catalog_s_periods_are_the_platform_s() {
    assert_eq!(xlarge_catalog::period::ALL, xlarge_platform::clock::PERIODS);
}

/// A document that arranges its own page (spec 038): the columns it
/// names, in its order; its parts in theirs, the words in the reader's
/// language and what a person typed as typed; a part of a kind no page
/// draws left out; and a word across a draft.
#[test]
fn a_page_is_laid_out_as_its_document_says() {
    let table = Table::new(
        "Report",
        vec![
            Column::new("method", "Method"),
            Column::new("value", "Result").numeric(),
            Column::new("unit", "Unit"),
        ],
        vec![],
    );
    let printed = serde_json::json!({
        "columns": ["value", "method", "nobody"],
        "blocks": [
            { "kind": "text", "text": "Only the items tested." },
            { "kind": "table" },
            { "kind": "text", "label": "lab.overall", "code": "lab.passed" },
            { "kind": "signatures", "lines": [{ "label": "lab.approved_by", "value": "Ann" }] },
            { "kind": "canvas" },
        ],
        "watermark": "lab.preview",
    });
    let say = |code: &str| format!("<{code}>");
    let laid = laid_out_as(table.clone(), &printed, say);
    let fields: Vec<&str> = laid.columns.iter().map(|c| c.field.as_str()).collect();
    assert_eq!(fields, ["value", "method"]);
    assert!(laid.columns[0].numeric, "a column keeps what it holds");
    assert_eq!(
        laid.blocks,
        vec![
            Block::Text {
                label: None,
                text: "Only the items tested.".into()
            },
            Block::Table,
            Block::Text {
                label: Some("<lab.overall>".into()),
                text: "<lab.passed>".into()
            },
            Block::Signatures {
                lines: vec![xlarge_platform::report::Line {
                    label: "<lab.approved_by>".into(),
                    value: "Ann".into()
                }]
            },
        ]
    );
    assert_eq!(laid.watermark.as_deref(), Some("<lab.preview>"));

    // A list naming none of the screen's columns is somebody's mistake,
    // not a page with no table; and a document that says nothing keeps
    // the page every document had.
    let wrong = laid_out_as(
        table.clone(),
        &serde_json::json!({ "columns": ["nobody"] }),
        say,
    );
    assert_eq!(wrong.columns.len(), 3);
    let plain = laid_out_as(table.clone(), &serde_json::json!({ "heading": [] }), say);
    assert!(plain.blocks.is_empty());
    assert!(plain.watermark.is_none());

    // A heading already in two languages is left as written (spec 156).
    let named = laid_out_as(
        table,
        &serde_json::json!({
            "columns": ["method"],
            "headings": { "method": "Metot / Method" },
            "title": "Rapor / Test report",
        }),
        say,
    );
    assert_eq!(named.columns[0].label, "<Metot / Method>");
    assert_eq!(named.title, "<Rapor / Test report>");
}

/// The invoice's EPC text is the page's QR, and its label is said in the
/// reader's words. No text, and the page has no code.
#[test]
fn a_payment_code_is_the_pages_qr() {
    let table = Table::new(
        "Invoice",
        vec![Column::new("description", "Description")],
        vec![],
    );
    let say = |code: &str| format!("<{code}>");
    let text = "BCD\n002\n1\nSCT\n\nAcme\nDE89370400440532013000\nEUR1.00\n\n\nN-1";
    let laid = laid_out_as(
        table.clone(),
        &serde_json::json!({ "qr": text, "qrLabel": "invoice.qr.pay" }),
        say,
    );
    assert_eq!(laid.qr.as_deref(), Some(text));
    assert_eq!(laid.qr_label.as_deref(), Some("<invoice.qr.pay>"));
    let plain = laid_out_as(table, &serde_json::json!({ "heading": [] }), say);
    assert!(plain.qr.is_none());
}
