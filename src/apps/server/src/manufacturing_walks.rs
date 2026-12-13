//! A manufacturing order walked through the server (spec 092): a work
//! centre, a bill making 10 from 2 of A and 1 of B a run through 30 minutes
//! at 120.00 an hour; an order for 20 made, confirmed with its copy, started
//! and completed with 1 scrapped: the components fewer by the copy, the 19
//! made carrying their cost, and a second completion refused. Batches, the
//! books and a component short are `manufacturing/tests/rules.rs`.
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
async fn an_order_is_made_by_its_bill_and_completed_once_at_what_its_goods_cost() {
    let server = ready().await;
    for module in ["manufacturing", "stock"] {
        entitlement::grant(&server.db, server.tenant.as_str(), module, None, None)
            .await
            .expect("granted");
    }
    let owner = server.owner().await;
    for (sku, unit) in [("KIT", "PCS"), ("A", "KG"), ("B", "PCS")] {
        call(
            &server,
            &owner,
            "products.create",
            json!({ "sku": sku, "name": format!("{sku} goods"), "unit": unit }),
        )
        .await;
    }
    for (sku, qty, value) in [("A", "10", "100"), ("B", "5", "20")] {
        call(
            &server,
            &owner,
            "stock.receive",
            json!({ "sku": sku, "from": "SUPPLIER", "to": "STOCK", "qty": qty, "value": value }),
        )
        .await;
    }
    call(
        &server,
        &owner,
        "manufacturing.add_centre",
        json!({ "code": "FILL", "name": "Filling", "rate": "120" }),
    )
    .await;
    let bill = call(
        &server,
        &owner,
        "manufacturing.add_bill",
        json!({ "product": "KIT", "name": "Kit", "yields": "10" }),
    )
    .await;
    assert_eq!(bill["next"]["screen"], "screen:manufacturing.bill");
    let id = bill["id"].as_str().expect("a bill").to_string();
    let mut version = bill["version"].clone();
    for (action, context) in [
        (
            "manufacturing.add_part",
            json!({ "product": "A", "qty": "2" }),
        ),
        (
            "manufacturing.add_part",
            json!({ "product": "B", "qty": "1" }),
        ),
        (
            "manufacturing.add_step",
            json!({ "name": "Fill", "centre": "FILL", "minutes": "30" }),
        ),
    ] {
        let mut context = context;
        context["id"] = json!(id);
        context["version"] = version.clone();
        version = call(&server, &owner, action, context).await["version"].clone();
    }

    // Made from the bill's own screen, which sends the bill as `id`.
    let order = call(
        &server,
        &owner,
        "manufacturing.make",
        json!({ "id": id, "qty": "20" }),
    )
    .await;
    assert_eq!(order["state"], "draft");
    let order_id = order["id"].as_str().expect("an order").to_string();
    let confirmed = call(
        &server,
        &owner,
        "manufacturing.confirm",
        json!({ "id": order_id, "version": order["version"] }),
    )
    .await;
    assert_eq!(confirmed["copiedParts"][0]["qty"], "4", "{confirmed}");
    assert_eq!(confirmed["copiedSteps"][0]["minutes"], "60");
    let (status, refused) = ask(
        &server,
        &owner,
        "manufacturing.complete",
        json!({ "id": order_id, "version": confirmed["version"] }),
    )
    .await;
    assert_eq!(
        (status, refused["code"].as_str()),
        (400, Some("manufacturing.not_now")),
        "{refused}"
    );
    let started = call(
        &server,
        &owner,
        "manufacturing.start",
        json!({ "id": order_id, "version": confirmed["version"] }),
    )
    .await;
    let done = call(
        &server,
        &owner,
        "manufacturing.complete",
        json!({ "id": order_id, "version": started["version"], "scrap": "1", "team": "Morning" }),
    )
    .await;
    assert_eq!(done["state"], "done", "{done}");
    assert_eq!(done["produced"], "19");
    assert_eq!(
        done["materials"], "48.00",
        "4 of A at 10.00 and 2 of B at 4.00"
    );
    assert_eq!(done["conversion"], "120.00");
    assert_eq!(done["operator"], "owner@example.com");
    let kit = call(&server, &owner, "stock.cost", json!({ "sku": "KIT" })).await;
    assert_eq!(
        (kit["onHandQty"].as_str(), kit["onHandValue"].as_str()),
        (Some("19"), Some("168")),
        "{kit}"
    );
    let a = call(&server, &owner, "stock.cost", json!({ "sku": "A" })).await;
    assert_eq!(a["onHandQty"], "6");
    let (status, refused) = ask(
        &server,
        &owner,
        "manufacturing.complete",
        json!({ "id": order_id, "version": done["version"] }),
    )
    .await;
    assert_eq!(
        (status, refused["code"].as_str()),
        (400, Some("manufacturing.not_now")),
        "{refused}"
    );
}
