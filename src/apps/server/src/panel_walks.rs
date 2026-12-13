//! `screen.open` for several panels and for a written guide (spec 150, C and D).
//! Three panels are one customer. The orders open is that customer's confirmed
//! orders. A fourth screen is named and not opened. A second open in the same
//! ask is refused. A guide the person cannot submit is refused before step one.

#![cfg(test)]

use xlarge_platform::agents::open;
use xlarge_platform::agents::provider::{Asked, Line, Reply, Scripted};
use xlarge_platform::agents::turn::{self, Outcome};
use xlarge_platform::context::Ctx;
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

fn opens(input: serde_json::Value) -> Vec<Line> {
    vec![
        Box::new(move |_: &Asked| Reply::calling("screen.open", input.clone())),
        Box::new(|_: &Asked| Reply::saying("Done.")),
    ]
}

fn told_lines(provider: &Scripted) -> Vec<serde_json::Value> {
    let mut told = Vec::new();
    for text in provider.sent() {
        let asked: serde_json::Value = serde_json::from_str(&text).expect("the ask is JSON");
        for said in asked["said"].as_array().into_iter().flatten() {
            if said["from"] == "tool" {
                told.push(said["told"].clone());
            }
        }
    }
    told
}

fn id_of(value: &serde_json::Value) -> String {
    value["row"]["id"]
        .as_str()
        .or(value["id"].as_str())
        .expect("an id")
        .to_string()
}

fn version_of(value: &serde_json::Value) -> serde_json::Value {
    let version = value["row"]["version"].clone();
    if version.is_null() {
        value["version"].clone()
    } else {
        version
    }
}

/// A confirmed order needs a line. The draft is left unconfirmed.
async fn order_for(
    fixture: &Fixture,
    token: &str,
    partner: &str,
    confirm: bool,
) -> serde_json::Value {
    let order = call(
        fixture,
        token,
        "sales.create_order",
        serde_json::json!({ "partner": partner }),
    )
    .await;
    let id = id_of(&order);
    call(
        fixture,
        token,
        "sales.add_order_line",
        serde_json::json!({
            "id": id,
            "product": "PANEL150",
            "qty": "1",
            "unitPrice": "10",
            "vatCode": "KDV20"
        }),
    )
    .await;
    if !confirm {
        return call(
            fixture,
            token,
            "sales.order",
            serde_json::json!({ "id": id }),
        )
        .await;
    }
    let now = call(
        fixture,
        token,
        "sales.order",
        serde_json::json!({ "id": id }),
    )
    .await;
    call(
        fixture,
        token,
        "sales.confirm_order",
        serde_json::json!({ "id": id_of(&now), "version": version_of(&now) }),
    )
    .await
}

fn states(rows: &serde_json::Value) -> Vec<String> {
    rows["rows"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|row| row["state"].as_str().map(str::to_string))
        .collect()
}

fn partner_names(rows: &serde_json::Value) -> Vec<String> {
    rows["rows"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|row| row["partnerName"].as_str().map(str::to_string))
        .collect()
}

/// The guide file loads, and a highlight that is not a component does not.
#[test]
fn invoice_first_loads_and_a_bad_highlight_does_not() {
    let mut registry = crate::modules::registry().expect("a registry");
    let guide = registry.guide("invoice.first").expect("invoice.first");
    assert_eq!(guide.steps.len(), 5);
    let highlights: Vec<&str> = guide
        .steps
        .iter()
        .map(|step| step.highlight.as_str())
        .collect();
    assert_eq!(
        highlights,
        ["new", "partner", "add_line", "unit_price", "issue"]
    );
    assert_eq!(guide.steps[0].dialog.as_deref(), Some("new"));
    assert!(guide.steps[4].needs_draft);
    let bad = xlarge_platform::agents::guide::Guide {
        id: "invoice.bad".into(),
        title: "invoice.guide.first".into(),
        steps: vec![xlarge_platform::agents::guide::Step {
            screen: "invoice.invoices".into(),
            dialog: None,
            highlight: "not-on-the-screen".into(),
            sentence: "invoice.guide.first.1".into(),
            needs_draft: false,
        }],
    };
    let err = registry
        .declare_guides(vec![bad])
        .expect_err("a highlight that is not on the screen");
    assert_eq!(err.code, "guide.invalid");
}

/// Three panels are one customer, and the orders are the confirmed ones.
/// A fourth is refused. A second open in the same ask is refused. Three
/// already open refuse another. A posted partner id, with no token, does not
/// filter.
#[tokio::test]
async fn three_panels_keep_the_confirmed_orders_and_a_fourth_stays_out() {
    let fixture = ready().await;
    let owner = fixture.owner().await;
    call(
        &fixture,
        &owner,
        "agents.set_model",
        serde_json::json!({ "place": "local", "endpoint": "in-the-building", "model": "qwen" }),
    )
    .await;
    call(
        &fixture,
        &owner,
        "agents.lend",
        serde_json::json!({ "rights": "agents.reading" }),
    )
    .await;
    let customer = call(
        &fixture,
        &owner,
        "partners.create",
        serde_json::json!({ "name": "Panel Quillworth", "kind": "customer" }),
    )
    .await;
    let customer_id = id_of(&customer);
    let other = call(
        &fixture,
        &owner,
        "partners.create",
        serde_json::json!({ "name": "Other Quillworth", "kind": "customer" }),
    )
    .await;
    let other_id = id_of(&other);
    call(
        &fixture,
        &owner,
        "products.create",
        serde_json::json!({ "sku": "PANEL150", "name": "Panel kit", "unit": "KG" }),
    )
    .await;
    call(
        &fixture,
        &owner,
        "stock.receive",
        serde_json::json!({ "sku": "PANEL150", "from": "SUPPLIER", "to": "STOCK", "qty": "5" }),
    )
    .await;
    order_for(&fixture, &owner, &customer_id, false).await;
    order_for(&fixture, &owner, &customer_id, true).await;
    order_for(&fixture, &owner, &other_id, true).await;

    let registry = crate::modules::registry().expect("a registry");
    let owner_ctx = Ctx::open(&fixture.db, &fixture.files, "acme", &owner)
        .await
        .expect("the owner");
    open::note_panels(owner_ctx.actor(), 0);

    let three = Scripted::answering(opens(serde_json::json!({
        "screens": [
            { "surface": "partners.partner", "about": "@n1" },
            { "surface": "invoice.invoices", "about": "@n1" },
            { "surface": "sales.orders", "about": "@n1" }
        ]
    })));
    let opened = turn::ask(
        &registry,
        &owner_ctx,
        &three,
        "open the card, the invoices and the open orders of Panel Quillworth",
        "agents.reading",
    )
    .await
    .expect("three panels");
    assert!(matches!(opened.steps[0].outcome, Outcome::Done { .. }));
    assert!(opened.steps[0].open.is_none());
    assert_eq!(opened.steps[0].panels.len(), 3);
    assert_eq!(
        told_lines(&three),
        vec![serde_json::json!({
            "opened": ["partners.partner", "invoice.invoices", "sales.orders"],
            "about": "@n1"
        })]
    );
    let card = &opened.steps[0].panels[0];
    assert_eq!(card.screen, "screen:partners.partner");
    assert_eq!(card.context["id"], customer_id);
    assert_eq!(card.name.as_deref(), Some("Panel Quillworth"));
    let invoices = &opened.steps[0].panels[1];
    assert!(invoices.context["open"].as_str().is_some());
    let orders = &opened.steps[0].panels[2];
    let token = orders.context["open"].as_str().expect("the orders token");
    let filtered = call(
        &fixture,
        &owner,
        "sales.orders",
        serde_json::json!({ "open": token, "limit": 50 }),
    )
    .await;
    let names = partner_names(&filtered);
    assert!(!names.is_empty());
    assert!(names.iter().all(|name| name == "Panel Quillworth"));
    assert!(states(&filtered).iter().all(|state| state == "confirmed"));
    let posted = call(
        &fixture,
        &owner,
        "sales.orders",
        serde_json::json!({ "partner": customer_id, "limit": 50 }),
    )
    .await;
    let posted_names = partner_names(&posted);
    assert!(
        posted_names.iter().any(|name| name == "Other Quillworth"),
        "a posted partner id filtered the list: {posted_names:?}"
    );
    assert!(
        states(&posted).iter().any(|state| state == "draft"),
        "a posted partner id kept only confirmed orders"
    );
    let wire = three.sent().join("\n");
    assert!(!wire.contains("Panel Quillworth"), "{wire}");
    assert!(!wire.contains(&customer_id), "{wire}");

    let fourth = Scripted::answering(opens(serde_json::json!({
        "screens": [
            { "surface": "partners.partner", "about": "@n1" },
            { "surface": "invoice.invoices", "about": "@n1" },
            { "surface": "sales.orders", "about": "@n1" },
            { "surface": "sales.quotes", "about": "@n1" }
        ]
    })));
    let kept = turn::ask(
        &registry,
        &owner_ctx,
        &fourth,
        "open the card, the invoices, the open orders and the quotes of Panel Quillworth",
        "agents.reading",
    )
    .await
    .expect("the fourth was refused");
    assert!(matches!(kept.steps[0].outcome, Outcome::Done { .. }));
    assert_eq!(kept.steps[0].panels.len(), 3);
    assert_eq!(
        told_lines(&fourth),
        vec![serde_json::json!({
            "opened": ["partners.partner", "invoice.invoices", "sales.orders"],
            "about": "@n1",
            "refused": ["sales.quotes"]
        })]
    );

    let again = serde_json::json!({
        "screens": [
            { "surface": "invoice.invoices" },
            { "surface": "sales.orders" },
            { "surface": "sales.quotes" }
        ]
    });
    let twice = Scripted::answering(vec![
        Box::new({
            let again = again.clone();
            move |_: &Asked| Reply::calling("screen.open", again.clone())
        }),
        Box::new(move |_: &Asked| Reply::calling("screen.open", again.clone())),
        Box::new(|_: &Asked| Reply::saying("Done.")),
    ]);
    let second = turn::ask(
        &registry,
        &owner_ctx,
        &twice,
        "open the invoices, the orders and the quotes",
        "agents.reading",
    )
    .await
    .expect("the second open was refused");
    assert_eq!(second.steps.len(), 2);
    assert_eq!(second.steps[0].panels.len(), 3);
    assert!(matches!(second.steps[1].outcome, Outcome::Refused { .. }));
    assert!(second.steps[1].panels.is_empty());
    let twice_told = told_lines(&twice);
    // Each later ask repeats the earlier told lines, so the refusal is the last.
    assert!(
        twice_told
            .last()
            .is_some_and(|told| told.get("opened").is_none()),
        "{twice_told:?}"
    );

    open::note_panels(owner_ctx.actor(), 3);
    let blocked = Scripted::answering(opens(serde_json::json!({
        "screens": [{ "surface": "invoice.invoices" }]
    })));
    let stayed = turn::ask(
        &registry,
        &owner_ctx,
        &blocked,
        "open the invoices",
        "agents.reading",
    )
    .await
    .expect("three already open");
    assert!(matches!(stayed.steps[0].outcome, Outcome::Refused { .. }));
    assert!(told_lines(&blocked)[0].get("opened").is_none());
    open::note_panels(owner_ctx.actor(), 0);

    let staff = fixture.joins_as("staff@example.com", Role::Staff).await;
    call(
        &fixture,
        &staff,
        "agents.lend",
        serde_json::json!({ "rights": "agents.reading" }),
    )
    .await;
    let staff_ctx = Ctx::open(&fixture.db, &fixture.files, "acme", &staff)
        .await
        .expect("the staff session");
    let mixed = Scripted::answering(opens(serde_json::json!({
        "screens": [
            { "surface": "invoice.invoices" },
            { "surface": "sales.orders" },
            { "surface": "workspace.subscription" }
        ]
    })));
    let partial = turn::ask(
        &registry,
        &staff_ctx,
        &mixed,
        "open the invoices, the orders and the subscription",
        "agents.reading",
    )
    .await
    .expect("one panel was refused");
    assert!(matches!(partial.steps[0].outcome, Outcome::Done { .. }));
    assert_eq!(partial.steps[0].panels.len(), 2);
    assert_eq!(
        told_lines(&mixed)[0]["opened"],
        serde_json::json!(["invoice.invoices", "sales.orders"])
    );
    assert_eq!(
        told_lines(&mixed)[0]["refused"],
        serde_json::json!(["workspace.subscription"])
    );
}

/// The owner is shown the guide. Staff who may not issue are refused before
/// step one. A guide step that also names an action is refused, and the
/// invoice is not issued.
#[tokio::test]
async fn the_first_invoice_guide_opens_or_is_refused_whole() {
    let fixture = ready().await;
    let owner = fixture.owner().await;
    call(
        &fixture,
        &owner,
        "agents.set_model",
        serde_json::json!({ "place": "local", "endpoint": "in-the-building", "model": "qwen" }),
    )
    .await;
    call(
        &fixture,
        &owner,
        "agents.lend",
        serde_json::json!({ "rights": "agents.reading" }),
    )
    .await;
    let registry = crate::modules::registry().expect("a registry");
    let owner_ctx = Ctx::open(&fixture.db, &fixture.files, "acme", &owner)
        .await
        .expect("the owner");
    let before = call(
        &fixture,
        &owner,
        "invoice.invoices",
        serde_json::json!({ "limit": 50 }),
    )
    .await;
    let before_count = before["rows"].as_array().map(Vec::len).unwrap_or(0);

    let provider = Scripted::answering(opens(serde_json::json!({ "guide": "invoice.first" })));
    // turkish-on-purpose: the guide sentence spec 150 names.
    let walked = turn::ask(
        &registry,
        &owner_ctx,
        &provider,
        "İlk faturamı nasıl keserim",
        "agents.reading",
    )
    .await
    .expect("the guide");
    assert!(matches!(walked.steps[0].outcome, Outcome::Done { .. }));
    assert!(
        walked
            .steps
            .iter()
            .all(|step| step.action != "invoice.issue")
    );
    let shown = walked.steps[0].guide.as_ref().expect("the guide");
    assert_eq!(shown.steps.len(), 5);
    assert_eq!(shown.steps[0].highlight, "new");
    assert_eq!(shown.steps[0].dialog.as_deref(), Some("new"));
    assert_eq!(shown.steps[4].highlight, "issue");
    let open = walked.steps[0].open.as_ref().expect("step one");
    assert_eq!(open.screen, "screen:invoice.invoices");
    assert_eq!(open.dialog.as_deref(), Some("new"));
    assert!(walked.steps[0].panels.is_empty());
    assert_eq!(
        told_lines(&provider),
        vec![serde_json::json!({ "guide": "invoice.first", "steps": 5 })]
    );

    let staff = fixture.joins_as("staff@example.com", Role::Staff).await;
    call(
        &fixture,
        &staff,
        "agents.lend",
        serde_json::json!({ "rights": "agents.reading" }),
    )
    .await;
    let staff_ctx = Ctx::open(&fixture.db, &fixture.files, "acme", &staff)
        .await
        .expect("staff");
    let refused = Scripted::answering(opens(serde_json::json!({ "guide": "invoice.first" })));
    let staff_ask = turn::ask(
        &registry,
        &staff_ctx,
        &refused,
        "how do I issue my first invoice",
        "agents.reading",
    )
    .await
    .expect("staff was refused");
    assert!(matches!(
        staff_ask.steps[0].outcome,
        Outcome::Refused { .. }
    ));
    assert!(staff_ask.steps[0].open.is_none());
    assert!(staff_ask.steps[0].guide.is_none());
    assert_eq!(
        told_lines(&refused),
        vec![serde_json::json!({ "refused": "screen.refused", "guide": "invoice.first" })]
    );

    let acting = Scripted::answering(opens(serde_json::json!({
        "guide": "invoice.first",
        "action": "invoice.issue"
    })));
    let red = turn::ask(
        &registry,
        &owner_ctx,
        &acting,
        "how do I issue my first invoice",
        "agents.reading",
    )
    .await
    .expect("the acting guide was refused");
    assert!(matches!(red.steps[0].outcome, Outcome::Refused { .. }));
    assert!(red.steps.iter().all(|step| step.action != "invoice.issue"));
    assert!(red.steps[0].guide.is_none());
    let after = call(
        &fixture,
        &owner,
        "invoice.invoices",
        serde_json::json!({ "limit": 50 }),
    )
    .await;
    assert_eq!(
        after["rows"].as_array().map(Vec::len).unwrap_or(0),
        before_count,
        "the acting guide issued an invoice"
    );
}
