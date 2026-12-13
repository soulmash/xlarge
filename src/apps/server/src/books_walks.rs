//! What stock is worth, in the books (spec 079), through the product's own
//! doors and every module at once: goods received on two purchase orders at
//! two prices and some of them delivered to a customer; once the outbox has
//! been drained and the night's posting has run, stock's value on the balance
//! sheet (153) is the valuation's total on the same day, and the income
//! statement carries the cost of what was sold (621).
#![cfg(test)]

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

/// An amount as written, without the zeros after its point: `1680.00` and
/// `1680` are one amount.
fn amount(value: &serde_json::Value) -> String {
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

/// The amount on a statement's row for an account.
fn row_of(statement: &serde_json::Value, code: &str) -> Option<String> {
    statement["rows"]
        .as_array()
        .expect("rows")
        .iter()
        .find(|row| row["code"] == code)
        .map(|row| amount(&row["amount"]))
}

#[tokio::test]
async fn stock_on_the_balance_sheet_is_the_valuation_and_its_cost_reaches_the_income_statement() {
    let fixture = ready().await;
    let owner = fixture.owner().await;
    // An order is approved as it is sent: approval has its own tests.
    fixture
        .db
        .tenant(&fixture.tenant)
        .await
        .expect("a handle")
        .conn()
        .query("DELETE approval_policy WHERE subject = 'purchase.order'")
        .await
        .and_then(|response| response.check())
        .expect("the tier put away");

    call(
        &fixture,
        &owner,
        "products.create",
        serde_json::json!({ "sku": "PAPER", "name": "Filter paper", "unit": "KG" }),
    )
    .await;
    let supplier = call(
        &fixture,
        &owner,
        "partners.create",
        serde_json::json!({ "name": "Reagent Co", "kind": "supplier" }),
    )
    .await["id"]
        .clone();
    let customer = call(
        &fixture,
        &owner,
        "partners.create",
        serde_json::json!({ "name": "Deniz Su", "kind": "customer" }),
    )
    .await["id"]
        .clone();

    // Ten kilograms at 100 and ten at 140: 120 a kilogram on average.
    for price in ["100", "140"] {
        let order = call(
            &fixture,
            &owner,
            "purchase.create_order",
            serde_json::json!({ "partner": supplier }),
        )
        .await;
        let line = call(
            &fixture,
            &owner,
            "purchase.add_line",
            serde_json::json!({ "id": order["id"], "product": "PAPER", "qty": "10",
                                "unitPrice": price, "vatCode": "KDV20A" }),
        )
        .await;
        let now = call(
            &fixture,
            &owner,
            "purchase.order",
            serde_json::json!({ "id": order["id"] }),
        )
        .await;
        call(
            &fixture,
            &owner,
            "purchase.submit",
            serde_json::json!({ "id": order["id"], "version": now["version"] }),
        )
        .await;
        call(
            &fixture,
            &owner,
            "purchase.receive",
            serde_json::json!({ "id": line["id"], "qty": "10", "place": "STOCK" }),
        )
        .await;
    }

    // Six delivered to the customer: 720 at the average.
    let order = call(
        &fixture,
        &owner,
        "sales.create_order",
        serde_json::json!({ "partner": customer }),
    )
    .await;
    call(
        &fixture,
        &owner,
        "sales.add_order_line",
        serde_json::json!({ "id": order["row"]["id"].as_str().or(order["id"].as_str()),
                            "product": "PAPER", "qty": "6", "unitPrice": "300",
                            "vatCode": "KDV20" }),
    )
    .await;
    let id = order["row"]["id"]
        .as_str()
        .or(order["id"].as_str())
        .expect("the order's id")
        .to_string();
    let now = call(
        &fixture,
        &owner,
        "sales.order",
        serde_json::json!({ "id": id }),
    )
    .await;
    let version = now["row"]["version"].clone();
    let version = if version.is_null() {
        now["version"].clone()
    } else {
        version
    };
    call(
        &fixture,
        &owner,
        "sales.confirm_order",
        serde_json::json!({ "id": id, "version": version }),
    )
    .await;
    call(
        &fixture,
        &owner,
        "stock.ship_order",
        serde_json::json!({ "order": id }),
    )
    .await;

    // What the goods told the books reaches the ledger.
    call(&fixture, &owner, "events.drain", serde_json::json!({})).await;
    let ran = call(&fixture, &owner, "accounting.post", serde_json::json!({})).await;
    assert!(
        ran["refused"].as_array().is_some_and(Vec::is_empty),
        "{ran}"
    );

    let sheet = call(
        &fixture,
        &owner,
        "accounting.balance_sheet",
        serde_json::json!({}),
    )
    .await;
    let worth = call(&fixture, &owner, "stock.value_total", serde_json::json!({})).await;
    assert_eq!(amount(&worth["value"]), "1680");
    assert_eq!(
        row_of(&sheet, "153"),
        Some(amount(&worth["value"])),
        "the balance sheet's stock is the valuation's total: {sheet}"
    );
    let statement = call(
        &fixture,
        &owner,
        "accounting.income_statement",
        serde_json::json!({}),
    )
    .await;
    assert_eq!(
        row_of(&statement, "621"),
        Some("720".to_string()),
        "{statement}"
    );
}
