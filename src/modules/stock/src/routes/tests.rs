use super::*;

fn d(text: &str) -> Decimal {
    Decimal::from_str_exact(text).expect("a number")
}

fn hops(outcomes: &[Outcome]) -> Vec<(&str, &str, &str, Decimal)> {
    outcomes
        .iter()
        .map(|outcome| match outcome {
            Outcome::Move {
                operation,
                source,
                destination,
                qty,
            } => (
                operation.as_str(),
                source.as_str(),
                destination.as_str(),
                *qty,
            ),
            Outcome::Request { .. } => panic!("a request where a move was the answer"),
        })
        .collect()
}

#[test]
fn three_steps_are_pick_then_pack_then_ship() {
    let rules = delivery_rules(3, "STOCK", "PACK", "OUT", "CUSTOMER");
    let plan = plan(
        &rules,
        &Need {
            product: "ACID".into(),
            qty: d("6"),
            supply: Supply::Stock,
        },
    );
    assert_eq!(
        hops(&plan),
        vec![
            ("pick", "STOCK", "PACK", d("6")),
            ("pack", "PACK", "OUT", d("6")),
            ("ship", "OUT", "CUSTOMER", d("6")),
        ]
    );
}

#[test]
fn two_steps_stop_at_the_output() {
    let rules = delivery_rules(2, "STOCK", "PACK", "OUT", "CUSTOMER");
    let plan = plan(
        &rules,
        &Need {
            product: "ACID".into(),
            qty: d("1"),
            supply: Supply::Stock,
        },
    );
    assert_eq!(
        hops(&plan),
        vec![
            ("pick", "STOCK", "OUT", d("1")),
            ("ship", "OUT", "CUSTOMER", d("1")),
        ]
    );
}

#[test]
fn one_step_is_the_shelf_to_the_customer() {
    let rules = delivery_rules(1, "STOCK", "", "", "CUSTOMER");
    let plan = plan(
        &rules,
        &Need {
            product: "ACID".into(),
            qty: d("1"),
            supply: Supply::Stock,
        },
    );
    assert_eq!(hops(&plan), vec![("ship", "STOCK", "CUSTOMER", d("1"))]);
}

#[test]
fn a_quality_receipt_walks_input_then_quality_then_stock() {
    let rules = receipt_rules(2, true, "SUPPLIER", "IN", "QC", "STOCK");
    let plan = plan(
        &rules,
        &Need {
            product: "ACID".into(),
            qty: d("10"),
            supply: Supply::Stock,
        },
    );
    assert_eq!(
        hops(&plan),
        vec![
            ("receive", "SUPPLIER", "IN", d("10")),
            ("quality", "IN", "QC", d("10")),
            ("store", "QC", "STOCK", d("10")),
        ]
    );
}

#[test]
fn a_manufactured_product_is_a_request_and_not_a_move() {
    let rules = delivery_rules(3, "STOCK", "PACK", "OUT", "CUSTOMER");
    let plan = plan(
        &rules,
        &Need {
            product: "ACID".into(),
            qty: d("2"),
            supply: Supply::Manufacture,
        },
    );
    assert_eq!(
        plan,
        vec![Outcome::Request {
            kind: Supply::Manufacture,
            product: "ACID".into(),
            qty: d("2"),
        }]
    );
}

#[test]
fn a_make_to_order_rule_asks_instead_of_moving() {
    let rules = vec![Rule {
        sequence: 1,
        action: Action::Pull,
        procure: Procure::Mto,
        operation: "ship".into(),
        source: "STOCK".into(),
        destination: "CUSTOMER".into(),
    }];
    let plan = plan(
        &rules,
        &Need {
            product: "ACID".into(),
            qty: d("4"),
            supply: Supply::Stock,
        },
    );
    assert_eq!(
        plan,
        vec![Outcome::Request {
            kind: Supply::Purchase,
            product: "ACID".into(),
            qty: d("4"),
        }]
    );
}
