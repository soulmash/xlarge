//! An incident walked through the server (spec 115): a staff member reports
//! an injury with who was hurt and how; the chain keeps the incident's number
//! and never the injury; the owner reads nothing of it until they name
//! themself a health reader, which the chain keeps too; investigated, its
//! action a work order, closed once the work order is cancelled. The rest is
//! `ohs/tests/rules.rs`.
#![cfg(test)]

use serde_json::{Value, json};
use xlarge_platform::entitlement;
use xlarge_platform::identity::Role;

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
async fn an_injury_is_reported_kept_from_the_chain_and_read_by_the_named_alone() {
    let server = ready().await;
    for module in ["ohs", "work_orders", "employees", "departments"] {
        entitlement::grant(&server.db, server.tenant.as_str(), module, None, None)
            .await
            .expect("granted");
    }
    let owner = server.owner().await;
    let staff = server.joins_as("sam@example.com", Role::Staff).await;

    let reported = call(
        &server,
        &staff,
        "ohs.report",
        json!({ "kind": "injury", "occurredAt": "2020-03-04T10:30",
                "what": "A pallet slipped", "hurtOther": "A visiting driver",
                "injury": "A crushed left thumb" }),
    )
    .await;
    let id = reported["id"].as_str().expect("an id").to_string();
    let code = reported["code"].as_str().expect("a number").to_string();
    assert_eq!(reported["next"]["screen"], "screen:ohs.incident");
    assert!(reported["injury"].is_null(), "{reported}");

    // The chain names the incident and keeps nothing of the injury.
    let handle = server.db.tenant(&server.tenant).await.expect("a handle");
    let chain: Vec<Value> = handle
        .conn()
        .query("SELECT input, after FROM audit WHERE action = 'ohs.report'")
        .await
        .expect("read")
        .take(0)
        .expect("rows");
    let kept = serde_json::to_string(&chain).expect("text");
    assert!(
        !kept.contains("crushed") && !kept.contains("driver"),
        "{kept}"
    );
    assert!(kept.contains(&code) || kept.contains(&id), "{kept}");

    // The owner reads nothing until they name themself.
    let seen = call(&server, &owner, "ohs.get", json!({ "id": id })).await;
    assert!(
        seen["injury"].is_null() && seen["noHealthReaders"] == true,
        "{seen}"
    );
    call(
        &server,
        &owner,
        "ohs.add_health_reader",
        json!({ "person": "owner@example.com" }),
    )
    .await;
    let seen = call(&server, &owner, "ohs.get", json!({ "id": id })).await;
    assert_eq!(seen["injury"], "A crushed left thumb");
    let named: Vec<Value> = handle
        .conn()
        .query("SELECT actor_email, input FROM audit WHERE action = 'ohs.add_health_reader'")
        .await
        .expect("read")
        .take(0)
        .expect("rows");
    assert_eq!(named.len(), 1, "{named:?}");
    assert_eq!(named[0]["input"]["person"], "owner@example.com");

    // Investigated, its action a work order, closed once that is cancelled.
    let looking = call(
        &server,
        &owner,
        "ohs.investigate",
        json!({ "id": id, "version": seen["version"], "investigator": "owner@example.com" }),
    )
    .await;
    let acting = call(
        &server,
        &owner,
        "ohs.to_actions",
        json!({ "id": id, "version": looking["version"], "causes": "A wet ramp" }),
    )
    .await;
    let with_job = call(
        &server,
        &owner,
        "ohs.add_action",
        json!({ "id": id, "title": "Anti-slip mats", "person": "sam@example.com" }),
    )
    .await;
    let job = with_job["items"][0]["id"]
        .as_str()
        .expect("a job")
        .to_string();
    let (status, refused) = ask(
        &server,
        &owner,
        "ohs.close",
        json!({ "id": id, "version": with_job["version"] }),
    )
    .await;
    assert_eq!(status, 400, "{refused}");
    assert_eq!(refused["code"], "ohs.actions_open");
    let order = call(&server, &owner, "work_orders.get", json!({ "id": job })).await;
    call(
        &server,
        &owner,
        "work_orders.cancel",
        json!({ "id": job, "version": order["version"], "reason": "Mats bought another way" }),
    )
    .await;
    let closed = call(
        &server,
        &owner,
        "ohs.close",
        json!({ "id": id, "version": with_job["version"] }),
    )
    .await;
    assert_eq!(closed["state"], "closed");
    let _ = acting;
}
