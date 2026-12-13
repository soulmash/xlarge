//! The personnel card, the blood group and four eyes before leaving, walked
//! through the server (spec 118): HR fills a card's personnel card and a
//! school, a health reader its blood group; the chain holds none of it, only
//! that it changed; the person erased, the personnel card goes and the
//! blood group stays, a health file the law keeps; and with the owner's
//! setting on, a leaving waits for another manager's yes.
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

/// The one step waiting under a subject, for whoever may decide it.
async fn waiting_step(fixture: &Fixture, token: &str, subject: &str) -> String {
    let inbox = call(fixture, token, "approvals.inbox", json!({})).await;
    let rows: Vec<&Value> = inbox["rows"]
        .as_array()
        .expect("rows")
        .iter()
        .filter(|row| row["subject"] == subject)
        .collect();
    assert_eq!(rows.len(), 1, "one waiting: {inbox}");
    rows[0]["id"].as_str().expect("a step").to_string()
}

#[tokio::test]
async fn a_personnel_card_and_a_blood_group_never_reach_the_chain_and_go_with_the_person() {
    let server = ready().await;
    for module in ["employees", "personnel", "ohs"] {
        entitlement::grant(&server.db, server.tenant.as_str(), module, None, None)
            .await
            .expect("granted");
    }
    let owner = server.owner().await;
    let card = call(
        &server,
        &owner,
        "employees.create",
        json!({ "name": "Ada Lovelace" }),
    )
    .await;
    let id = card["id"].as_str().expect("a card").to_string();
    let filled = call(
        &server,
        &owner,
        "personnel.update",
        json!({ "id": id, "version": 0, "workEmail": "ada.work@example.com",
                "birthDay": "1990-10-15", "emergencyName": "Byron Gordon",
                "emergencyRelation": "Father", "emergencyPhone": "0555 123 45 67",
                "notes": "Part time on Fridays" }),
    )
    .await;
    assert_eq!(filled["emergencyName"], "Byron Gordon", "{filled}");
    let schooled = call(
        &server,
        &owner,
        "personnel.add_school",
        json!({ "id": id, "version": filled["version"], "school": "University of London",
                "field": "Mathematics", "year": "2012" }),
    )
    .await;
    assert_eq!(
        schooled["items"][0]["school"], "University of London",
        "{schooled}"
    );

    // The owner, no health reader, may not write the blood group; named, she may.
    let (status, refused) = ask(
        &server,
        &owner,
        "ohs.set_blood_group",
        json!({ "id": id, "version": 0, "bloodGroup": "ab_neg" }),
    )
    .await;
    assert_eq!(status, 403, "{refused}");
    call(
        &server,
        &owner,
        "ohs.add_health_reader",
        json!({ "person": "owner@example.com" }),
    )
    .await;
    let health = call(
        &server,
        &owner,
        "ohs.set_blood_group",
        json!({ "id": id, "version": 0, "bloodGroup": "ab_neg" }),
    )
    .await;
    assert_eq!(health["bloodGroup"], "ab_neg", "{health}");

    let handle = server.db.tenant(&server.tenant).await.expect("a handle");
    let mut response = handle
        .conn()
        .query(
            "SELECT * FROM audit WHERE string::starts_with(action, 'personnel.')
                 OR action = 'ohs.set_blood_group'",
        )
        .await
        .expect("a read");
    let rows: Vec<Value> = response.take(0).expect("rows");
    assert!(rows.len() >= 3, "every write is in the chain: {rows:?}");
    let chain = serde_json::to_string(&rows).expect("text");
    for value in [
        "ada.work@example.com",
        "1990-10-15",
        "Byron Gordon",
        "0555 123 45 67",
        "Part time on Fridays",
        "University of London",
        "Mathematics",
        "ab_neg",
    ] {
        assert!(!chain.contains(value), "the chain holds {value:?}: {chain}");
    }

    // Erased, decided by a manager: every field of the personnel card goes,
    // the school with it; the blood group stays.
    let keeper = server.joins_as("keeper@example.com", Role::Manager).await;
    call(
        &server,
        &owner,
        "erasure.ask",
        // As the staff card's screen asks: its id alone, which the personnel
        // and health cards share, and the staff card is the person.
        json!({ "id": id, "reason": "asked" }),
    )
    .await;
    let step = waiting_step(&server, &keeper, xlarge_platform::erasure::SUBJECT).await;
    call(
        &server,
        &keeper,
        "approvals.decide",
        json!({ "step": step, "decision": "approved" }),
    )
    .await;
    let after = call(&server, &owner, "personnel.of_card", json!({ "id": id })).await;
    for field in [
        "workEmail",
        "birthDay",
        "emergencyName",
        "emergencyPhone",
        "notes",
    ] {
        assert!(after[field].is_null(), "{field} survived: {after}");
    }
    assert_eq!(after["items"][0]["school"], "Erased #1", "{after}");
    // The health file is kept by law 15 years after the person left
    // (decided 2026-10-14): it stays, and asking for it
    // alone is refused.
    let health = call(&server, &owner, "ohs.health_card", json!({ "id": id })).await;
    assert_eq!(health["bloodGroup"], "ab_neg", "{health}");
    let (status, refused) = server
        .post(
            json!({ "surfaceId": "", "action": "erasure.ask",
                    "context": { "id": id, "kind": "ohs_health_card", "reason": "asked" } }),
            Some(&owner),
        )
        .await;
    assert_eq!(
        (status, refused["code"].as_str()),
        (409, Some("erasure.kept_by_law")),
        "{refused}"
    );
}

#[tokio::test]
async fn with_four_eyes_on_a_leaving_waits_for_another_manager() {
    let server = ready().await;
    entitlement::grant(&server.db, server.tenant.as_str(), "employees", None, None)
        .await
        .expect("granted");
    let owner = server.owner().await;
    let mia = server.joins_as("mia@example.com", Role::Manager).await;
    let max = server.joins_as("max@example.com", Role::Manager).await;
    let card = call(
        &server,
        &owner,
        "employees.create",
        json!({ "name": "Ada Lovelace" }),
    )
    .await;
    let id = card["id"].as_str().expect("a card").to_string();
    let (status, refused) = ask(
        &server,
        &mia,
        "employees.set_settings",
        json!({ "version": 0, "leavingNeedsTwo": true }),
    )
    .await;
    assert_eq!(status, 403, "{refused}");
    call(
        &server,
        &owner,
        "employees.set_settings",
        json!({ "version": 0, "leavingNeedsTwo": true }),
    )
    .await;
    let asked = call(
        &server,
        &mia,
        "employees.leave",
        json!({ "id": id, "version": card["version"], "leftAt": "2026-10-13" }),
    )
    .await;
    assert_eq!(asked["waiting"], true, "{asked}");
    let still = call(&server, &owner, "employees.get", json!({ "id": id })).await;
    assert_eq!(still["archived"], false, "{still}");
    let step = waiting_step(&server, &max, "employees.leaving").await;
    let (status, own) = ask(
        &server,
        &mia,
        "approvals.decide",
        json!({ "step": step, "decision": "approved" }),
    )
    .await;
    assert_ne!(status, 200, "the asker decided: {own}");
    call(
        &server,
        &max,
        "approvals.decide",
        json!({ "step": step, "decision": "approved" }),
    )
    .await;
    let left = call(&server, &owner, "employees.get", json!({ "id": id })).await;
    assert_eq!(left["archived"], true, "{left}");
    assert_eq!(left["leftAt"], "2026-10-13", "{left}");
}
