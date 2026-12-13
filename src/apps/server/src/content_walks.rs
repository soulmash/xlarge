//! A ready text walked through the server (spec 122): a quote's terms written
//! with the quote's placeholders, refused with an invoice's, and filled on a
//! quote through sales' door — the customer's name and the quote's number in
//! it, the day it is good until named as missing until the quote has one.
#![cfg(test)]

use serde_json::{Value, json};
use xlarge_platform::entitlement;

use crate::walk_helpers::{Fixture, ready};

async fn ask(fixture: &Fixture, token: &str, action: &str, context: Value) -> (u16, Value) {
    fixture
        .post(
            json!({ "surfaceId": "", "action": action, "context": context }),
            Some(token),
        )
        .await
}

async fn call(fixture: &Fixture, token: &str, action: &str, context: Value) -> Value {
    let (status, answer) = ask(fixture, token, action, context).await;
    assert_eq!(status, 200, "{action}: {answer}");
    answer
}

#[tokio::test]
async fn a_quote_s_terms_are_filled_from_the_quote_through_its_door() {
    let server = ready().await;
    for module in ["content_templates", "sales"] {
        entitlement::grant(&server.db, server.tenant.as_str(), module, None, None)
            .await
            .expect("granted");
    }
    let owner = server.owner().await;
    let (status, refused) = ask(
        &server,
        &owner,
        "content_templates.write",
        json!({ "title": "Terms", "kind": "quote", "language": "en",
                "body": "Invoice {invoice.number}" }),
    )
    .await;
    assert_eq!(
        (status, refused["code"].clone()),
        (400, json!("content_templates.no_such_placeholder")),
        "{refused}"
    );
    let terms = call(
        &server,
        &owner,
        "content_templates.write",
        json!({ "title": "Terms", "kind": "quote", "language": "en",
                "body": "Dear {quote.partner}, quote {quote.code} is good until {quote.valid_until}." }),
    )
    .await;
    let partner = call(
        &server,
        &owner,
        "partners.create",
        json!({ "name": "Acme Kimya", "kind": "customer" }),
    )
    .await;
    let quote = call(
        &server,
        &owner,
        "sales.create_quote",
        json!({ "partner": partner["id"] }),
    )
    .await;
    let filled = call(
        &server,
        &owner,
        "content_templates.fill",
        json!({ "text": terms["id"], "about": quote["id"] }),
    )
    .await;
    let code = quote["code"].as_str().expect("a number");
    assert_eq!(
        filled["text"],
        format!("Dear Acme Kimya, quote {code} is good until {{quote.valid_until}}."),
        "{filled}"
    );
    assert_eq!(filled["missing"], json!(["quote.valid_until"]), "{filled}");
    // The quote's own screen offers it: the texts of its kind.
    let offered = call(
        &server,
        &owner,
        "content_templates.texts",
        json!({ "kind": "quote" }),
    )
    .await;
    assert_eq!(
        offered["rows"].as_array().map(Vec::len),
        Some(1),
        "{offered}"
    );
}

#[tokio::test]
async fn a_mail_is_written_from_a_ready_text_filled_from_the_partner() {
    let server = ready().await;
    for module in ["content_templates", "partners"] {
        entitlement::grant(&server.db, server.tenant.as_str(), module, None, None)
            .await
            .expect("granted");
    }
    let owner = server.owner().await;
    let template = call(
        &server,
        &owner,
        "content_templates.write",
        json!({ "title": "Welcome", "kind": "partner", "language": "en",
                "subject": "Welcome {partner.name}",
                "body": "Dear {partner.name}, your code is {partner.code}." }),
    )
    .await;
    // The platform offers it as a mail template of a partner, and fills both
    // its subject and its body from the record.
    let offered = call(
        &server,
        &owner,
        "mail.templates",
        json!({ "kind": "partner", "language": "en" }),
    )
    .await;
    let rows = offered["rows"].as_array().expect("rows");
    assert_eq!(rows.len(), 1, "{offered}");
    assert_eq!(rows[0]["title"], json!("Welcome"));
    let partner = call(
        &server,
        &owner,
        "partners.create",
        json!({ "name": "Acme Kimya", "kind": "customer" }),
    )
    .await;
    let filled = call(
        &server,
        &owner,
        "mail.template",
        json!({ "template": template["id"], "about": partner["id"] }),
    )
    .await;
    assert_eq!(filled["subject"], json!("Welcome Acme Kimya"), "{filled}");
    assert_eq!(
        filled["body"],
        json!(format!(
            "Dear Acme Kimya, your code is {}.",
            partner["code"].as_str().expect("a code")
        )),
        "{filled}"
    );
    // A rule's send-mail action may name the template instead of typing its
    // words: the mail that leaves carries the filled subject and body.
    call(
        &server,
        &owner,
        "automation.put",
        json!({ "name": "Welcome a partner", "model": "partner", "when": "created",
                "actions": [{ "kind": "mail", "address": "new@example.com",
                              "template": template["id"] }] }),
    )
    .await;
    let second = call(
        &server,
        &owner,
        "partners.create",
        json!({ "name": "Globex", "kind": "customer" }),
    )
    .await;
    let listed = call(&server, &owner, "mail.list", json!({ "limit": 50 })).await;
    let sent = listed["rows"]
        .as_array()
        .expect("rows")
        .iter()
        .find(|row| row["address"] == json!("new@example.com"))
        .unwrap_or_else(|| panic!("no mail from the template: {listed}"));
    assert_eq!(sent["title"], json!("Welcome Globex"), "{sent}");
    assert_eq!(
        sent["body"],
        json!(format!(
            "Dear Globex, your code is {}.",
            second["code"].as_str().expect("a code")
        )),
        "{sent}"
    );
}
