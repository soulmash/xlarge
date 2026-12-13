//! A repair walked through the server (spec 094): opened for a customer's
//! pump, confirmed, started, a spare part and an hour of labour, repaired, its
//! invoice made once with the charged lines and refused a second time. The
//! warranty, the books and the parts short are `repair/tests/rules.rs`.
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
async fn a_repair_is_opened_worked_repaired_and_invoiced_once() {
    let server = ready().await;
    for module in ["repair", "sales", "stock", "invoice"] {
        entitlement::grant(&server.db, server.tenant.as_str(), module, None, None)
            .await
            .expect("granted");
    }
    let owner = server.owner().await;
    let partner = call(
        &server,
        &owner,
        "partners.create",
        json!({ "name": "Aegean Hotels", "kind": "customer" }),
    )
    .await["id"]
        .as_str()
        .expect("a partner")
        .to_string();
    call(
        &server,
        &owner,
        "products.create",
        json!({ "sku": "PUMP", "name": "Dosing pump", "unit": "PCS" }),
    )
    .await;
    let seal = call(
        &server,
        &owner,
        "products.create",
        json!({ "sku": "SEAL", "name": "Seal", "unit": "PCS" }),
    )
    .await;
    call(
        &server,
        &owner,
        "sales.set_price",
        json!({ "id": format!("product:{}", seal["id"].as_str().expect("an id")), "price": "40", "vat": "KDV20" }),
    )
    .await;
    call(
        &server,
        &owner,
        "stock.receive",
        json!({ "sku": "SEAL", "from": "SUPPLIER", "to": "STOCK", "qty": "3", "value": "30" }),
    )
    .await;

    let opened = call(
        &server,
        &owner,
        "repair.open",
        json!({ "product": "PUMP", "partner": partner, "description": "Leaks at the seal" }),
    )
    .await;
    assert_eq!(opened["next"]["screen"], "screen:repair.order");
    let id = opened["id"].as_str().expect("a repair").to_string();
    let confirmed = call(
        &server,
        &owner,
        "repair.confirm",
        json!({ "id": id, "version": opened["version"] }),
    )
    .await;
    let started = call(
        &server,
        &owner,
        "repair.start",
        json!({ "id": id, "version": confirmed["version"] }),
    )
    .await;
    let with = call(
        &server,
        &owner,
        "repair.add_part",
        json!({ "id": id, "version": started["version"], "product": "SEAL", "qty": "1" }),
    )
    .await;
    assert_eq!(with["expectedCost"], "10.00", "{with}");
    let with = call(
        &server,
        &owner,
        "repair.add_labour",
        json!({ "id": id, "version": with["version"], "description": "Replaced the seal",
                "hours": "1", "rate": "600", "vat": "KDV20" }),
    )
    .await;
    let done = call(
        &server,
        &owner,
        "repair.repair",
        json!({ "id": id, "version": with["version"] }),
    )
    .await;
    assert_eq!(done["state"], "repaired", "{done}");
    let seal_left = call(&server, &owner, "stock.cost", json!({ "sku": "SEAL" })).await;
    assert_eq!(seal_left["onHandQty"], "2");

    let invoiced = call(
        &server,
        &owner,
        "repair.invoice",
        json!({ "id": id, "version": done["version"] }),
    )
    .await;
    assert_eq!(invoiced["lines"], 2, "{invoiced}");
    let invoice = call(
        &server,
        &owner,
        "invoice.invoice",
        json!({ "id": invoiced["invoice"] }),
    )
    .await;
    // 40.00 for the seal and 600.00 for the hour, before VAT.
    assert_eq!(invoice["net"], "640.00", "{invoice}");
    let now = call(&server, &owner, "repair.order", json!({ "id": id })).await;
    let (status, refused) = ask(
        &server,
        &owner,
        "repair.invoice",
        json!({ "id": id, "version": now["version"] }),
    )
    .await;
    assert_eq!(
        (status, refused["code"].as_str()),
        (400, Some("repair.invoiced")),
        "{refused}"
    );
}

/// A repair order's label is a PDF sticker whose first column is its number,
/// so the QR code carries the order and nothing about the customer
/// (spec 178).
#[tokio::test]
async fn a_repair_label_is_a_sticker_carrying_the_order_number() {
    use axum::body::Body;
    use tower::ServiceExt;

    let server = ready().await;
    for module in ["repair", "stock"] {
        entitlement::grant(&server.db, server.tenant.as_str(), module, None, None)
            .await
            .expect("granted");
    }
    let owner = server.owner().await;
    call(
        &server,
        &owner,
        "products.create",
        json!({ "sku": "PUMP", "name": "Dosing pump", "unit": "PCS" }),
    )
    .await;
    let opened = call(
        &server,
        &owner,
        "repair.open",
        json!({ "product": "PUMP", "description": "Leaks at the seal" }),
    )
    .await;
    let id = opened["id"].as_str().expect("a repair");
    let code = opened["code"].as_str().expect("its number");

    let label = xlarge_catalog::SurfaceDef::parse(
        crate::modules::surface("repair.label").expect("the label screen"),
    )
    .expect("a screen");
    let first = label
        .components
        .iter()
        .find_map(|component| component.properties.get("columns"))
        .and_then(|columns| columns.as_array()?.first()?.get("field")?.as_str())
        .expect("a first column");
    assert_eq!(first, "code", "the QR code would not carry the number");

    let response = server
        .router
        .clone()
        .oneshot(
            axum::http::Request::builder()
                .uri(format!(
                    "/api/v1/export/repair.label?shape=label&language=tr&about={id}"
                ))
                .header("authorization", format!("Bearer {owner}"))
                .body(Body::empty())
                .expect("a request"),
        )
        .await
        .expect("a response");
    assert_eq!(response.status().as_u16(), 200);
    let headers = response.headers().clone();
    assert_eq!(headers["content-type"], "application/pdf");
    assert!(
        headers["content-disposition"]
            .to_str()
            .expect("text")
            .ends_with(".pdf\""),
        "{:?}",
        headers["content-disposition"]
    );
    assert!(!code.is_empty(), "an order has a number");
    let bytes = axum::body::to_bytes(response.into_body(), 1 << 22)
        .await
        .expect("a body");
    assert!(bytes.starts_with(b"%PDF-"), "not really a pdf");
}
