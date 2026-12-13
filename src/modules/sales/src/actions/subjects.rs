use xlarge_platform::registry::SubjectDef;

/// What each of this module's writes is about, for the chain (spec 008).
pub const SUBJECTS: &[SubjectDef] = &[
    SubjectDef {
        action: "sales.create_quote",
        kind: "quote",
        id: "id",
    },
    SubjectDef {
        action: "sales.update_quote",
        kind: "quote",
        id: "id",
    },
    SubjectDef {
        action: "sales.add_line",
        kind: "quote",
        id: "id",
    },
    SubjectDef {
        action: "sales.update_line",
        kind: "quote",
        id: "id",
    },
    SubjectDef {
        action: "sales.remove_line",
        kind: "quote",
        id: "id",
    },
    SubjectDef {
        action: "sales.send",
        kind: "quote",
        id: "id",
    },
    SubjectDef {
        action: "sales.accept",
        kind: "quote",
        id: "id",
    },
    SubjectDef {
        action: "sales.reject",
        kind: "quote",
        id: "id",
    },
    SubjectDef {
        action: "sales.revise",
        kind: "quote",
        id: "id",
    },
    SubjectDef {
        action: "sales.create_order",
        kind: "sales_order",
        id: "id",
    },
    SubjectDef {
        action: "sales.order_from_quote",
        kind: "sales_order",
        id: "id",
    },
    SubjectDef {
        action: "sales.update_order",
        kind: "sales_order",
        id: "id",
    },
    SubjectDef {
        action: "sales.add_order_line",
        kind: "sales_order",
        id: "id",
    },
    SubjectDef {
        action: "sales.apply_matrix",
        kind: "sales_order",
        id: "id",
    },
    SubjectDef {
        action: "sales.update_order_line",
        kind: "sales_order",
        id: "id",
    },
    SubjectDef {
        action: "sales.remove_order_line",
        kind: "sales_order",
        id: "id",
    },
    SubjectDef {
        action: "sales.confirm_order",
        kind: "sales_order",
        id: "id",
    },
    SubjectDef {
        action: "sales.cancel_order",
        kind: "sales_order",
        id: "id",
    },
    // Subscriptions (spec 018): each write answers the subscription.
    SubjectDef {
        action: "sales.create_subscription",
        kind: "sales_subscription",
        id: "id",
    },
    SubjectDef {
        action: "sales.update_subscription",
        kind: "sales_subscription",
        id: "id",
    },
    SubjectDef {
        action: "sales.activate_subscription",
        kind: "sales_subscription",
        id: "id",
    },
    SubjectDef {
        action: "sales.cancel_subscription",
        kind: "sales_subscription",
        id: "id",
    },
    SubjectDef {
        action: "sales.write_subscription_order",
        kind: "sales_subscription",
        id: "id",
    },
    SubjectDef {
        action: "sales.add_team",
        kind: "sales_team",
        id: "id",
    },
    SubjectDef {
        action: "sales.update_team",
        kind: "sales_team",
        id: "id",
    },
    SubjectDef {
        action: "sales.set_team_members",
        kind: "sales_team",
        id: "id",
    },
];
