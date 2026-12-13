//! One month walked through the server (spec 111): an event, a job due, a
//! service job, a project's deadline and a calibration due, each from its own
//! module and each opening its own screen; a person narrowed away from
//! service sees no service job, and is told of nothing missing for it.
#![cfg(test)]

use serde_json::{Value, json};
use xlarge_platform::entitlement;
use xlarge_platform::identity::Role;

use crate::walk_helpers::{Fixture, ready};

async fn call(fixture: &Fixture, token: &str, action: &str, context: Value) -> Value {
    let (status, answer) = fixture
        .post(
            json!({ "surfaceId": "", "action": action, "context": context }),
            Some(token),
        )
        .await;
    assert_eq!(status, 200, "{action}: {answer}");
    answer
}

#[tokio::test]
async fn a_month_shows_every_module_s_dates_and_only_what_the_person_may_read() {
    let server = ready().await;
    for module in [
        "service",
        "project",
        "work_orders",
        "company_events",
        "teams",
        "calibration",
        "equipment",
    ] {
        entitlement::grant(&server.db, server.tenant.as_str(), module, None, None)
            .await
            .expect("granted");
    }
    let owner = server.owner().await;
    // A month two months on: in the future for everything planned, and a
    // calibration done yesterday falls due in it.
    let ahead = chrono::Utc::now().date_naive() + chrono::Days::new(62);
    let month_of = ahead.format("%Y-%m").to_string();
    let yesterday = (chrono::Utc::now().date_naive() - chrono::Days::new(1)).to_string();
    let in_the_month = |day: u32| format!("{month_of}-{day:02}");

    call(
        &server,
        &owner,
        "company_events.create",
        json!({ "title": "Spring briefing", "startsAt": format!("{}T09:30", in_the_month(4)) }),
    )
    .await;
    call(
        &server,
        &owner,
        "work_orders.create",
        json!({ "title": "Inspect the hoods", "kind": "inspection", "dueOn": in_the_month(10) }),
    )
    .await;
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
    call(
        &server,
        &owner,
        "service.plan",
        json!({ "partner": partner, "plannedAt": format!("{}T14:00", in_the_month(12)),
                "description": "Boiler service" }),
    )
    .await;
    call(
        &server,
        &owner,
        "project.create",
        json!({ "name": "New lab wing", "deadline": in_the_month(20) }),
    )
    .await;
    call(
        &server,
        &owner,
        "equipment.create",
        json!({ "code": "PH-CAL", "name": "pH meter" }),
    )
    .await;
    call(
        &server,
        &owner,
        "calibration.enrol",
        json!({ "equipment": "PH-CAL", "intervalDays": 365 }),
    )
    .await;
    call(
        &server,
        &owner,
        "calibration.record",
        json!({ "equipment": "PH-CAL", "calibratedOn": yesterday,
                "dueOn": in_the_month(25), "outcome": "pass" }),
    )
    .await;

    let month = call(
        &server,
        &owner,
        "calendar.month",
        json!({ "month": month_of }),
    )
    .await;
    assert_eq!(month["missing"], json!([]), "{month}");
    let on_it: Vec<(String, String, String)> = month["items"]
        .as_array()
        .expect("items")
        .iter()
        .map(|item| {
            (
                item["day"].as_str().expect("a day").to_string(),
                item["module"].as_str().expect("a module").to_string(),
                item["screen"].as_str().expect("a screen").to_string(),
            )
        })
        .collect();
    let expected = [
        (
            in_the_month(4),
            "company_events",
            "screen:company_events.event",
        ),
        (in_the_month(10), "work_orders", "screen:work_orders.order"),
        (in_the_month(12), "service", "screen:service.job"),
        (in_the_month(20), "project", "screen:project.project"),
        (in_the_month(25), "calibration", "screen:equipment.item"),
    ];
    assert_eq!(
        on_it,
        expected
            .iter()
            .map(|(day, module, screen)| (day.clone(), module.to_string(), screen.to_string()))
            .collect::<Vec<_>>()
    );
    // Each opens its own screen about its id.
    for item in month["items"].as_array().expect("items") {
        let screen = item["screen"].as_str().expect("a screen");
        let (status, opened) = server
            .post(
                json!({ "surfaceId": "", "action": screen, "context": { "id": item["id"] } }),
                Some(&owner),
            )
            .await;
        assert_eq!(status, 200, "{screen}: {opened}");
    }

    // An operator narrowed to the work orders sees the jobs, and no service
    // job; nothing is said to be missing for what they may not read.
    let operator = server
        .joins_as("operator@example.com", Role::Operator)
        .await;
    call(
        &server,
        &owner,
        "identity.set_modules",
        json!({ "email": "operator@example.com", "modules": ["work_orders"] }),
    )
    .await;
    let theirs = call(
        &server,
        &operator,
        "calendar.month",
        json!({ "month": month_of }),
    )
    .await;
    let modules: Vec<&str> = theirs["items"]
        .as_array()
        .expect("items")
        .iter()
        .map(|item| item["module"].as_str().expect("a module"))
        .collect();
    assert_eq!(modules, ["work_orders"], "{theirs}");
    assert_eq!(theirs["missing"], json!([]));
    assert_eq!(theirs["month"].as_str(), Some(month_of.as_str()));
}
