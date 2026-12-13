//! Custom fields, rule tables and approval on any write, through the doors
//! (spec 134).
#![cfg(test)]

use xlarge_platform::identity::Role;

use crate::walk_helpers::{Fixture, ready};

async fn call(
    fixture: &Fixture,
    token: &str,
    action: &str,
    context: serde_json::Value,
) -> serde_json::Value {
    let (status, answer) = fixture
        .post(
            serde_json::json!({ "surfaceId": "", "action": action, "context": context }),
            Some(token),
        )
        .await;
    assert_eq!(status, 200, "{action}: {answer}");
    answer
}

async fn a_partner(fixture: &Fixture, owner: &str, name: &str) -> String {
    call(
        fixture,
        owner,
        "partners.create",
        serde_json::json!({ "name": name }),
    )
    .await["id"]
        .as_str()
        .expect("an id")
        .to_string()
}

/// A partner gains a choice of its own; it is set, found by that word, and
/// shown on the record.
#[tokio::test]
async fn a_partner_gains_a_sector_that_is_set_searched_and_shown() {
    let fixture = ready().await;
    let owner = fixture.owner().await;
    call(
        &fixture,
        &owner,
        "fields.define",
        serde_json::json!({
            "kind": "partner",
            "key": "sector",
            "label": "Sector",
            "type": "choice",
            "choices": "food, textile",
            "searched": true,
        }),
    )
    .await;
    let food = a_partner(&fixture, &owner, "The mill").await;
    let cloth = a_partner(&fixture, &owner, "The loom").await;
    let set = |id: &str, sector: &str| {
        call(
            &fixture,
            &owner,
            "fields.set",
            serde_json::json!({
                "id": format!("partner:{id}"),
                "version": 0,
                "sector": sector,
            }),
        )
    };
    set(&food, "food").await;
    set(&cloth, "textile").await;

    let shown = call(
        &fixture,
        &owner,
        "fields.of",
        serde_json::json!({ "kind": "partner", "id": food }),
    )
    .await;
    assert_eq!(shown["record"]["sector"], "food", "{shown}");
    assert_eq!(shown["rows"][0]["label"], "Sector");

    let found = call(
        &fixture,
        &owner,
        "partners.list",
        serde_json::json!({ "query": "textile" }),
    )
    .await;
    let rows = found["rows"].as_array().expect("rows");
    assert_eq!(rows.len(), 1, "{found}");
    assert_eq!(rows[0]["id"], cloth);
}

/// A table answers who approves a discount by the amount, and a tier reads
/// that answer as its first step.
#[tokio::test]
async fn a_rule_table_names_the_approver_by_amount() {
    let fixture = ready().await;
    let owner = fixture.owner().await;
    let table = call(
        &fixture,
        &owner,
        "rules.add_table",
        serde_json::json!({
            "key": "who_approves",
            "name": "Who approves",
            "inputs": "amount",
        }),
    )
    .await;
    let id = table["id"].as_str().expect("an id");
    for (when, answer) in [
        ("amount between 0 and 499", "manager"),
        ("amount between 500 and 1000000", "owner"),
    ] {
        call(
            &fixture,
            &owner,
            "rules.add_row",
            serde_json::json!({ "id": id, "when": when, "answer": answer }),
        )
        .await;
    }
    let handle = fixture.db.tenant(&fixture.tenant).await.expect("a handle");
    handle
        .conn()
        .query(
            "UPDATE approval_policy SET first_step_from = 'who_approves', version += 1
                 WHERE subject = 'stock.adjustment';
             IF count(SELECT id FROM approval_policy WHERE subject = 'stock.adjustment') = 0 {
                 CREATE approval_policy SET subject = 'stock.adjustment',
                     steps = ['manager'], first_step_from = 'who_approves';
             };",
        )
        .await
        .expect("the tier")
        .check()
        .expect("the tier");
    let _manager = fixture.joins(Role::Manager).await;
    let mut asked = serde_json::Map::new();
    asked.insert("amount".into(), "10".into());
    let small = xlarge_platform::rules::answer(&handle, "who_approves", &asked)
        .await
        .expect("the table");
    assert_eq!(small.as_deref(), Some("manager"), "ten is a manager's");
    asked.insert("amount".into(), "800".into());
    let large = xlarge_platform::rules::answer(&handle, "who_approves", &asked)
        .await
        .expect("the table");
    assert_eq!(
        large.as_deref(),
        Some("owner"),
        "eight hundred is the owner's"
    );
    call(
        &fixture,
        &owner,
        "products.create",
        serde_json::json!({ "sku": "ACID-1", "name": "Sulphuric acid", "unit": "KG" }),
    )
    .await;

    let manager = _manager;
    let needs = async |qty: &str| {
        let asked = call(
            &fixture,
            &manager,
            "stock.ask_to_adjust",
            serde_json::json!({ "sku": "ACID-1", "from": "COUNT", "to": "STOCK", "qty": qty }),
        )
        .await;
        let request = asked["request"].as_str().expect("a request").to_string();
        let roles: Vec<String> = handle
            .conn()
            .query(
                "SELECT VALUE needs_role FROM approval_step
                 WHERE request = type::record('approval_request', $r)",
            )
            .bind(("r", request))
            .await
            .expect("the step")
            .take(0)
            .expect("the step");
        assert_eq!(roles.len(), 1, "{roles:?}");
        roles[0].clone()
    };
    assert_eq!(needs("10").await, "manager");
    assert_eq!(needs("800").await, "owner");
}

async fn a_product(fixture: &Fixture, owner: &str) -> (String, i64) {
    let made = call(
        fixture,
        owner,
        "products.create",
        serde_json::json!({ "sku": "BOX-1", "name": "A box", "unit": "KG" }),
    )
    .await;
    (
        made["id"].as_str().expect("an id").to_string(),
        made["version"].as_i64().expect("a version"),
    )
}

async fn gate_archive(fixture: &Fixture, owner: &str) {
    call(
        fixture,
        owner,
        "approvals.add_policy",
        serde_json::json!({
            "subject": "action:products.archive",
            "firstStep": "manager",
        }),
    )
    .await;
}

/// Archiving waits for a second person; the person who asked cannot say yes;
/// once it is approved, the product is archived.
#[tokio::test]
async fn archiving_waits_and_the_asker_cannot_approve_it() {
    let fixture = ready().await;
    let owner = fixture.owner().await;
    let manager = fixture.joins(Role::Manager).await;
    gate_archive(&fixture, &owner).await;
    let (id, version) = a_product(&fixture, &owner).await;

    let waiting = call(
        &fixture,
        &owner,
        "products.archive",
        serde_json::json!({ "id": id, "version": version }),
    )
    .await;
    assert_eq!(waiting["waiting"], true, "{waiting}");
    let still = call(
        &fixture,
        &owner,
        "products.get",
        serde_json::json!({ "id": id }),
    )
    .await;
    assert_eq!(still["archived"], false, "{still}");

    let inbox = call(&fixture, &manager, "approvals.inbox", serde_json::json!({})).await;
    let step = inbox["rows"][0]["id"].as_str().expect("a step");
    let (status, refused) = fixture
        .post(
            serde_json::json!({ "surfaceId": "", "action": "approvals.decide",
                                "context": { "step": step, "decision": "approved" } }),
            Some(&owner),
        )
        .await;
    assert_ne!(status, 200, "{refused}");
    assert_eq!(refused["code"], "approvals.asker_cannot_decide");

    let decided = call(
        &fixture,
        &manager,
        "approvals.decide",
        serde_json::json!({ "step": step, "decision": "approved" }),
    )
    .await;
    assert_eq!(decided["outcome"], "approved", "{decided}");
    assert_eq!(decided["ran"], "done", "{decided}");
    let away = call(
        &fixture,
        &owner,
        "products.get",
        serde_json::json!({ "id": id }),
    )
    .await;
    assert_eq!(away["archived"], true, "{away}");
}

/// Two people saying the last yes at once archive the product once.
#[tokio::test]
async fn two_approvals_at_once_archive_it_once() {
    let fixture = ready().await;
    let owner = fixture.owner().await;
    let one = fixture.joins_as("one@example.com", Role::Manager).await;
    let two = fixture.joins_as("two@example.com", Role::Manager).await;
    gate_archive(&fixture, &owner).await;
    let (id, version) = a_product(&fixture, &owner).await;
    call(
        &fixture,
        &owner,
        "products.archive",
        serde_json::json!({ "id": id, "version": version }),
    )
    .await;
    let inbox = call(&fixture, &one, "approvals.inbox", serde_json::json!({})).await;
    let step = inbox["rows"][0]["id"].as_str().expect("a step").to_string();
    let decide = |token: String| {
        let fixture = &fixture;
        let step = step.clone();
        async move {
            fixture
                .post(
                    serde_json::json!({ "surfaceId": "", "action": "approvals.decide",
                                        "context": { "step": step, "decision": "approved" } }),
                    Some(&token),
                )
                .await
        }
    };
    let (first, second) = tokio::join!(decide(one), decide(two));
    let won = [first, second]
        .into_iter()
        .filter(|(status, answer)| *status == 200 && answer["ran"] == "done")
        .count();
    assert_eq!(won, 1, "one of the two yeses runs the archive");
    let away = call(
        &fixture,
        &owner,
        "products.get",
        serde_json::json!({ "id": id }),
    )
    .await;
    assert_eq!(away["archived"], true, "{away}");
}

/// A personal field goes when the partner is erased; one that is not stays.
#[tokio::test]
async fn a_personal_field_is_erased_with_its_partner() {
    let fixture = ready().await;
    let owner = fixture.owner().await;
    let manager = fixture.joins(Role::Manager).await;
    call(
        &fixture,
        &owner,
        "fields.define",
        serde_json::json!({
            "kind": "partner", "key": "nickname", "label": "Nickname",
            "type": "text", "personal": true,
        }),
    )
    .await;
    call(
        &fixture,
        &owner,
        "fields.define",
        serde_json::json!({
            "kind": "partner", "key": "note", "label": "Note", "type": "text",
        }),
    )
    .await;
    let id = a_partner(&fixture, &owner, "Ayse Yilmaz").await;
    call(
        &fixture,
        &owner,
        "fields.set",
        serde_json::json!({
            "id": format!("partner:{id}"),
            "version": 0,
            "nickname": "Ayse",
            "note": "pays on time",
        }),
    )
    .await;
    call(
        &fixture,
        &owner,
        "erasure.ask",
        serde_json::json!({ "id": id, "reason": "asked" }),
    )
    .await;
    let inbox = call(&fixture, &manager, "approvals.inbox", serde_json::json!({})).await;
    let step = inbox["rows"][0]["id"].as_str().expect("a step");
    call(
        &fixture,
        &manager,
        "approvals.decide",
        serde_json::json!({ "step": step, "decision": "approved" }),
    )
    .await;
    let shown = call(
        &fixture,
        &owner,
        "fields.of",
        serde_json::json!({ "kind": "partner", "id": id }),
    )
    .await;
    assert!(shown["record"]["nickname"].is_null(), "{shown}");
    assert_eq!(shown["record"]["note"], "pays on time", "{shown}");
}
