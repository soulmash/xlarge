//! Routes, the rules on them, and the procurements a confirmed sale asks for
//! (spec 181).
//!
//! The plan is a pure function over the rules. Storage writes what that plan
//! says: a picking per step, or a request when the product is made to order.
//! Stock does not depend on purchase or manufacturing, so a make-to-order sale
//! stores the request here. The host may hand that request on through the port
//! stock owns (spec 178, ADR 0050); unwired, it stays open. A one-step delivery
//! from stock adds nothing: the delivery note is that step.

use rust_decimal::Decimal;

mod actions;
mod demand;
mod flow;
mod pickings;
mod reads;
mod rules;
#[cfg(test)]
mod tests;

pub use actions::definitions;
pub use demand::{after_confirm, set_supply, trace_dropship};
pub use flow::set_flow;
pub use pickings::{open_picking, receive_in, validate};
pub use reads::{
    Picking, PickingLine, Procurement, lines_of, pickings_of, procurement_of, procurements,
    procurements_of,
};
pub use rules::{StoredRule, rules_of};

/// What a rule does with a need. Pull and push name the same hop: the rule's
/// source and destination already say which way the goods move.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Pull,
    Push,
    PullThenPush,
}

/// Where the quantity comes from. Mixed has no on-hand figure in the pure
/// function, so it takes the goods from stock; a shortfall is the stored
/// product's own supply.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Procure {
    Stock,
    Mto,
    Mixed,
}

/// How a product is supplied when it is not simply taken from the shelf.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Supply {
    Stock,
    Purchase,
    Manufacture,
}

/// One hop of a route.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rule {
    pub sequence: i64,
    pub action: Action,
    pub procure: Procure,
    pub operation: String,
    pub source: String,
    pub destination: String,
}

/// What a sale, or any other demand, asks the engine for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Need {
    pub product: String,
    pub qty: Decimal,
    pub supply: Supply,
}

/// What the engine answers with. A move is a transfer to open. A request is
/// a purchase or a manufacturing order, stored here because those modules
/// are not this one's to write.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    Move {
        operation: String,
        source: String,
        destination: String,
        qty: Decimal,
    },
    Request {
        kind: Supply,
        product: String,
        qty: Decimal,
    },
}

/// The delivery a warehouse's step count builds. One step is the shelf
/// straight to the customer. Two stop at the output. Three pick, pack, ship.
pub fn delivery_rules(steps: i64, stock: &str, pack: &str, out: &str, customer: &str) -> Vec<Rule> {
    match steps {
        3 => vec![
            hop(1, "pick", stock, pack),
            hop(2, "pack", pack, out),
            hop(3, "ship", out, customer),
        ],
        2 => vec![hop(1, "pick", stock, out), hop(2, "ship", out, customer)],
        _ => vec![hop(1, "ship", stock, customer)],
    }
}

/// The receipt a warehouse's step count builds. Two steps with quality
/// control go supplier to input, input to quality, quality to stock.
pub fn receipt_rules(
    steps: i64,
    quality: bool,
    supplier: &str,
    input: &str,
    quality_place: &str,
    stock: &str,
) -> Vec<Rule> {
    if steps <= 1 {
        return vec![hop(1, "receive", supplier, stock)];
    }
    if quality {
        vec![
            hop(1, "receive", supplier, input),
            hop(2, "quality", input, quality_place),
            hop(3, "store", quality_place, stock),
        ]
    } else {
        vec![
            hop(1, "receive", supplier, input),
            hop(2, "store", input, stock),
        ]
    }
}

fn hop(sequence: i64, operation: &str, source: &str, destination: &str) -> Rule {
    Rule {
        sequence,
        action: Action::Pull,
        procure: Procure::Stock,
        operation: operation.to_string(),
        source: source.to_string(),
        destination: destination.to_string(),
    }
}

/// The first answer of these rules for this need. Make-to-order supply is a
/// request and no moves. Otherwise each rule, in order, is a move, or a
/// purchase request when that rule itself is make to order.
pub fn plan(rules: &[Rule], need: &Need) -> Vec<Outcome> {
    if need.supply != Supply::Stock {
        return vec![Outcome::Request {
            kind: need.supply,
            product: need.product.clone(),
            qty: need.qty,
        }];
    }
    let mut ordered: Vec<&Rule> = rules.iter().collect();
    ordered.sort_by_key(|rule| rule.sequence);
    ordered
        .into_iter()
        .map(|rule| match rule.procure {
            Procure::Mto => Outcome::Request {
                kind: Supply::Purchase,
                product: need.product.clone(),
                qty: need.qty,
            },
            Procure::Stock | Procure::Mixed => Outcome::Move {
                operation: rule.operation.clone(),
                source: rule.source.clone(),
                destination: rule.destination.clone(),
                qty: need.qty,
            },
        })
        .collect()
}
