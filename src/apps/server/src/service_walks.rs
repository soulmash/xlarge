//! A service job walked through the server (spec 090): planned for a
//! customer and given to a technician, started, two parts from the van and an
//! hour of labour, one part under warranty, completed with a note; the van
//! two parts fewer; the job's invoice made once, with its two chargeable
//! lines, and refused a second time. What the books were told is
//! `service/tests/rules.rs`, to the journal after the posting run.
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
async fn a_job_is_planned_worked_completed_and_invoiced_once() {
    let server = ready().await;
    for module in ["service", "sales", "stock", "invoice"] {
        entitlement::grant(&server.db, server.tenant.as_str(), module, None, None)
            .await
            .expect("granted");
    }
    let owner = server.owner().await;
    let partner = call(
        &server,
        &owner,
        "partners.create",
        json!({ "name": "Aegean Hotels", "kind": "customer", "address": "Kordon 1", "city": "Izmir" }),
    )
    .await["id"]
        .as_str()
        .expect("a partner")
        .to_string();
    for (sku, price) in [("FILTER", "150"), ("SEAL", "40")] {
        let product = call(
            &server,
            &owner,
            "products.create",
            json!({ "sku": sku, "name": format!("{sku} part"), "unit": "PCS" }),
        )
        .await;
        call(
            &server,
            &owner,
            "sales.set_price",
            json!({ "id": format!("product:{}", product["id"].as_str().expect("an id")), "price": price, "vat": "KDV20" }),
        )
        .await;
        call(
            &server,
            &owner,
            "stock.receive",
            json!({ "sku": sku, "from": "SUPPLIER", "to": "STOCK", "qty": "3" }),
        )
        .await;
    }

    let planned = call(
        &server,
        &owner,
        "service.plan",
        json!({
            "partner": partner, "plannedAt": "2099-01-05T10:00",
            "description": "Service the boiler", "technician": "owner@example.com"
        }),
    )
    .await;
    assert_eq!(planned["next"]["screen"], "screen:service.job");
    assert_eq!(planned["site"], "Kordon 1, Izmir", "the customer's address");
    let id = planned["id"].as_str().expect("a job").to_string();
    let started = call(
        &server,
        &owner,
        "service.start",
        json!({ "id": id, "version": planned["version"] }),
    )
    .await;
    let mut version = started["version"].clone();
    for (sku, chargeable) in [("FILTER", true), ("SEAL", false)] {
        let job = call(
            &server,
            &owner,
            "service.add_part",
            json!({ "id": id, "version": version, "product": sku, "qty": "1", "chargeable": chargeable }),
        )
        .await;
        version = job["version"].clone();
    }
    let job = call(
        &server,
        &owner,
        "service.add_labour",
        json!({ "id": id, "version": version, "description": "Replaced the filter",
                "hours": "1", "rate": "800", "vat": "KDV20" }),
    )
    .await;
    assert_eq!(job["items"].as_array().map(Vec::len), Some(3), "{job}");

    let (status, refused) = ask(
        &server,
        &owner,
        "service.complete",
        json!({ "id": id, "version": job["version"], "note": "" }),
    )
    .await;
    assert_eq!(
        (status, refused["code"].as_str()),
        (400, Some("service.note_needed")),
        "{refused}"
    );
    let done = call(
        &server,
        &owner,
        "service.complete",
        json!({ "id": id, "version": job["version"], "note": "Boiler serviced, filter replaced" }),
    )
    .await;
    assert_eq!(done["state"], "done", "{done}");
    let (status, refused) = ask(
        &server,
        &owner,
        "service.add_labour",
        json!({ "id": id, "version": done["version"], "description": "More",
                "hours": "1", "rate": "800", "vat": "KDV20" }),
    )
    .await;
    assert_eq!(
        (status, refused["code"].as_str()),
        (400, Some("service.done")),
        "{refused}"
    );

    let invoiced = call(
        &server,
        &owner,
        "service.invoice",
        json!({ "id": id, "version": done["version"] }),
    )
    .await;
    assert_eq!(invoiced["lines"], 2, "{invoiced}");
    assert_eq!(invoiced["next"]["screen"], "screen:invoice.invoice");
    let invoice = call(
        &server,
        &owner,
        "invoice.invoice",
        json!({ "id": invoiced["invoice"] }),
    )
    .await;
    assert_eq!(invoice["state"], "draft", "{invoice}");
    assert_eq!(invoice["lines"].as_array().map(Vec::len), Some(2));
    // 150 and 800 before VAT.
    assert_eq!(invoice["net"], "950.00", "{invoice}");
    let now = call(&server, &owner, "service.job", json!({ "id": id })).await;
    let (status, refused) = ask(
        &server,
        &owner,
        "service.invoice",
        json!({ "id": id, "version": now["version"] }),
    )
    .await;
    assert_eq!(
        (status, refused["code"].as_str()),
        (400, Some("service.invoiced")),
        "{refused}"
    );
}
