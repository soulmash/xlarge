//! A fixed asset and a vehicle walked through the server (spec 114): a
//! laptop of 12,000.00 over 36 months registered, handed over and its month
//! of depreciation run twice; once the outbox has been drained and the posting
//! run has run, 770 holds the month's 333.33 and 257 the same against it,
//! once. A vehicle given the laptop's sibling asset, a driver and two fuel
//! entries, and the lower odometer refused. The plan's cents, retirement,
//! custody's guard and the inspection's bell are the modules' own tests.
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
async fn an_assets_month_of_depreciation_reaches_the_journal_once() {
    let server = ready().await;
    for module in ["assets", "vehicles", "employees", "accounting"] {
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
    let card = card["id"].as_str().expect("a card").to_string();

    let laptop = call(
        &server,
        &owner,
        "assets.create",
        json!({ "code": "DB-001", "name": "Laptop", "category": "computers",
                "acquiredOn": "2025-01-10", "cost": "12000.00", "lifeMonths": 36 }),
    )
    .await;
    let id = laptop["id"].as_str().expect("an id").to_string();
    assert_eq!(laptop["next"]["screen"], "screen:assets.asset");
    assert_eq!(laptop["items"][0]["month"], "2025-02");
    assert_eq!(amount(&laptop["items"][0]["amount"]), "333.33");
    let held = call(
        &server,
        &owner,
        "assets.hand_over",
        json!({ "id": id, "version": laptop["version"], "employee": card, "day": "2025-01-10" }),
    )
    .await;
    assert_eq!(held["holderName"], "Ada Lovelace");

    // The same month asked twice: told to the books once.
    let first = call(
        &server,
        &owner,
        "assets.depreciate",
        json!({ "month": "2025-02" }),
    )
    .await;
    assert_eq!(first["posted"], 1, "{first}");
    let second = call(
        &server,
        &owner,
        "assets.depreciate",
        json!({ "month": "2025-02" }),
    )
    .await;
    assert_eq!(
        (second["posted"].clone(), second["already"].clone()),
        (json!(0), json!(1))
    );
    call(&server, &owner, "events.drain", json!({})).await;
    let ran = call(&server, &owner, "accounting.post", json!({})).await;
    assert!(
        ran["refused"].as_array().is_some_and(Vec::is_empty),
        "{ran}"
    );
    let trial = call(
        &server,
        &owner,
        "accounting.trial_balance",
        json!({ "from": "2025-01-01", "to": "2025-12-31" }),
    )
    .await;
    assert_eq!(balance_of(&trial, "770"), "333.33", "{trial}");
    assert_eq!(balance_of(&trial, "257"), "-333.33", "{trial}");

    // A vehicle that is the company's second asset, its driver, its logbook.
    call(
        &server,
        &owner,
        "assets.create",
        json!({ "code": "TS-001", "name": "Van", "category": "vehicles",
                "acquiredOn": "2025-01-10", "cost": "900000", "lifeMonths": 60 }),
    )
    .await;
    let van = call(
        &server,
        &owner,
        "vehicles.create",
        json!({ "plate": "34 ABC 123", "make": "Fiat", "model": "Doblo", "year": 2022,
                "odometer": 48200, "asset": "ts-001" }),
    )
    .await;
    assert_eq!(van["assetCode"], "TS-001");
    let van_id = van["id"].as_str().expect("a vehicle").to_string();
    let van = call(
        &server,
        &owner,
        "vehicles.set_driver",
        json!({ "id": van_id, "version": van["version"], "employee": card }),
    )
    .await;
    assert_eq!(van["driverName"], "Ada Lovelace");
    // add_log reads the version the form last saw (the vehicles card sends
    // /vehicle/version). Each entry moves that version on.
    let mut version = van["version"].clone();
    for (odometer, litres) in [(48_650, "42.5"), (49_100, "40")] {
        let logged = call(
            &server,
            &owner,
            "vehicles.add_log",
            json!({ "id": van_id, "version": version, "kind": "fuel", "odometer": odometer,
                    "litres": litres, "amount": "1900" }),
        )
        .await;
        version = logged["version"].clone();
    }
    let (status, refused) = ask(
        &server,
        &owner,
        "vehicles.add_log",
        json!({ "id": van_id, "version": version, "kind": "fuel", "odometer": 49_000,
                "litres": "5" }),
    )
    .await;
    assert_eq!(status, 400, "{refused}");
    assert_eq!(refused["code"], "vehicles.odometer_back");
}
