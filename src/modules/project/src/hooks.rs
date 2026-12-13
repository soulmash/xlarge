//! What this module runs around another module's actions (spec 089).
//!
//! A hook is the only way a module reaches into another module's work, and it
//! is deliberately narrow: it may refuse, and it may do something of its own,
//! and it may not change what the caller is answered with.
//!
//! Every name here must also be listed in `module.toml` under
//! `[extends] hooks`, and must name an action this build has. Both are checked.

use xlarge_platform::registry::{HookDef, When};

pub fn definitions() -> Vec<HookDef> {
    vec![
        HookDef {
            name: "project.a_cancelled_order_unbills_its_hours",
            action: "sales.cancel_order",
            when: When::After,
            summary: "The hours a cancelled order billed are unbilled, to be billed again",
            handler: |ctx, input, _| {
                Box::pin(async move {
                    let id = input["id"].as_str().unwrap_or_default().to_string();
                    crate::work::unbill(ctx.handle(), &id).await
                })
            },
        },
        HookDef {
            name: "project.a_deleted_invoice_unbills_its_hours",
            action: "invoice.delete_draft",
            when: When::After,
            summary: "The hours a thrown-away invoice billed are unbilled, to be billed again",
            handler: |ctx, input, _| {
                Box::pin(async move {
                    let id = input["id"].as_str().unwrap_or_default().to_string();
                    crate::work::unbill(ctx.handle(), &id).await
                })
            },
        },
        HookDef {
            name: "project.a_confirmed_order_opens_its_service_lines",
            action: "sales.confirm_order",
            when: When::After,
            summary: "A service line marked to open a project opens one, and a task, linked both ways",
            handler: |ctx, input, _| {
                Box::pin(async move {
                    let id = input["id"].as_str().unwrap_or_default().to_string();
                    crate::work::open_armed(&ctx, &id).await
                })
            },
        },
    ]
}
