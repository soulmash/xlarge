//! What a caller may do with an Odoo export.
//!
//! The dry run writes no partner, product, account, invoice or PDF. The
//! commit writes only what that dry run of the same files would create.

use xlarge_platform::registry::{ActionDef, ActionKind, SubjectDef};

use crate::load;

/// The report names many rows, so there is no one record to find later.
pub const SUBJECTS: &[SubjectDef] = &[];

pub fn definitions() -> Vec<ActionDef> {
    vec![
        ActionDef {
            name: "odoo.preview",
            permission: "odoo.load",
            kind: ActionKind::Write,
            confirm: false,
            script_safe: false,
            summary: "Say what an Odoo export would create, leave, refuse or skip, writing none of it",
            // The report names External IDs and account codes, not a person.
            personal: &[],
            handler: |ctx, input| Box::pin(async move { load::preview(&ctx, input).await }),
        },
        ActionDef {
            name: "odoo.report",
            permission: "odoo.load",
            kind: ActionKind::Read,
            confirm: false,
            script_safe: false,
            summary: "List the last Odoo dry run or load, as the owner's screen shows it",
            personal: &[],
            handler: |ctx, input| Box::pin(async move { load::screen_report(&ctx, input).await }),
        },
        ActionDef {
            name: "odoo.commit",
            permission: "odoo.load",
            kind: ActionKind::Write,
            confirm: false,
            script_safe: false,
            summary: "Load the partners, products, accounts, open customer invoices and opening entry a dry run of these same files accepted",
            personal: &[],
            handler: |ctx, input| Box::pin(async move { load::commit(&ctx, input).await }),
        },
    ]
}
