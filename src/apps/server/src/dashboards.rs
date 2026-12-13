//! The three dashboards the product ships (spec 178). The platform draws any
//! cards and knows no module by name; the names of these lists live here.

use xlarge_platform::dashboards::{Card, Ready};

const ACCOUNTING: &[Card] = &[
    Card {
        kind: "number",
        title: "dashboards.ready.accounting_count",
        action: "accounting.entries",
        measure: "count",
        by: "",
        columns: &[],
        format: "number",
    },
    Card {
        kind: "chart",
        title: "dashboards.ready.accounting_source",
        action: "accounting.entries",
        measure: "count",
        by: "source",
        columns: &[],
        format: "number",
    },
    Card {
        kind: "list",
        title: "dashboards.ready.accounting_list",
        action: "accounting.entries",
        measure: "count",
        by: "",
        columns: &["number", "day", "description"],
        format: "number",
    },
];

const SALES: &[Card] = &[
    Card {
        kind: "number",
        title: "dashboards.ready.sales_count",
        action: "sales.quotes",
        measure: "count",
        by: "",
        columns: &[],
        format: "number",
    },
    Card {
        kind: "number",
        title: "dashboards.ready.sales_gross",
        action: "sales.quotes",
        measure: "sum:gross",
        by: "",
        columns: &[],
        format: "money",
    },
    Card {
        kind: "chart",
        title: "dashboards.ready.sales_state",
        action: "sales.quotes",
        measure: "count",
        by: "state",
        columns: &[],
        format: "number",
    },
    Card {
        kind: "list",
        title: "dashboards.ready.sales_list",
        action: "sales.quotes",
        measure: "count",
        by: "",
        columns: &["label", "partnerName", "state"],
        format: "number",
    },
];

const STOCK: &[Card] = &[
    Card {
        kind: "number",
        title: "dashboards.ready.stock_count",
        action: "stock.on_hand",
        measure: "count",
        by: "",
        columns: &[],
        format: "number",
    },
    Card {
        kind: "chart",
        title: "dashboards.ready.stock_place",
        action: "stock.on_hand",
        measure: "count",
        by: "place",
        columns: &[],
        format: "number",
    },
    Card {
        kind: "list",
        title: "dashboards.ready.stock_list",
        action: "stock.on_hand",
        measure: "count",
        by: "",
        columns: &["sku", "place", "qty"],
        format: "number",
    },
];

pub fn ready() -> &'static [Ready] {
    const READY: &[Ready] = &[
        Ready {
            key: "accounting",
            name: "dashboards.ready.accounting",
            cards: ACCOUNTING,
        },
        Ready {
            key: "sales",
            name: "dashboards.ready.sales",
            cards: SALES,
        },
        Ready {
            key: "stock",
            name: "dashboards.ready.stock",
            cards: STOCK,
        },
    ];
    READY
}

#[cfg(test)]
mod tests {
    use xlarge_platform::registry::ActionKind;

    #[test]
    fn the_ready_dashboards_read_accounting_sales_and_stock() {
        let registry = crate::modules::registry().expect("the registry");
        let ready = super::ready();
        let keys: Vec<&str> = ready.iter().map(|board| board.key).collect();
        assert_eq!(keys, ["accounting", "sales", "stock"]);
        for board in ready {
            assert!(!board.cards.is_empty(), "{}", board.key);
            for card in board.cards {
                let def = registry.get(card.action).unwrap_or_else(|_| {
                    panic!(
                        "{} names {}, which this build has not",
                        board.key, card.action
                    )
                });
                assert_eq!(
                    def.kind,
                    ActionKind::Read,
                    "{} reads {}, which writes",
                    board.key,
                    card.action
                );
                assert_ne!(
                    card.measure, "sum:qty",
                    "stock is counted, not added up as money"
                );
            }
        }
    }
}
