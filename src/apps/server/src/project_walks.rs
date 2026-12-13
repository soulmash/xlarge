//! A project's hours billed, walked through the server (spec 089): a project
//! for a customer at an hourly rate, billed as a service; two tasks, one
//! given to the owner, hours logged on both; the unbilled hours made one draft
//! sales order through the registry, a line per task at the rate; billed
//! once and refused a second time; and the order cancelled, its hours
//! unbilled by the project's hook and billed again.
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
async fn a_project_s_hours_become_a_draft_order_once_and_come_back_when_it_is_cancelled() {
    let server = ready().await;
    for module in ["project", "sales"] {
        entitlement::grant(&server.db, server.tenant.as_str(), module, None, None)
            .await
            .expect("granted");
    }
    let owner = server.owner().await;
    let partner = call(
        &server,
        &owner,
        "partners.create",
        json!({ "name": "Aegean Software", "kind": "customer" }),
    )
    .await["id"]
        .as_str()
        .expect("a partner")
        .to_string();
    let service = call(
        &server,
        &owner,
        "products.create",
        json!({ "sku": "CONSULT", "name": "Consulting hour", "unit": "H", "kind": "service" }),
    )
    .await["id"]
        .as_str()
        .expect("a service")
        .to_string();
    call(
        &server,
        &owner,
        "sales.set_price",
        json!({ "id": format!("product:{service}"), "price": "1000", "vat": "KDV20" }),
    )
    .await;

    let project = call(
        &server,
        &owner,
        "project.create",
        json!({ "name": "New website", "partner": partner }),
    )
    .await;
    assert_eq!(project["next"]["screen"], "screen:project.project");
    let id = project["id"].as_str().expect("a project").to_string();
    // Billing needs its rate and its service: refused, then set where it is
    // read.
    let (status, refused) = ask(
        &server,
        &owner,
        "project.bill",
        json!({ "id": id, "version": project["version"] }),
    )
    .await;
    assert_eq!(
        (status, refused["code"].as_str()),
        (400, Some("project.no_rate")),
        "{refused}"
    );
    let card = call(
        &server,
        &owner,
        "project.update",
        json!({ "id": id, "version": project["version"], "rate": "1500", "service": service }),
    )
    .await;
    assert_eq!(card["serviceName"], "Consulting hour");

    let mut tasks = Vec::new();
    for name in ["Home page", "Contact page"] {
        let task = call(
            &server,
            &owner,
            "project.add_task",
            json!({ "id": id, "name": name, "assignee": "owner@example.com", "plannedHours": "8" }),
        )
        .await;
        tasks.push(task["id"].as_str().expect("a task").to_string());
    }
    for (task, hours) in [(&tasks[0], "6"), (&tasks[0], "1.5"), (&tasks[1], "2")] {
        call(
            &server,
            &owner,
            "project.log_hours",
            json!({ "task": task, "hours": hours, "text": "Worked on it" }),
        )
        .await;
    }
    let stands = call(&server, &owner, "project.project", json!({ "id": id })).await;
    assert_eq!(stands["logged"], "9.5", "{stands}");
    assert_eq!(stands["unbilled"], "9.5");

    let billed = call(
        &server,
        &owner,
        "project.bill",
        json!({ "id": id, "version": card["version"] }),
    )
    .await;
    assert_eq!(billed["lines"], 2, "{billed}");
    assert_eq!(billed["next"]["screen"], "screen:sales.order");
    let order_id = billed["order"].as_str().expect("an order").to_string();
    let order = call(&server, &owner, "sales.order", json!({ "id": order_id })).await;
    assert_eq!(order["state"], "draft", "{order}");
    assert_eq!(order["lines"].as_array().map(Vec::len), Some(2));
    // 9.5 hours at 1500: 14250 before VAT.
    assert_eq!(order["net"], "14250.00", "{order}");

    // Billed once: there is nothing left to bill, and billed hours stay.
    let stands = call(&server, &owner, "project.project", json!({ "id": id })).await;
    assert_eq!(stands["unbilled"], "0");
    let (status, refused) = ask(
        &server,
        &owner,
        "project.bill",
        json!({ "id": id, "version": stands["version"] }),
    )
    .await;
    assert_eq!(
        (status, refused["code"].as_str()),
        (400, Some("project.nothing_to_bill")),
        "{refused}"
    );
    let line = &stands["hours"][0];
    let (status, refused) = ask(
        &server,
        &owner,
        "project.correct_hours",
        json!({ "id": line["id"], "version": line["version"], "hours": "9" }),
    )
    .await;
    assert_eq!(
        (status, refused["code"].as_str()),
        (400, Some("project.billed")),
        "{refused}"
    );

    // The order cancelled: its hours are unbilled, and billed again.
    call(
        &server,
        &owner,
        "sales.cancel_order",
        json!({ "id": order_id, "version": order["version"] }),
    )
    .await;
    let stands = call(&server, &owner, "project.project", json!({ "id": id })).await;
    assert_eq!(stands["unbilled"], "9.5", "{stands}");
    let again = call(
        &server,
        &owner,
        "project.bill",
        json!({ "id": id, "version": stands["version"] }),
    )
    .await;
    assert_ne!(again["order"], billed["order"], "a new order");
}
