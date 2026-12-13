//! Joining two partners never makes the other's bank account a payee of the
//! kept one unseen, and the chain keeps the join on the kept partner.
//!
//! Where both partners hold a live account, the kept one speaks, as it does for
//! every other field: the other's accounts stay on the archived partner, and
//! the answer names them. Where the kept one has none, the other's move to it,
//! named too. Either way the kept partner's history holds the join.
#![cfg(test)]

use crate::gate_walks::call;
use crate::supplier_bank_walks::approve;
use crate::walk_helpers::*;

/// The older partner's account, the one already paid.
const KEPT: &str = "TR330006100519786457841326";
/// The newer duplicate's account. It sorts before the kept one's.
const OTHER: &str = "DE89370400440532013000";

async fn supplier(fixture: &Fixture, token: &str, name: &str) -> serde_json::Value {
    call(
        fixture,
        token,
        "partners.create",
        serde_json::json!({ "name": name, "kind": "supplier" }),
    )
    .await
}

/// The account, added by an operator; it waits for a manager's yes, since
/// a new payee account is a money change; the owner gives it.
async fn account(
    fixture: &Fixture,
    operator: &str,
    owner: &str,
    partner: &serde_json::Value,
    iban: &str,
) -> serde_json::Value {
    let asked = call(
        fixture,
        operator,
        "partners.add_bank",
        serde_json::json!({ "partner": partner["id"], "iban": iban }),
    )
    .await;
    approve(fixture, owner, &asked).await;
    let banks = call(
        fixture,
        owner,
        "partners.banks",
        serde_json::json!({ "id": partner["id"] }),
    )
    .await;
    banks["rows"]
        .as_array()
        .unwrap_or_else(|| panic!("{banks}"))
        .iter()
        .find(|row| row["iban"].as_str().unwrap_or_default().replace(' ', "") == iban)
        .cloned()
        .unwrap_or_else(|| panic!("{iban} is not on the partner: {banks}"))
}

async fn live_ibans(fixture: &Fixture, token: &str, partner: &serde_json::Value) -> Vec<String> {
    let banks = call(
        fixture,
        token,
        "partners.banks",
        serde_json::json!({ "id": partner["id"] }),
    )
    .await;
    banks["rows"]
        .as_array()
        .unwrap_or_else(|| panic!("{banks}"))
        .iter()
        .map(|row| row["iban"].as_str().unwrap_or_default().replace(' ', ""))
        .collect()
}

async fn merges_on(fixture: &Fixture, token: &str, partner: &serde_json::Value) -> usize {
    let history = call(
        fixture,
        token,
        "audit.history",
        serde_json::json!({ "kind": "partner", "id": partner["id"] }),
    )
    .await;
    history["rows"]
        .as_array()
        .unwrap_or_else(|| panic!("{history}"))
        .iter()
        .filter(|row| row["action"] == "partners.merge")
        .count()
}

/// Both hold a live account; the newer one is named first. The kept
/// partner's account stays the only one paid, the other's stays behind on
/// the archived partner and the answer names it, and the join is in the kept
/// partner's history.
#[tokio::test]
async fn a_merge_leaves_the_other_account_behind_and_says_so() {
    let fixture = ready().await;
    let owner = fixture.owner().await;
    let operator = fixture.joins(Role::Operator).await;
    let older = supplier(&fixture, &operator, "Acme Kimya").await;
    account(&fixture, &operator, &owner, &older, KEPT).await;
    let newer = supplier(&fixture, &operator, "ACME KIMYA").await;
    let theirs = account(&fixture, &operator, &owner, &newer, OTHER).await;

    let merged = call(
        &fixture,
        &operator,
        "partners.merge",
        serde_json::json!({ "id": newer["id"], "other": older["id"] }),
    )
    .await;
    assert_eq!(merged["kept"], older["id"], "{merged}");
    assert_eq!(
        live_ibans(&fixture, &owner, &older).await,
        vec![KEPT.to_string()],
        "the other partner's account became a payee of the kept one"
    );
    assert_eq!(
        merged["banksLeft"],
        serde_json::json!([theirs["id"]]),
        "{merged}"
    );
    assert_eq!(merged["banksMoved"], serde_json::json!([]), "{merged}");
    assert_eq!(
        merges_on(&fixture, &owner, &older).await,
        1,
        "the join is not in the kept partner's history"
    );
    assert_eq!(merges_on(&fixture, &owner, &newer).await, 0);
}

/// The kept partner has no account: the other's moves to it, as an empty
/// field is filled, and the answer and the kept partner's history say so.
#[tokio::test]
async fn a_merge_fills_an_empty_kept_partner_and_says_so() {
    let fixture = ready().await;
    let owner = fixture.owner().await;
    let operator = fixture.joins(Role::Operator).await;
    let older = supplier(&fixture, &owner, "Beta Lojistik").await;
    let newer = supplier(&fixture, &owner, "BETA LOJISTIK").await;
    let theirs = account(&fixture, &operator, &owner, &newer, OTHER).await;

    let merged = call(
        &fixture,
        &owner,
        "partners.merge",
        serde_json::json!({ "id": newer["id"], "other": older["id"] }),
    )
    .await;
    assert_eq!(merged["kept"], older["id"], "{merged}");
    assert_eq!(
        live_ibans(&fixture, &owner, &older).await,
        vec![OTHER.to_string()]
    );
    assert_eq!(
        merged["banksMoved"],
        serde_json::json!([theirs["id"]]),
        "{merged}"
    );
    assert_eq!(merged["banksLeft"], serde_json::json!([]), "{merged}");
    assert_eq!(merges_on(&fixture, &owner, &older).await, 1);
}
