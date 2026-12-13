//! A sales order through the product's own doors (spec 015): held, shipped
//! and printed, or given back. It lived among the laboratory's walks until
//! the laboratory left the server (spec 207 step 2.4).
#![cfg(test)]

use crate::walk_helpers::*;

/// A sales order through the door (spec 015): confirming it holds stock
/// by stock's after-hook, shipping writes a note that prints as a PDF, and
/// cancelling it then is refused by stock's guard; a second order
/// cancelled before shipping gives back what it held.
#[tokio::test]
async fn a_confirmed_order_is_held_for_shipped_and_then_stays() {
    let server = ready().await;
    let owner = server.owner().await;
    let call = |action: &str, context: serde_json::Value| {
        let body = serde_json::json!({ "surfaceId": "", "action": action, "context": context });
        let server = &server;
        let owner = owner.clone();
        async move { server.post(body, Some(&owner)).await }
    };
    let (status, partner) = call(
        "partners.create",
        serde_json::json!({ "name": "Deniz Su", "kind": "customer" }),
    )
    .await;
    assert_eq!(status, 200, "{partner}");
    let (status, made) = call(
        "products.create",
        serde_json::json!({ "sku": "KIT-1", "name": "Calibration kit", "unit": "KG" }),
    )
    .await;
    assert_eq!(status, 200, "{made}");
    let (status, received) = call(
        "stock.receive",
        serde_json::json!({ "sku": "KIT-1", "from": "SUPPLIER", "to": "STOCK", "qty": "5" }),
    )
    .await;
    assert_eq!(status, 200, "{received}");

    let order_of = async |qty: &str| {
        let (status, order) = call(
            "sales.create_order",
            serde_json::json!({ "partner": partner["id"] }),
        )
        .await;
        assert_eq!(status, 200, "{order}");
        let (status, line) = call(
            "sales.add_order_line",
            serde_json::json!({ "id": order["id"], "product": "KIT-1", "qty": qty,
                                "unitPrice": "10", "vatCode": "KDV20" }),
        )
        .await;
        assert_eq!(status, 200, "{line}");
        let (status, confirmed) = call(
            "sales.confirm_order",
            serde_json::json!({ "id": order["id"], "version": order["version"] }),
        )
        .await;
        assert_eq!(status, 200, "{confirmed}");
        confirmed
    };

    let first = order_of("2").await;
    let (status, held) = call(
        "stock.order_delivery",
        serde_json::json!({ "order": first["id"] }),
    )
    .await;
    assert_eq!(status, 200, "{held}");
    assert_eq!(held["lines"][0]["reserved"], "2", "{held}");

    let (status, note) = call(
        "stock.ship_order",
        serde_json::json!({ "order": first["id"] }),
    )
    .await;
    assert_eq!(status, 200, "{note}");
    let pdf = server
        .bytes(
            &format!(
                "/api/v1/export/stock.delivery_sheet?shape=pdf&language=de&about={}",
                note["id"].as_str().expect("a note")
            ),
            &owner,
        )
        .await;
    assert_eq!(&pdf[..5], b"%PDF-", "the delivery note was not printed");

    let (status, _) = call("sales.order", serde_json::json!({ "id": first["id"] })).await;
    assert_eq!(status, 200);
    let (_, now) = call("sales.order", serde_json::json!({ "id": first["id"] })).await;
    let (status, refused) = call(
        "sales.cancel_order",
        serde_json::json!({ "id": first["id"], "version": now["version"] }),
    )
    .await;
    assert_eq!(status, 400, "{refused}");
    assert_eq!(refused["code"], "stock.order_has_shipped", "{refused}");

    let second = order_of("3").await;
    let (status, cancelled) = call(
        "sales.cancel_order",
        serde_json::json!({ "id": second["id"], "version": second["version"] }),
    )
    .await;
    assert_eq!(status, 200, "{cancelled}");
    let (_, back) = call(
        "stock.order_delivery",
        serde_json::json!({ "order": second["id"] }),
    )
    .await;
    assert_eq!(back["lines"][0]["reserved"], "0", "{back}");
}
