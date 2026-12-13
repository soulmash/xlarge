//! A subcontract order walked through the server (spec 117): a painter
//! registered as a subcontractor, ten kits of a bill of two A each sent to
//! them and received back; twenty A leave the shelf and ten kits come back at
//! the A's 200.00 and the fee's 50.00; once the outbox has been drained and
//! the posting run has run, 153 holds the fee and 320 owes it to the painter,
//! once. A short component, the guard and the series are the module's own
//! tests.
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

fn amount(value: &Value) -> String {
    let text = value
        .as_str()
        .map(str::to_string)
        .unwrap_or_else(|| value.to_string());
    if text.contains('.') {
        text.trim_end_matches('0').trim_end_matches('.').to_string()
    } else {
        text
    }
}

fn balance_of(trial: &Value, code: &str) -> String {
    trial["rows"]
        .as_array()
        .expect("rows")
        .iter()
        .find(|row| row["code"] == code)
        .map(|row| amount(&row["balance"]))
        .unwrap_or_else(|| "0".into())
}

#[tokio::test]
async fn a_subcontract_order_comes_back_at_its_cost_and_its_fee_reaches_the_journal_once() {
    let server = ready().await;
    for module in ["subcontracting", "manufacturing", "stock", "accounting"] {
        entitlement::grant(&server.db, server.tenant.as_str(), module, None, None)
            .await
            .expect("granted");
    }
    let owner = server.owner().await;
    for sku in ["KIT", "A"] {
        call(
            &server,
            &owner,
            "products.create",
            json!({ "sku": sku, "name": format!("{sku} goods"), "unit": "PCS" }),
        )
        .await;
    }
    call(
        &server,
        &owner,
        "stock.receive",
        json!({ "sku": "A", "from": "SUPPLIER", "to": "STOCK", "qty": "20", "value": "200" }),
    )
    .await;
    let bill = call(
        &server,
        &owner,
        "manufacturing.add_bill",
        json!({ "product": "KIT", "name": "Painted kit", "yields": "1" }),
    )
    .await;
    let bill = call(
        &server,
        &owner,
        "manufacturing.add_part",
        json!({ "id": bill["id"], "version": bill["version"], "product": "A", "qty": "2" }),
    )
    .await;

    let painter = call(
        &server,
        &owner,
        "partners.create",
        json!({ "name": "Painter Ltd", "kind": "supplier" }),
    )
    .await;
    let partner = painter["id"].as_str().expect("a partner").to_string();
    let painter = call(
        &server,
        &owner,
        "subcontracting.register",
        json!({ "partner": partner, "specialty": "Painting" }),
    )
    .await;
    assert!(
        painter["place"]
            .as_str()
            .is_some_and(|place| place.starts_with("SUB-")),
        "{painter}"
    );
    // A customer is not somebody work is sent to.
    let customer = call(
        &server,
        &owner,
        "partners.create",
        json!({ "name": "Buyer Ltd", "kind": "customer" }),
    )
    .await;
    let (status, refused) = ask(
        &server,
        &owner,
        "subcontracting.register",
        json!({ "partner": customer["id"] }),
    )
    .await;
    assert_eq!(
        (status, refused["code"].clone()),
        (400, json!("subcontracting.not_a_supplier")),
        "{refused}"
    );

    let order = call(
        &server,
        &owner,
        "subcontracting.create",
        json!({ "subcontractor": painter["id"], "bill": bill["id"], "qty": "10", "fee": "5" }),
    )
    .await;
    assert_eq!(
        order["next"]["screen"], "screen:subcontracting.order",
        "{order}"
    );
    let sent = call(
        &server,
        &owner,
        "subcontracting.send",
        json!({ "id": order["id"], "version": order["version"] }),
    )
    .await;
    assert_eq!(sent["state"], "sent", "{sent}");
    // Sent once: the version read before is not the order's now.
    let (status, stale) = ask(
        &server,
        &owner,
        "subcontracting.send",
        json!({ "id": order["id"], "version": order["version"] }),
    )
    .await;
    assert_eq!(
        (status, stale["code"].clone()),
        (400, json!("subcontracting.stale")),
        "{stale}"
    );
    let received = call(
        &server,
        &owner,
        "subcontracting.receive",
        json!({ "id": sent["id"], "version": sent["version"] }),
    )
    .await;
    assert_eq!(received["state"], "received", "{received}");
    assert_eq!(amount(&received["materials"]), "200", "{received}");
    assert_eq!(amount(&received["worth"]), "250", "{received}");
    let kit = call(&server, &owner, "stock.cost", json!({ "sku": "KIT" })).await;
    assert_eq!(
        (kit["onHandQty"].as_str(), kit["onHandValue"].as_str()),
        (Some("10"), Some("250")),
        "{kit}"
    );

    call(&server, &owner, "events.drain", json!({})).await;
    let ran = call(&server, &owner, "accounting.post", json!({})).await;
    assert!(
        ran["refused"].as_array().is_some_and(Vec::is_empty),
        "{ran}"
    );
    // Run again, nothing more is posted.
    call(&server, &owner, "events.drain", json!({})).await;
    call(&server, &owner, "accounting.post", json!({})).await;
    let trial = call(
        &server,
        &owner,
        "accounting.trial_balance",
        json!({ "from": "2000-01-01", "to": "2100-12-31" }),
    )
    .await;
    assert_eq!(balance_of(&trial, "153"), "50", "{trial}");
    assert_eq!(balance_of(&trial, "320"), "-50", "{trial}");
    let owed = call(
        &server,
        &owner,
        "accounting.partner_balance",
        json!({ "id": partner }),
    )
    .await;
    assert_eq!(amount(&owed["balance"]), "-50", "{owed}");
}
