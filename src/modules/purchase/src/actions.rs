//! What this module publishes (spec 019): purchase orders, their lines, their
//! approval and what arrives for them, and material requests. The registry
//! turns each of these into an HTTP endpoint, an entry in the API document, a
//! tool an agent may call, and the action name a button carries.

use serde::Serialize;
use xlarge_platform::db::Handle;
use xlarge_platform::error::{AppError, Result};
use xlarge_platform::page::Page;
use xlarge_platform::registry::{ActionDef, ActionKind, SubjectDef};
use xlarge_platform::wire::read;

use crate::model::{
    ApplyBillTerm, At, ById, DespatchNote, LineChange, NewBilling, NewBlanket, NewBlanketLine,
    NewEvaluation, NewLine, NewOrder, NewQuote, NewRequest, NewReturn, NewRfq, NewRfqLine,
    NewSupplierInvoice, NewSupplierPayment, NewSupplierPrice, OrderChange, OrderFilter, Ordering,
    Receiving, RequestFilter, StateFilter, SupplierPriceFilter, ToSupplier, VoidSupplierPayment,
};
use crate::{
    bill_hold, blankets, debit, intercompany, mailing, matrix, orders, payments, prices, requests,
    returns, rfqs, scorecards, supplier_invoices, terms,
};

pub(crate) fn out<T: Serialize>(value: &T) -> Result<serde_json::Value> {
    serde_json::to_value(value).map_err(|_| AppError::internal("action.bad_output"))
}

/// An answer that leads the client to a record's own screen next.
fn leading_to<T: Serialize>(value: &T, screen: &str, id: &str) -> Result<serde_json::Value> {
    let mut answer = out(value)?;
    answer["next"] = serde_json::json!({ "screen": screen, "about": { "id": id } });
    Ok(answer)
}

/// What a workspace starts with: an order of any amount waits for a manager's
/// yes, until the workspace sets its own tiers (without a rule the subject is
/// blocked, and nothing could be bought at all).
pub async fn seed(handle: &Handle) -> Result<usize> {
    xlarge_platform::approval::ensure_default_policy(handle, orders::SUBJECT, &["manager"]).await?;
    Ok(1)
}

/// What each of this module's writes is about, for the chain (spec 008).
pub const SUBJECTS: &[SubjectDef] = &[
    SubjectDef {
        action: "purchase.create_order",
        kind: "purchase_order",
        id: "id",
    },
    SubjectDef {
        action: "purchase.update_order",
        kind: "purchase_order",
        id: "id",
    },
    SubjectDef {
        action: "purchase.set_billing",
        kind: "purchase_order",
        id: "id",
    },
    SubjectDef {
        action: "purchase.lock_order",
        kind: "purchase_order",
        id: "id",
    },
    SubjectDef {
        action: "purchase.unlock_order",
        kind: "purchase_order",
        id: "id",
    },
    SubjectDef {
        action: "purchase.send_order",
        kind: "purchase_order",
        id: "id",
    },
    SubjectDef {
        action: "purchase.send_rfq",
        kind: "rfq",
        id: "id",
    },
    SubjectDef {
        action: "purchase.add_blanket",
        kind: "purchase_blanket",
        id: "id",
    },
    SubjectDef {
        action: "purchase.add_blanket_line",
        kind: "purchase_blanket",
        id: "id",
    },
    SubjectDef {
        action: "purchase.open_blanket",
        kind: "purchase_blanket",
        id: "id",
    },
    SubjectDef {
        action: "purchase.close_blanket",
        kind: "purchase_blanket",
        id: "id",
    },
    SubjectDef {
        action: "purchase.submit",
        kind: "purchase_order",
        id: "id",
    },
    SubjectDef {
        action: "purchase.withdraw",
        kind: "purchase_order",
        id: "id",
    },
    SubjectDef {
        action: "purchase.cancel",
        kind: "purchase_order",
        id: "id",
    },
    SubjectDef {
        action: "purchase.remove_line",
        kind: "purchase_order",
        id: "id",
    },
    SubjectDef {
        action: "purchase.add_line",
        kind: "purchase_order",
        id: "order",
    },
    SubjectDef {
        action: "purchase.apply_matrix",
        kind: "purchase_order",
        id: "id",
    },
    SubjectDef {
        action: "purchase.set_supplier_price",
        kind: "supplier_price",
        id: "id",
    },
    SubjectDef {
        action: "purchase.add_rfq_line",
        kind: "rfq",
        id: "id",
    },
    SubjectDef {
        action: "purchase.update_line",
        kind: "purchase_order",
        id: "order",
    },
    SubjectDef {
        action: "purchase.receive",
        kind: "purchase_order",
        id: "order",
    },
    SubjectDef {
        action: "purchase.enter_invoice",
        kind: "purchase_order",
        id: "id",
    },
    SubjectDef {
        action: "purchase.debit_note",
        kind: "purchase_invoice",
        id: "id",
    },
    SubjectDef {
        action: "purchase.apply_payment_term",
        kind: "purchase_invoice",
        id: "id",
    },
    SubjectDef {
        action: "purchase.record_payment",
        kind: "purchase_invoice",
        id: "id",
    },
    SubjectDef {
        action: "purchase.void_payment",
        kind: "purchase_payment",
        id: "id",
    },
    SubjectDef {
        action: "purchase.raise_request",
        kind: "material_request",
        id: "id",
    },
    SubjectDef {
        action: "purchase.approve_request",
        kind: "material_request",
        id: "id",
    },
    SubjectDef {
        action: "purchase.reject_request",
        kind: "material_request",
        id: "id",
    },
    SubjectDef {
        action: "purchase.advance_request",
        kind: "material_request",
        id: "id",
    },
    SubjectDef {
        action: "purchase.post_intercompany",
        kind: "intercompany_bill",
        id: "id",
    },
];

pub fn definitions() -> Vec<ActionDef> {
    let mut defs = vec![
        ActionDef {
            name: "purchase.orders",
            permission: "purchase.read",
            kind: ActionKind::Read,
            confirm: false,
            script_safe: true,
            summary: "A page of purchase orders, newest first",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let filter: OrderFilter = read(input.clone())?;
                    let page: Page = read(input)?;
                    out(&orders::list(ctx.handle(), page, filter).await?)
                })
            },
        },
        ActionDef {
            name: "purchase.late",
            permission: "purchase.read",
            kind: ActionKind::Read,
            confirm: false,
            script_safe: true,
            summary: "Purchase lines still open past the day they were expected",
            personal: &[],
            handler: |ctx, _input| {
                Box::pin(async move {
                    out(&orders::late(ctx.handle(), &ctx.today().to_string()).await?)
                })
            },
        },
        ActionDef {
            name: "purchase.order",
            permission: "purchase.read",
            kind: ActionKind::Read,
            confirm: false,
            script_safe: true,
            summary: "One purchase order, its lines and what arrived for them",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let at: ById = read(input)?;
                    out(&orders::get(ctx.handle(), &at.id).await?)
                })
            },
        },
        ActionDef {
            name: "purchase.order_line",
            permission: "purchase.read",
            kind: ActionKind::Read,
            confirm: false,
            script_safe: true,
            summary: "One line of a purchase order and what arrived for it",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let at: ById = read(input)?;
                    out(&orders::line(ctx.handle(), &at.id).await?)
                })
            },
        },
        ActionDef {
            name: "purchase.create_order",
            permission: "purchase.write",
            kind: ActionKind::Write,
            confirm: false,
            script_safe: true,
            summary: "A new draft purchase order with a supplier",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let input: NewOrder = read(input)?;
                    let made = orders::create(&ctx, input).await?;
                    leading_to(&made, "screen:purchase.order", &made.row.id.clone())
                })
            },
        },
        ActionDef {
            name: "purchase.update_order",
            permission: "purchase.write",
            kind: ActionKind::Write,
            confirm: false,
            script_safe: true,
            summary: "Change a purchase order's supplier, currency or note",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let change: OrderChange = read(input)?;
                    out(&orders::update(&ctx, change).await?)
                })
            },
        },
        ActionDef {
            name: "purchase.note_waybill",
            permission: "purchase.write",
            kind: ActionKind::Write,
            confirm: false,
            script_safe: true,
            summary: "Store the supplier's despatch number on a dropship order",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let note: DespatchNote = read(input)?;
                    out(&orders::note_despatch(&ctx, &note.id, &note.number).await?)
                })
            },
        },
        ActionDef {
            name: "purchase.set_billing",
            permission: "purchase.write",
            kind: ActionKind::Write,
            confirm: false,
            script_safe: true,
            summary: "Choose whether a purchase order is billed by what was ordered or by what arrived",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let input: NewBilling = read(input)?;
                    out(&orders::set_billing(&ctx, input).await?)
                })
            },
        },
        ActionDef {
            name: "purchase.lock_order",
            permission: "purchase.write",
            kind: ActionKind::Write,
            confirm: false,
            script_safe: true,
            summary: "Lock a purchase order so its terms and lines stay as they are",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let at: At = read(input)?;
                    out(&orders::lock(&ctx, at).await?)
                })
            },
        },
        ActionDef {
            name: "purchase.unlock_order",
            permission: "purchase.write",
            kind: ActionKind::Write,
            confirm: false,
            script_safe: true,
            summary: "Unlock a purchase order so it can be changed again",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let at: At = read(input)?;
                    out(&orders::unlock(&ctx, at).await?)
                })
            },
        },
        ActionDef {
            name: "purchase.send_order",
            permission: "purchase.write",
            kind: ActionKind::Write,
            confirm: false,
            script_safe: false,
            summary: "E-mail an approved purchase order to its supplier, as a PDF",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let at: ById = read(input)?;
                    out(&mailing::send_order(&ctx, &at.id).await?)
                })
            },
        },
        ActionDef {
            name: "purchase.add_line",
            permission: "purchase.write",
            kind: ActionKind::Write,
            confirm: false,
            script_safe: false,
            summary: "Add a line to a purchase order",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let input: NewLine = read(input)?;
                    out(&orders::add_line(&ctx, input).await?)
                })
            },
        },
        ActionDef {
            name: "purchase.update_line",
            permission: "purchase.write",
            kind: ActionKind::Write,
            confirm: false,
            script_safe: true,
            summary: "Change a purchase order line's quantity or price",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let change: LineChange = read(input)?;
                    out(&orders::update_line(&ctx, change).await?)
                })
            },
        },
        ActionDef {
            name: "purchase.remove_line",
            permission: "purchase.write",
            kind: ActionKind::Write,
            confirm: true,
            script_safe: false,
            summary: "Take a line off a purchase order",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let at: ById = read(input)?;
                    out(&orders::remove_line(&ctx, &at.id).await?)
                })
            },
        },
        ActionDef {
            name: "purchase.submit",
            permission: "purchase.write",
            kind: ActionKind::Write,
            confirm: true,
            script_safe: false,
            summary: "Send a purchase order for approval, or approve it at once below every tier",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let at: At = read(input)?;
                    out(&orders::submit(&ctx, at).await?)
                })
            },
        },
        ActionDef {
            name: "purchase.withdraw",
            permission: "purchase.write",
            kind: ActionKind::Write,
            confirm: false,
            script_safe: false,
            summary: "Take a purchase order waiting for approval back to draft",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let at: At = read(input)?;
                    out(&orders::withdraw(&ctx, at).await?)
                })
            },
        },
        ActionDef {
            name: "purchase.cancel",
            permission: "purchase.write",
            kind: ActionKind::Write,
            confirm: true,
            script_safe: false,
            summary: "Cancel a purchase order before anything arrived for it",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let at: At = read(input)?;
                    out(&orders::cancel(&ctx, at).await?)
                })
            },
        },
        // Run by the approval engine's effect only: nobody calls it directly.
        ActionDef {
            name: "purchase.approve",
            permission: "purchase.approve",
            kind: ActionKind::Write,
            confirm: false,
            script_safe: false,
            summary: "Approve a purchase order — only as the effect of its approval",
            personal: &[],
            handler: |_ctx, _input| {
                Box::pin(async move {
                    Err(AppError::forbidden(
                        "purchase.approved_only_by_its_approval",
                    ))
                })
            },
        },
        ActionDef {
            name: "purchase.receive",
            permission: "purchase.write",
            kind: ActionKind::Write,
            confirm: false,
            script_safe: true,
            summary: "Receive goods for a purchase order line onto a shelf",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let input: Receiving = read(input)?;
                    out(&orders::receive(&ctx, input).await?)
                })
            },
        },
        ActionDef {
            name: "purchase.enter_invoice",
            permission: "purchase.write",
            kind: ActionKind::Write,
            confirm: false,
            script_safe: false,
            summary: "Enter the supplier's invoice for what arrived on an order and was not billed yet",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let input: NewSupplierInvoice = read(input)?;
                    out(&supplier_invoices::enter(&ctx, input).await?)
                })
            },
        },
        ActionDef {
            name: "purchase.debit_note",
            permission: "purchase.write",
            kind: ActionKind::Write,
            confirm: false,
            script_safe: false,
            summary: "A debit note on a supplier's invoice, dated by the person and numbered on its own series",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let input: debit::NewDebit = read(input)?;
                    out(&debit::issue(&ctx, input).await?)
                })
            },
        },
        ActionDef {
            name: "purchase.hold_bill",
            permission: "purchase.write",
            kind: ActionKind::Write,
            confirm: false,
            script_safe: false,
            summary: "Hold a supplier's invoice until a future day; the daily job enters it then",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let input: NewSupplierInvoice = read(input)?;
                    out(&bill_hold::hold(&ctx, input).await?)
                })
            },
        },
        ActionDef {
            name: "purchase.apply_payment_term",
            permission: "purchase.write",
            kind: ActionKind::Write,
            confirm: false,
            script_safe: false,
            summary: "Copy a payment term onto a supplier's invoice and work out the due days",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let input: ApplyBillTerm = read(input)?;
                    let id = input.id.clone();
                    terms::apply(&ctx, input).await?;
                    leading_to(
                        &payments::shown(ctx.handle(), &id).await?,
                        "screen:purchase.supplier_invoice",
                        &id,
                    )
                })
            },
        },
        ActionDef {
            name: "purchase.requests",
            permission: "purchase.read",
            kind: ActionKind::Read,
            confirm: false,
            script_safe: true,
            summary: "A page of material requests, newest first, by state and by who asked",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let filter: RequestFilter = read(input.clone())?;
                    let page: Page = read(input)?;
                    out(&requests::list(ctx.handle(), page, filter).await?)
                })
            },
        },
        ActionDef {
            name: "purchase.request",
            permission: "purchase.read",
            kind: ActionKind::Read,
            confirm: false,
            script_safe: true,
            summary: "One material request",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let at: ById = read(input)?;
                    out(&requests::get(ctx.handle(), &at.id).await?)
                })
            },
        },
        ActionDef {
            name: "purchase.raise_request",
            permission: "purchase.own",
            kind: ActionKind::Write,
            confirm: false,
            script_safe: false,
            summary: "Ask for something you need",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let input: NewRequest = read(input)?;
                    let made = requests::raise(&ctx, input).await?;
                    leading_to(&made, "screen:purchase.request", &made.request.id.clone())
                })
            },
        },
        ActionDef {
            name: "purchase.approve_request",
            permission: "purchase.write",
            kind: ActionKind::Write,
            confirm: false,
            script_safe: false,
            summary: "Approve a material request",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let at: At = read(input)?;
                    out(&requests::approve(&ctx, at).await?)
                })
            },
        },
        ActionDef {
            name: "purchase.reject_request",
            permission: "purchase.write",
            kind: ActionKind::Write,
            confirm: true,
            script_safe: false,
            summary: "Reject a material request",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let at: At = read(input)?;
                    out(&requests::reject(&ctx, at).await?)
                })
            },
        },
        ActionDef {
            name: "purchase.advance_request",
            permission: "purchase.write",
            kind: ActionKind::Write,
            confirm: false,
            script_safe: false,
            summary: "Move a material request on: preparing, ready, delivered",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let at: At = read(input)?;
                    out(&requests::advance(&ctx, at).await?)
                })
            },
        },
        ActionDef {
            name: "purchase.order_from_request",
            permission: "purchase.write",
            kind: ActionKind::Write,
            confirm: false,
            script_safe: false,
            summary: "Write an approved material request as a draft purchase order",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let input: Ordering = read(input)?;
                    let made = requests::order(&ctx, input).await?;
                    leading_to(&made, "screen:purchase.order", &made.row.id.clone())
                })
            },
        },
        // Requests for quotation and their offers (spec 025).
        ActionDef {
            name: "purchase.rfqs",
            permission: "purchase.read",
            kind: ActionKind::Read,
            confirm: false,
            script_safe: true,
            summary: "A page of requests for quotation, newest first; the ones not closed unless asked",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let page: Page = read(input.clone())?;
                    let filter: StateFilter = read(input)?;
                    out(&rfqs::list(ctx.handle(), page, filter).await?)
                })
            },
        },
        ActionDef {
            name: "purchase.rfq",
            permission: "purchase.read",
            kind: ActionKind::Read,
            confirm: false,
            script_safe: true,
            summary: "One request for quotation with its offers, the cheapest worked out",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let at: ById = read(input)?;
                    out(&rfqs::get(ctx.handle(), &at.id).await?)
                })
            },
        },
        ActionDef {
            name: "purchase.rfq_quote",
            permission: "purchase.read",
            kind: ActionKind::Read,
            confirm: false,
            script_safe: true,
            summary: "One supplier's offer against a request for quotation",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let at: ById = read(input)?;
                    out(&rfqs::quote(ctx.handle(), &at.id).await?)
                })
            },
        },
        ActionDef {
            name: "purchase.add_rfq",
            permission: "purchase.write",
            kind: ActionKind::Write,
            confirm: false,
            script_safe: false,
            summary: "Ask suppliers for one product: how much, in which currency, by when",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let input: NewRfq = read(input)?;
                    let made = rfqs::add(&ctx, input).await?;
                    leading_to(&made, "screen:purchase.rfq", &made.row.id.clone())
                })
            },
        },
        ActionDef {
            name: "purchase.add_rfq_line",
            permission: "purchase.write",
            kind: ActionKind::Write,
            confirm: false,
            script_safe: false,
            summary: "Add a further product to a draft request for quotation",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let input: NewRfqLine = read(input)?;
                    out(&rfqs::add_line(&ctx, input).await?)
                })
            },
        },
        ActionDef {
            name: "purchase.open_rfq",
            permission: "purchase.write",
            kind: ActionKind::Write,
            confirm: true,
            script_safe: false,
            summary: "Open a request for quotation for the suppliers' offers",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move { out(&rfqs::open(&ctx, read(input)?).await?) })
            },
        },
        ActionDef {
            name: "purchase.send_rfq",
            permission: "purchase.write",
            kind: ActionKind::Write,
            confirm: false,
            script_safe: false,
            summary: "E-mail an open request for quotation to one supplier, as a PDF",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let input: ToSupplier = read(input)?;
                    out(&mailing::send_rfq(&ctx, input).await?)
                })
            },
        },
        ActionDef {
            name: "purchase.close_rfq",
            permission: "purchase.write",
            kind: ActionKind::Write,
            confirm: true,
            script_safe: false,
            summary: "Close a request for quotation, with or without an award",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move { out(&rfqs::close(&ctx, read(input)?).await?) })
            },
        },
        ActionDef {
            name: "purchase.add_quote",
            permission: "purchase.write",
            kind: ActionKind::Write,
            confirm: false,
            script_safe: false,
            summary: "A supplier's offer against an open request for quotation",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let input: NewQuote = read(input)?;
                    out(&rfqs::add_quote(&ctx, input).await?)
                })
            },
        },
        ActionDef {
            name: "purchase.award",
            permission: "purchase.write",
            kind: ActionKind::Write,
            confirm: true,
            script_safe: false,
            summary: "Pick this offer: the request awarded to it, or the choice moved to it",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let at: ById = read(input)?;
                    out(&rfqs::award(&ctx, &at.id).await?)
                })
            },
        },
        ActionDef {
            name: "purchase.order_from_rfq",
            permission: "purchase.write",
            kind: ActionKind::Write,
            confirm: true,
            script_safe: false,
            summary: "Raise the winner's draft purchase order, once",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let at: ById = read(input)?;
                    let made = rfqs::order(&ctx, &at.id).await?;
                    leading_to(&made, "screen:purchase.order", &made.row.id.clone())
                })
            },
        },
        // Returns to a supplier, with the invoice their returner issues (spec 025).
        ActionDef {
            name: "purchase.returns",
            permission: "purchase.read",
            kind: ActionKind::Read,
            confirm: false,
            script_safe: true,
            summary: "A page of goods sent back to their suppliers, newest first",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move { out(&returns::list(ctx.handle(), read(input)?).await?) })
            },
        },
        ActionDef {
            name: "purchase.receipts",
            permission: "purchase.read",
            kind: ActionKind::Read,
            confirm: false,
            script_safe: true,
            summary: "A page of receipts, newest first, with how much of each may still go back",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move { out(&returns::receipts(ctx.handle(), read(input)?).await?) })
            },
        },
        ActionDef {
            name: "purchase.return_to_supplier",
            permission: "purchase.write",
            kind: ActionKind::Write,
            confirm: true,
            script_safe: false,
            summary: "Send goods of a receipt back to their supplier, writing the return invoice",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let input: NewReturn = read(input)?;
                    out(&returns::send_back(&ctx, input).await?)
                })
            },
        },
        // Supplier scorecards (spec 025).
        ActionDef {
            name: "purchase.scorecard",
            permission: "purchase.read",
            kind: ActionKind::Read,
            confirm: false,
            script_safe: true,
            summary: "Each scored supplier's averages and overall score, worked out from the rows",
            personal: &[],
            handler: |ctx, _input| {
                Box::pin(async move {
                    let cards = scorecards::scorecard(ctx.handle()).await?;
                    Ok(serde_json::json!({ "rows": cards }))
                })
            },
        },
        ActionDef {
            name: "purchase.evaluations",
            permission: "purchase.read",
            kind: ActionKind::Read,
            confirm: false,
            script_safe: true,
            summary: "A page of supplier scores, newest first",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move { out(&scorecards::list(ctx.handle(), read(input)?).await?) })
            },
        },
        ActionDef {
            name: "purchase.analysis",
            permission: "purchase.read",
            kind: ActionKind::Read,
            confirm: false,
            script_safe: true,
            summary: "What was bought, by supplier, product and the month the order was approved",
            personal: &[],
            handler: |ctx, _input| {
                Box::pin(async move {
                    let rows = orders::analysis(ctx.handle(), ctx.timezone()).await?;
                    Ok(serde_json::json!({ "rows": rows }))
                })
            },
        },
        ActionDef {
            name: "purchase.evaluate",
            permission: "purchase.write",
            kind: ActionKind::Write,
            confirm: false,
            script_safe: false,
            summary: "Score a supplier for a period, once: quality, delivery and price, 1 to 5",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let input: NewEvaluation = read(input)?;
                    out(&scorecards::evaluate(&ctx, input).await?)
                })
            },
        },
        ActionDef {
            name: "purchase.record_payment",
            permission: "purchase.write",
            kind: ActionKind::Write,
            confirm: false,
            script_safe: false,
            summary: "Money that left against a supplier invoice, never more than is open",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let input: NewSupplierPayment = read(input)?;
                    out(&payments::record(&ctx, input).await?)
                })
            },
        },
        ActionDef {
            name: "purchase.payment",
            permission: "purchase.read",
            kind: ActionKind::Read,
            confirm: false,
            script_safe: false,
            summary: "One payment to a supplier, and whether it still counts",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let at: ById = read(input)?;
                    out(&payments::payment(ctx.handle(), &at.id).await?)
                })
            },
        },
        ActionDef {
            name: "purchase.void_payment",
            permission: "purchase.admin",
            kind: ActionKind::Write,
            confirm: true,
            script_safe: false,
            summary: "A payment that was a mistake stops counting, with a reason; it is never deleted",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let input: VoidSupplierPayment = read(input)?;
                    out(&payments::void(&ctx, input).await?)
                })
            },
        },
        ActionDef {
            name: "purchase.supplier_invoice",
            permission: "purchase.read",
            kind: ActionKind::Read,
            confirm: false,
            script_safe: true,
            summary: "One supplier invoice, what is still open on it, and the payments against it",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let at: ById = read(input)?;
                    out(&payments::shown(ctx.handle(), &at.id).await?)
                })
            },
        },
        ActionDef {
            name: "purchase.supplier_prices",
            permission: "purchase.read",
            kind: ActionKind::Read,
            confirm: false,
            script_safe: true,
            summary: "A page of supplier prices, newest first",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let page: Page = read(input.clone())?;
                    let filter: SupplierPriceFilter = read(input)?;
                    out(&prices::list(ctx.handle(), page, filter).await?)
                })
            },
        },
        ActionDef {
            name: "purchase.set_supplier_price",
            permission: "purchase.write",
            kind: ActionKind::Write,
            confirm: false,
            script_safe: false,
            summary: "Record what a supplier charges for a product, or correct that break",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let input: NewSupplierPrice = read(input)?;
                    out(&prices::set(&ctx, input).await?)
                })
            },
        },
        ActionDef {
            name: "purchase.blankets",
            permission: "purchase.read",
            kind: ActionKind::Read,
            confirm: false,
            script_safe: true,
            summary: "Blanket orders, newest first",
            personal: &[],
            handler: |ctx, _input| {
                Box::pin(async move {
                    let rows = blankets::list(ctx.handle()).await?;
                    Ok(serde_json::json!({ "rows": rows }))
                })
            },
        },
        ActionDef {
            name: "purchase.blanket",
            permission: "purchase.read",
            kind: ActionKind::Read,
            confirm: false,
            script_safe: true,
            summary: "One blanket order, its period and what is left of each product",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let at: ById = read(input)?;
                    out(&blankets::get(ctx.handle(), &at.id).await?)
                })
            },
        },
        ActionDef {
            name: "purchase.add_blanket",
            permission: "purchase.write",
            kind: ActionKind::Write,
            confirm: false,
            script_safe: false,
            summary: "Start a blanket order for a supplier over a period",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let input: NewBlanket = read(input)?;
                    out(&blankets::add(&ctx, input).await?)
                })
            },
        },
        ActionDef {
            name: "purchase.add_blanket_line",
            permission: "purchase.write",
            kind: ActionKind::Write,
            confirm: false,
            script_safe: false,
            summary: "Add a product, a price and a total quantity to a draft blanket order",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let input: NewBlanketLine = read(input)?;
                    out(&blankets::add_line(&ctx, input).await?)
                })
            },
        },
        ActionDef {
            name: "purchase.open_blanket",
            permission: "purchase.write",
            kind: ActionKind::Write,
            confirm: false,
            script_safe: false,
            summary: "Open a blanket order so a purchase line can take its price",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let at: At = read(input)?;
                    out(&blankets::open(&ctx, at).await?)
                })
            },
        },
        ActionDef {
            name: "purchase.close_blanket",
            permission: "purchase.write",
            kind: ActionKind::Write,
            confirm: false,
            script_safe: false,
            summary: "Close a blanket order so new purchase lines no longer draw it",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let at: At = read(input)?;
                    out(&blankets::close(&ctx, at).await?)
                })
            },
        },
        ActionDef {
            name: "purchase.post_intercompany",
            permission: "purchase.write",
            kind: ActionKind::Write,
            confirm: true,
            script_safe: false,
            summary: "Post an intercompany bill",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let at: At = read(input)?;
                    out(&intercompany::post(&ctx, at).await?)
                })
            },
        },
    ];
    defs.extend(matrix::definitions());
    defs
}
