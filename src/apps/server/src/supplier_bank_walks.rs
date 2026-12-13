//! The account a supplier is paid into.
//!
//! A supplier's bank account is where the company's money goes when it pays
//! that supplier. Adding one or putting one away is a money change: it is in
//! the partners module's `[gates] money` (an agent only proposes it and no
//! script is granted it), it waits for a manager's yes under the tier the
//! workspace starts with, and it is in the supplier's own history.
#![cfg(test)]

use serde_json::{Value, json};
use xlarge_platform::identity::Role;

use crate::gate_walks::call;
use crate::walk_helpers::*;

const IBAN: &str = "DE89370400440532013000";

/// The step of a request nobody has decided yet.
async fn open_step(fixture: &Fixture, request: &str) -> String {
    let handle = fixture.db.tenant(&fixture.tenant).await.expect("a handle");
    let steps: Vec<String> = handle
        .conn()
        .query(
            "SELECT VALUE record::id(id) FROM approval_step
             WHERE request = type::record('approval_request', $r) AND decision = NONE",
        )
        .bind(("r", request.to_string()))
        .await
        .expect("steps")
        .take(0)
        .expect("steps");
    steps.into_iter().next().expect("a step waiting")
}

/// Say yes to what `asked` is waiting on, as `decider`.
pub(crate) async fn approve(fixture: &Fixture, decider: &str, asked: &Value) {
    let request = asked["request"].as_str().expect("a request");
    let step = open_step(fixture, request).await;
    let decided = call(
        fixture,
        decider,
        "approvals.decide",
        json!({ "step": step, "decision": "approved" }),
    )
    .await;
    assert_eq!(decided["ran"], "done", "{decided}");
}

async fn banks(fixture: &Fixture, token: &str, partner: &Value) -> Vec<Value> {
    let found = call(
        fixture,
        token,
        "partners.banks",
        json!({ "id": partner["id"] }),
    )
    .await;
    found["rows"].as_array().cloned().unwrap_or_default()
}

/// **An operator's supplier account waits for a manager's yes**, and so does
/// putting it away; the asker cannot say yes to their own. Both, and what
/// each changed, are in the supplier's history.
#[tokio::test]
async fn a_supplier_bank_account_waits_for_a_managers_yes_and_is_in_its_history() {
    let fixture = ready().await;
    let operator = fixture.joins(Role::Operator).await;
    let manager = fixture.joins(Role::Manager).await;
    let supplier = call(
        &fixture,
        &operator,
        "partners.create",
        json!({ "name": "Ege Kimya", "kind": "supplier" }),
    )
    .await;

    let asked = call(
        &fixture,
        &operator,
        "partners.add_bank",
        json!({ "partner": supplier["id"], "iban": IBAN }),
    )
    .await;
    assert_eq!(asked["waiting"], true, "{asked}");
    assert!(
        banks(&fixture, &manager, &supplier).await.is_empty(),
        "no account before the yes"
    );
    let step = open_step(&fixture, asked["request"].as_str().expect("a request")).await;
    let (status, refused) = fixture
        .post(
            json!({ "surfaceId": "", "action": "approvals.decide",
                    "context": { "step": step, "decision": "approved" } }),
            Some(&operator),
        )
        .await;
    assert_ne!(status, 200, "the asker said yes to their own: {refused}");
    approve(&fixture, &manager, &asked).await;
    let rows = banks(&fixture, &manager, &supplier).await;
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert_eq!(rows[0]["iban"], IBAN);

    let asked = call(
        &fixture,
        &operator,
        "partners.archive_bank",
        json!({ "id": rows[0]["id"], "version": rows[0]["version"] }),
    )
    .await;
    assert_eq!(asked["waiting"], true, "{asked}");
    assert_eq!(
        banks(&fixture, &manager, &supplier).await.len(),
        1,
        "kept until the yes"
    );
    approve(&fixture, &manager, &asked).await;
    assert!(
        banks(&fixture, &manager, &supplier).await.is_empty(),
        "put away"
    );

    let history = call(
        &fixture,
        &operator,
        "audit.history",
        json!({ "kind": "partner", "id": supplier["id"] }),
    )
    .await;
    let rows = history["rows"].as_array().cloned().unwrap_or_default();
    // The write the manager's yes ran, as the manager.
    let ran = |action: &str| {
        rows.iter()
            .find(|row| row["action"] == action && row["actor"] == "manager@example.com")
            .cloned()
            .unwrap_or_else(|| panic!("{action} is not in the supplier's history: {history}"))
    };
    ran("partners.add_bank");
    let archived = ran("partners.archive_bank");
    // What was put away is in the before-image: the account's number did not
    // change, only that it is put away.
    assert_eq!(archived["changed"], json!(["archived"]), "{archived}");
}

/// **The money gate**: both writes are `Gate::Money`, and no script is
/// granted either.
#[test]
fn a_supplier_bank_account_is_behind_the_money_gate() {
    let registry = crate::modules::registry().expect("the build's registry");
    for name in ["partners.add_bank", "partners.archive_bank"] {
        assert_eq!(
            registry.gate(name),
            xlarge_platform::registry::Gate::Money,
            "{name}"
        );
        assert!(!registry.get(name).expect(name).script_safe, "{name}");
    }
}
