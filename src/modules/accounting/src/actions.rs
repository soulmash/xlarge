//! What this module publishes (spec 027): the chart of accounts, the journal
//! and its periods. The registry turns each of these into an HTTP endpoint, an
//! entry in the API document, a tool an agent may call, and the action name a
//! button carries.

use rust_decimal::Decimal;
use serde::Deserialize;
use serde::Serialize;
use xlarge_platform::error::{AppError, Result};
use xlarge_platform::page::Page;
use xlarge_platform::registry::{ActionDef, ActionKind, SubjectDef};
use xlarge_platform::wire::read;

use crate::ledger;
use crate::model::{
    AccountChange, AccountFilter, ById, Closing, ExceptionGrant, LedgerKind, NewAccount,
    NewAdjustment, NewEntry, Reopening, Reversing, SealAsk, SimpleEntry,
};

/// A report that reads one ledger, VUK when the caller names none (spec 204).
#[derive(Deserialize, Default)]
struct LedgerAsk {
    #[serde(default)]
    ledger: LedgerKind,
}

fn out<T: Serialize>(value: &T) -> Result<serde_json::Value> {
    serde_json::to_value(value).map_err(|_| AppError::internal("action.bad_output"))
}

/// An answer that leads the client to a record's own screen next.
fn leading_to<T: Serialize>(value: &T, screen: &str, id: &str) -> Result<serde_json::Value> {
    let mut answer = out(value)?;
    answer["next"] = serde_json::json!({ "screen": screen, "about": { "id": id } });
    Ok(answer)
}

/// What each of this module's writes is about, for the chain (spec 008).
pub const SUBJECTS: &[SubjectDef] = &[
    SubjectDef {
        action: "accounting.set_kpi",
        kind: "kpi",
        id: "kpi",
    },
    SubjectDef {
        action: "accounting.add_account",
        kind: "account",
        id: "id",
    },
    SubjectDef {
        action: "accounting.update_account",
        kind: "account",
        id: "id",
    },
    SubjectDef {
        action: "accounting.add_entry",
        kind: "journal_entry",
        id: "id",
    },
    SubjectDef {
        action: "accounting.add_simple_entry",
        kind: "journal_entry",
        id: "id",
    },
    SubjectDef {
        action: "accounting.hold_entry",
        kind: "journal_draft",
        id: "id",
    },
    SubjectDef {
        action: "accounting.adjust",
        kind: "journal_entry",
        id: "id",
    },
    SubjectDef {
        action: "accounting.reverse",
        kind: "journal_entry",
        id: "id",
    },
    SubjectDef {
        action: "accounting.close_period",
        kind: "fiscal_period",
        id: "id",
    },
    SubjectDef {
        action: "accounting.reopen_period",
        kind: "fiscal_period",
        id: "id",
    },
    SubjectDef {
        action: "accounting.grant_exception",
        kind: "period_exception",
        id: "id",
    },
    SubjectDef {
        action: "accounting.add_deferral",
        kind: "deferral",
        id: "id",
    },
    SubjectDef {
        action: "accounting.add_analytic_plan",
        kind: "analytic_plan",
        id: "id",
    },
    SubjectDef {
        action: "accounting.add_analytic_account",
        kind: "analytic_account",
        id: "id",
    },
    SubjectDef {
        action: "accounting.set_distribution",
        kind: "analytic_distribution",
        id: "id",
    },
    SubjectDef {
        action: "accounting.add_analytic_model",
        kind: "analytic_model",
        id: "id",
    },
    SubjectDef {
        action: "accounting.add_budget",
        kind: "budget",
        id: "id",
    },
    SubjectDef {
        action: "accounting.update_budget",
        kind: "budget",
        id: "id",
    },
    SubjectDef {
        action: "accounting.archive_budget",
        kind: "budget",
        id: "id",
    },
    SubjectDef {
        action: "accounting.restore_budget",
        kind: "budget",
        id: "id",
    },
    SubjectDef {
        action: "accounting.add_budget_line",
        kind: "budget",
        id: "budget",
    },
    SubjectDef {
        action: "accounting.update_budget_line",
        kind: "budget_line",
        id: "id",
    },
];

pub fn definitions() -> Vec<ActionDef> {
    vec![
        ActionDef {
            name: "accounting.accounts",
            permission: "accounting.read",
            kind: ActionKind::Read,
            confirm: false,
            script_safe: true,
            summary: "A page of the chart of accounts by code; archived ones when asked",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let page: Page = read(input.clone())?;
                    let filter: AccountFilter = read(input)?;
                    out(&ledger::accounts(ctx.handle(), page, filter).await?)
                })
            },
        },
        ActionDef {
            name: "accounting.account",
            permission: "accounting.read",
            kind: ActionKind::Read,
            confirm: false,
            script_safe: true,
            summary: "One account of the chart",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let at: ById = read(input)?;
                    out(&ledger::account(ctx.handle(), &at.id).await?)
                })
            },
        },
        ActionDef {
            name: "accounting.add_account",
            permission: "accounting.admin",
            kind: ActionKind::Write,
            confirm: false,
            script_safe: false,
            summary: "An account added to the chart: its code, name and kind",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let input: NewAccount = read(input)?;
                    let made = ledger::add_account(&ctx, input).await?;
                    leading_to(&made, "screen:accounting.account", &made.id.clone())
                })
            },
        },
        ActionDef {
            name: "accounting.load_chart",
            permission: "accounting.admin",
            kind: ActionKind::Write,
            confirm: true,
            script_safe: false,
            summary: "Load the uniform chart: add every official account the workspace does not have; leave the rest",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let asked: crate::chart::ChartRequest = if input.is_null() {
                        crate::chart::ChartRequest::default()
                    } else {
                        read(input)?
                    };
                    let key = crate::chart::resolve(asked.template.as_deref())?;
                    let loaded = crate::chart::load(ctx.handle(), key).await?;
                    let answer = out(&loaded)?;
                    Ok(if loaded.added == 0 {
                        xlarge_platform::registry::unchanged(answer)
                    } else {
                        answer
                    })
                })
            },
        },
        ActionDef {
            name: "accounting.update_account",
            permission: "accounting.admin",
            kind: ActionKind::Write,
            confirm: false,
            script_safe: true,
            summary: "An account's name changed, or the account archived or restored",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let change: AccountChange = read(input)?;
                    ctx.remember(&ledger::account(ctx.handle(), &change.id).await?);
                    out(&ledger::update_account(&ctx, change).await?)
                })
            },
        },
        ActionDef {
            name: "accounting.entries",
            permission: "accounting.read",
            kind: ActionKind::Read,
            confirm: false,
            script_safe: true,
            summary: "A page of journal entries, newest first",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let ask: ledger::EntryAsk = read(input)?;
                    out(&ledger::entries_page_in_ledger(ctx.handle(), ask.page, ask.ledger).await?)
                })
            },
        },
        ActionDef {
            name: "accounting.entry",
            permission: "accounting.read",
            kind: ActionKind::Read,
            confirm: false,
            script_safe: true,
            summary: "One journal entry with its lines",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let at: ById = read(input)?;
                    out(&ledger::entry(ctx.handle(), &at.id).await?)
                })
            },
        },
        ActionDef {
            name: "accounting.add_entry",
            permission: "accounting.write",
            kind: ActionKind::Write,
            confirm: true,
            script_safe: false,
            summary: "A journal entry written by hand: balanced, whole, never changed afterwards",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let input: NewEntry = read(input)?;
                    let made = ledger::add_entry(&ctx, input).await?;
                    leading_to(&made, "screen:accounting.entry", &made.id.clone())
                })
            },
        },
        ActionDef {
            name: "accounting.add_simple_entry",
            permission: "accounting.write",
            kind: ActionKind::Write,
            confirm: true,
            script_safe: false,
            summary: "A journal entry of two lines: one account debited, one credited, by one amount",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let input: SimpleEntry = read(input)?;
                    let typed = serde_json::json!({
                        "debitAccount": input.debit_account,
                        "creditAccount": input.credit_account,
                        "amount": input.amount,
                        "partner": input.partner,
                    });
                    let made = ledger::add_simple_entry(&ctx, input).await?;
                    let mut answer =
                        leading_to(&made, "screen:accounting.entry", &made.id.clone())?;
                    // What was typed comes back under its own names, beside
                    // the entry it made.
                    for (key, value) in typed.as_object().into_iter().flatten() {
                        answer[key.as_str()] = value.clone();
                    }
                    Ok(answer)
                })
            },
        },
        ActionDef {
            name: "accounting.hold_entry",
            permission: "accounting.write",
            kind: ActionKind::Write,
            confirm: false,
            script_safe: false,
            summary: "Hold two lines until a future day; the daily job posts them then and numbers the entry",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let input: SimpleEntry = read(input)?;
                    out(&crate::autopost::hold_simple(&ctx, input).await?)
                })
            },
        },
        ActionDef {
            name: "accounting.autopost",
            permission: "accounting.write",
            kind: ActionKind::Write,
            confirm: true,
            script_safe: false,
            summary: "Post drafts, invoices and vendor bills whose day has arrived and that opted in",
            personal: &[],
            handler: |ctx, _input| {
                Box::pin(async move {
                    let ran = crate::autopost::run(&ctx).await?;
                    let answer = out(&ran)?;
                    Ok(if ran.drafts == 0 && ran.invoices == 0 && ran.bills == 0 {
                        xlarge_platform::registry::unchanged(answer)
                    } else {
                        answer
                    })
                })
            },
        },
        ActionDef {
            name: "accounting.adjust",
            permission: "accounting.write",
            kind: ActionKind::Write,
            confirm: true,
            script_safe: false,
            summary: "A balanced adjustment to one ledger of a base entry, with a reason and a retry key",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let input: NewAdjustment = read(input)?;
                    ctx.remember(&ledger::entry(ctx.handle(), &input.id).await?);
                    out(&ledger::adjust(&ctx, input).await?)
                })
            },
        },
        ActionDef {
            name: "accounting.reverse",
            permission: "accounting.write",
            kind: ActionKind::Write,
            confirm: true,
            script_safe: false,
            summary: "An entry reversed: every line mirrored in an open month, once",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let input: Reversing = read(input)?;
                    let reason = input.reason.clone();
                    let made = ledger::reverse(&ctx, input).await?;
                    let mut answer =
                        leading_to(&made, "screen:accounting.entry", &made.id.clone())?;
                    answer["reason"] = serde_json::json!(reason);
                    Ok(answer)
                })
            },
        },
        ActionDef {
            name: "accounting.profiles",
            permission: "accounting.read",
            kind: ActionKind::Read,
            confirm: false,
            script_safe: true,
            summary: "Which accounts each kind of document moves when it is posted",
            personal: &[],
            handler: |ctx, _input| {
                Box::pin(async move {
                    // One row a line, so a screen shows every account a
                    // profile moves.
                    let rows: Vec<serde_json::Value> = crate::posting::profiles(ctx.handle())
                        .await?
                        .into_iter()
                        .flat_map(|profile| {
                            profile.lines.into_iter().map(move |line| {
                                serde_json::json!({
                                    "id": format!("{}#{}", profile.id, line.position),
                                    "profile": profile.id,
                                    "position": line.position,
                                    "side": line.side,
                                    "amount": line.amount,
                                    "account": line.account,
                                    "partner": line.partner,
                                })
                            })
                        })
                        .collect();
                    Ok(serde_json::json!({ "rows": rows }))
                })
            },
        },
        ActionDef {
            name: "accounting.update_profile",
            permission: "accounting.admin",
            kind: ActionKind::Write,
            confirm: true,
            script_safe: false,
            summary: "One line of a posting profile sent to another account, from then on",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let change: crate::posting::ProfileChange = read(input)?;
                    let typed = serde_json::json!({ "position": change.position, "account": change.account });
                    ctx.remember(&crate::posting::profile(ctx.handle(), &change.id).await?);
                    let mut answer = out(&crate::posting::update_profile(&ctx, change).await?)?;
                    answer["position"] = typed["position"].clone();
                    answer["account"] = typed["account"].clone();
                    Ok(answer)
                })
            },
        },
        ActionDef {
            name: "accounting.post",
            permission: "accounting.write",
            kind: ActionKind::Write,
            confirm: true,
            script_safe: false,
            summary: "Post every issued invoice, payment and return not yet posted, once; reverse what was undone",
            personal: &[],
            handler: |ctx, _input| {
                Box::pin(async move {
                    let ran = crate::posting::run(&ctx).await?;
                    let answer = out(&ran)?;
                    // A run that wrote nothing is no change in the chain.
                    Ok(if ran.posted == 0 && ran.reversed == 0 {
                        xlarge_platform::registry::unchanged(answer)
                    } else {
                        answer
                    })
                })
            },
        },
        // Statements, worked out from the journal when they are read.
        ActionDef {
            name: "accounting.profitability",
            permission: "accounting.read",
            kind: ActionKind::Read,
            confirm: false,
            script_safe: true,
            summary: "What the business earned in a period: revenue, the cost of what was sold and the gross margin against the period before, by product and by customer",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let period = xlarge_platform::clock::Period::handed(
                        &input,
                        "this_month",
                        ctx.today().date,
                    )?;
                    let ask: LedgerAsk = read(input)?;
                    out(&crate::profit::profitability_in(&ctx, period, ask.ledger).await?)
                })
            },
        },
        ActionDef {
            name: "accounting.overview",
            permission: "accounting.read",
            kind: ActionKind::Read,
            confirm: false,
            script_safe: true,
            summary: "The ledger on the management overview: revenue, gross margin and what customers owe against the period before, and the workspace's own figures against their targets",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let period = xlarge_platform::clock::Period::handed(
                        &input,
                        "this_month",
                        ctx.today().date,
                    )?;
                    crate::profit::overview(&ctx, &period).await
                })
            },
        },
        ActionDef {
            name: "accounting.kpis",
            permission: "accounting.read",
            kind: ActionKind::Read,
            confirm: false,
            script_safe: true,
            summary: "The workspace's own figures, with their target and value for a month",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move { crate::kpi::list(&ctx, read(input)?).await })
            },
        },
        ActionDef {
            name: "accounting.add_kpi",
            permission: "accounting.admin",
            kind: ActionKind::Write,
            confirm: false,
            script_safe: false,
            summary: "Keep a figure of the workspace's own: its name, unit and whether more or less is better",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move { out(&crate::kpi::add(&ctx, read(input)?).await?) })
            },
        },
        ActionDef {
            name: "accounting.set_kpi",
            permission: "accounting.admin",
            kind: ActionKind::Write,
            confirm: false,
            script_safe: false,
            summary: "Set a figure's target or the value it reached for a month",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    // Answered under the name it was asked by, too.
                    let mut answer = out(&crate::kpi::set(&ctx, read(input)?).await?)?;
                    answer["kpi"] = answer["id"].clone();
                    Ok(answer)
                })
            },
        },
        ActionDef {
            name: "accounting.trial_balance",
            permission: "accounting.read",
            kind: ActionKind::Read,
            confirm: false,
            script_safe: true,
            summary: "Every account that moved in a range of days, its debits, credits and balance",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    out(&crate::statements::trial_balance(&ctx, read(input)?).await?)
                })
            },
        },
        ActionDef {
            name: "accounting.statutory_trial_balance",
            permission: "accounting.read",
            kind: ActionKind::Read,
            confirm: false,
            script_safe: true,
            summary: "The trial balance as statutory output: always VUK, whichever ledger a shared report query asks for",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    out(&crate::statements::statutory_trial_balance(&ctx, read(input)?).await?)
                })
            },
        },
        ActionDef {
            name: "accounting.consolidated_trial_balance",
            permission: "accounting.admin",
            kind: ActionKind::Read,
            confirm: false,
            script_safe: false,
            summary: "Every company's books in a range of days, one column per company and the total",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    out(&crate::statements::consolidated_trial_balance(&ctx, read(input)?).await?)
                })
            },
        },
        ActionDef {
            name: "accounting.balance_sheet",
            permission: "accounting.read",
            kind: ActionKind::Read,
            confirm: false,
            script_safe: true,
            summary: "What the workspace has and owes on a day, the year's result beside it",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    out(&crate::statements::balance_sheet(&ctx, read(input)?).await?)
                })
            },
        },
        ActionDef {
            name: "accounting.income_statement",
            permission: "accounting.read",
            kind: ActionKind::Read,
            confirm: false,
            script_safe: true,
            summary: "Income less expenses for a range of days",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    out(&crate::statements::income_statement(&ctx, read(input)?).await?)
                })
            },
        },
        ActionDef {
            name: "accounting.partner_statement",
            permission: "accounting.read",
            kind: ActionKind::Read,
            confirm: false,
            script_safe: true,
            summary: "A partner's movements in date order with a running balance, opening with what came before",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    out(&crate::statements::partner_statement(&ctx, read(input)?).await?)
                })
            },
        },
        ActionDef {
            name: "accounting.partner_balance",
            permission: "accounting.read",
            kind: ActionKind::Read,
            confirm: false,
            script_safe: true,
            summary: "A partner's balance today, from the journal",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let at: ById = read(input)?;
                    out(&crate::statements::partner_balance(&ctx, &at.id).await?)
                })
            },
        },
        ActionDef {
            name: "accounting.receivables",
            permission: "accounting.read",
            kind: ActionKind::Read,
            confirm: false,
            script_safe: true,
            summary: "What customers owe, from their balances in the journal",
            personal: &[],
            handler: |ctx, _input| {
                Box::pin(async move { out(&crate::statements::receivables(&ctx).await?) })
            },
        },
        ActionDef {
            name: "accounting.findings",
            permission: "accounting.read",
            kind: ActionKind::Read,
            confirm: false,
            script_safe: true,
            summary: "Documents and the journal compared: not posted, posted at another amount, waiting on a closed month",
            personal: &[],
            handler: |ctx, _input| {
                Box::pin(async move {
                    let rows = crate::check::findings(&ctx).await?;
                    Ok(serde_json::json!({ "rows": rows }))
                })
            },
        },
        ActionDef {
            name: "accounting.check",
            permission: "accounting.write",
            kind: ActionKind::Write,
            confirm: false,
            script_safe: false,
            summary: "Compare documents and the journal, and tell the owner and the accountant of errors",
            personal: &[],
            handler: |ctx, _input| {
                Box::pin(async move {
                    let checked = crate::check::check(&ctx).await?;
                    Ok(xlarge_platform::registry::unchanged(out(&checked)?))
                })
            },
        },
        ActionDef {
            name: "accounting.periods",
            permission: "accounting.read",
            kind: ActionKind::Read,
            confirm: false,
            script_safe: true,
            summary: "The months with entries, and whether each is open or closed",
            personal: &[],
            handler: |ctx, _input| {
                Box::pin(async move {
                    let periods = ledger::periods(&ctx).await?;
                    Ok(serde_json::json!({ "rows": periods }))
                })
            },
        },
        ActionDef {
            name: "accounting.close_period",
            permission: "accounting.admin",
            kind: ActionKind::Write,
            confirm: true,
            script_safe: false,
            summary: "A month closed by the owner: nothing more is posted into it",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let input: Closing = read(input)?;
                    out(&ledger::close(&ctx, input).await?)
                })
            },
        },
        ActionDef {
            name: "accounting.reopen_period",
            permission: "accounting.admin",
            kind: ActionKind::Write,
            confirm: true,
            script_safe: false,
            summary: "A closed month opened again by the owner, with a reason",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let input: Reopening = read(input)?;
                    out(&ledger::reopen(&ctx, input).await?)
                })
            },
        },
        ActionDef {
            name: "accounting.exceptions",
            permission: "accounting.read",
            kind: ActionKind::Read,
            confirm: false,
            script_safe: true,
            summary: "Lock exceptions: one person, one month, until a date",
            personal: &[],
            handler: |ctx, _input| {
                Box::pin(async move {
                    let rows = ledger::exceptions(ctx.handle()).await?;
                    Ok(serde_json::json!({ "rows": rows }))
                })
            },
        },
        ActionDef {
            name: "accounting.grant_exception",
            permission: "accounting.admin",
            kind: ActionKind::Write,
            confirm: true,
            script_safe: false,
            summary: "The owner grants one person a closed month, until a date, and the grant is kept",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let input: ExceptionGrant = read(input)?;
                    out(&ledger::grant_exception(&ctx, input).await?)
                })
            },
        },
        ActionDef {
            name: "accounting.check_seal",
            permission: "accounting.read",
            kind: ActionKind::Read,
            confirm: false,
            script_safe: true,
            summary: "Walk one journal's inalterability hash and say where the chain breaks",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let input: SealAsk = read(input)?;
                    let report = ledger::check_seal(&ctx, input).await?;
                    if !report.ok {
                        return Err(AppError::new("accounting.seal_broken")
                            .with("number", report.broken.unwrap_or_default()));
                    }
                    out(&report)
                })
            },
        },
        ActionDef {
            name: "accounting.payables",
            permission: "accounting.read",
            kind: ActionKind::Read,
            confirm: false,
            script_safe: true,
            summary: "What suppliers are owed, from their balances in the journal",
            personal: &[],
            handler: |ctx, _input| {
                Box::pin(async move { out(&crate::statements::payables(&ctx).await?) })
            },
        },
        ActionDef {
            name: "accounting.analytic_plans",
            permission: "accounting.read",
            kind: ActionKind::Read,
            confirm: false,
            script_safe: true,
            summary: "Analytic plans and the accounts on them",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let page: Page = read(input)?;
                    let query = page.searched().map(str::to_string);
                    let mut rows = crate::analytic::plans(ctx.handle()).await?;
                    rows.retain(|plan| {
                        crate::analytic::named(query.as_deref(), &plan.code, &plan.name)
                    });
                    Ok(serde_json::json!({ "rows": rows }))
                })
            },
        },
        ActionDef {
            name: "accounting.add_analytic_plan",
            permission: "accounting.admin",
            kind: ActionKind::Write,
            confirm: false,
            script_safe: false,
            summary: "An analytic plan added: its code and name",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let input: crate::analytic::NewPlan = read(input)?;
                    out(&crate::analytic::add_plan(&ctx, input).await?)
                })
            },
        },
        ActionDef {
            name: "accounting.add_analytic_account",
            permission: "accounting.admin",
            kind: ActionKind::Write,
            confirm: false,
            script_safe: false,
            summary: "An analytic account added on a plan",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let input: crate::analytic::NewAnalyticAccount = read(input)?;
                    out(&crate::analytic::add_account(&ctx, input).await?)
                })
            },
        },
        ActionDef {
            name: "accounting.set_distribution",
            permission: "accounting.write",
            kind: ActionKind::Write,
            confirm: false,
            script_safe: false,
            summary: "An analytic distribution on a document line, shares adding to 100",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    // The invoice form sends the invoice id and one account.
                    // A caller that already names the document and the shares
                    // is unchanged. Extra keys from the screen are ignored.
                    #[derive(Deserialize)]
                    #[serde(rename_all = "camelCase")]
                    struct Asked {
                        #[serde(default)]
                        document: Option<String>,
                        #[serde(default)]
                        id: Option<String>,
                        #[serde(default)]
                        line: Option<String>,
                        #[serde(
                            default,
                            deserialize_with = "xlarge_platform::wire::optional_whole"
                        )]
                        base_kurus: Option<i64>,
                        #[serde(default)]
                        account: Option<String>,
                        #[serde(default)]
                        percent: Option<Decimal>,
                        #[serde(default)]
                        shares: Vec<crate::analytic::ShareInput>,
                    }
                    let asked: Asked = read(input)?;
                    let document = match asked
                        .document
                        .map(|text| text.trim().to_string())
                        .filter(|text| !text.is_empty())
                    {
                        Some(document) => document,
                        None => match asked
                            .id
                            .map(|text| text.trim().to_string())
                            .filter(|text| !text.is_empty())
                        {
                            Some(id) => format!("invoice:{id}"),
                            None => {
                                return Err(AppError::new("field.required").on_field("document"));
                            }
                        },
                    };
                    let line = asked
                        .line
                        .map(|text| text.trim().to_string())
                        .filter(|text| !text.is_empty())
                        .unwrap_or_else(|| "1".to_string());
                    let base_kurus = asked
                        .base_kurus
                        .ok_or_else(|| AppError::new("field.required").on_field("baseKurus"))?;
                    let shares = if !asked.shares.is_empty() {
                        asked.shares
                    } else {
                        vec![crate::analytic::ShareInput {
                            account: asked.account.unwrap_or_default(),
                            percent: asked.percent.unwrap_or(Decimal::from(100)),
                        }]
                    };
                    if shares.iter().any(|share| share.account.trim().is_empty()) {
                        return Err(AppError::new("field.required").on_field("account"));
                    }
                    let stored = crate::analytic::set_distribution(
                        &ctx,
                        crate::analytic::NewDistribution {
                            document,
                            line,
                            base_kurus,
                            shares,
                        },
                    )
                    .await?;
                    out(&stored)
                })
            },
        },
        ActionDef {
            name: "accounting.analytic_accounts",
            permission: "accounting.read",
            kind: ActionKind::Read,
            confirm: false,
            script_safe: true,
            summary: "Analytic accounts, one row each, for a picker and a list",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let page: Page = read(input)?;
                    let query = page.searched().map(str::to_string);
                    let plans = crate::analytic::plans(ctx.handle()).await?;
                    let rows: Vec<_> = plans
                        .into_iter()
                        .flat_map(|plan| plan.accounts)
                        .filter(|account| {
                            crate::analytic::named(query.as_deref(), &account.code, &account.name)
                        })
                        .collect();
                    Ok(serde_json::json!({ "rows": rows }))
                })
            },
        },
        ActionDef {
            name: "accounting.add_analytic_model",
            permission: "accounting.write",
            kind: ActionKind::Write,
            confirm: false,
            script_safe: false,
            summary: "An analytic model: shares for one ledger account, or for every line",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let input: crate::analytic::NewModel = read(input)?;
                    out(&crate::analytic::add_model(&ctx, input).await?)
                })
            },
        },
        ActionDef {
            name: "accounting.deferrals",
            permission: "accounting.read",
            kind: ActionKind::Read,
            confirm: false,
            script_safe: true,
            summary: "Lines spread over months, earliest first",
            personal: &[],
            handler: |ctx, _input| {
                Box::pin(async move {
                    let rows = crate::deferral::list(ctx.handle()).await?;
                    Ok(serde_json::json!({ "rows": rows }))
                })
            },
        },
        ActionDef {
            name: "accounting.add_deferral",
            permission: "accounting.write",
            kind: ActionKind::Write,
            confirm: true,
            script_safe: false,
            summary: "Spread one income or expense line over months; each month is posted when it arrives",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let input: crate::deferral::NewDeferral = read(input)?;
                    out(&crate::deferral::add(&ctx, input).await?)
                })
            },
        },
        ActionDef {
            name: "accounting.recognize_deferrals",
            permission: "accounting.write",
            kind: ActionKind::Write,
            confirm: true,
            script_safe: false,
            summary: "Post every deferral month that has arrived by a day and was not posted yet",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let input: crate::deferral::RecognizeAsk = read(input)?;
                    out(&crate::deferral::recognize(&ctx, input).await?)
                })
            },
        },
        ActionDef {
            name: "accounting.analytic_report",
            permission: "accounting.read",
            kind: ActionKind::Read,
            confirm: false,
            script_safe: true,
            summary: "Analytic minor units by account and period",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let query: crate::analytic::ReportQuery = if input.is_null() {
                        crate::analytic::ReportQuery::default()
                    } else {
                        read(input)?
                    };
                    let ledger = query.ledger;
                    let rows = crate::analytic::report(&ctx, query).await?;
                    Ok(serde_json::json!({ "ledger": ledger, "rows": rows }))
                })
            },
        },
        // Period budgets: a line watches an account, maybe a cost centre, over
        // the header's days; the actuals are read from the journal beside the
        // amount, and a `block` budget refuses the entry that would pass it.
        ActionDef {
            name: "accounting.budgets",
            permission: "accounting.read",
            kind: ActionKind::Read,
            confirm: false,
            script_safe: true,
            summary: "Every budget line with the actuals read against its amount",
            personal: &[],
            handler: |ctx, input| Box::pin(async move { crate::budget::answer(&ctx, input).await }),
        },
        ActionDef {
            name: "accounting.add_budget",
            permission: "accounting.admin",
            kind: ActionKind::Write,
            confirm: false,
            script_safe: false,
            summary: "A period budget: its name, its first and last day, and whether exceeding it warns or refuses the entry",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move { out(&crate::budget::add(&ctx, read(input)?).await?) })
            },
        },
        ActionDef {
            name: "accounting.update_budget",
            permission: "accounting.admin",
            kind: ActionKind::Write,
            confirm: false,
            script_safe: false,
            summary: "A budget's name, days or answer changed",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let change: crate::budget::BudgetChange = read(input)?;
                    ctx.remember(&crate::budget::one(ctx.handle(), &change.id).await?);
                    out(&crate::budget::update(&ctx, change).await?)
                })
            },
        },
        ActionDef {
            name: "accounting.archive_budget",
            permission: "accounting.admin",
            kind: ActionKind::Write,
            confirm: true,
            script_safe: false,
            summary: "Put a budget away: out of every list, its lines stop watching",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let at: crate::budget::At = read(input)?;
                    ctx.remember(&crate::budget::one(ctx.handle(), &at.id).await?);
                    out(&crate::budget::archive(&ctx, &at).await?)
                })
            },
        },
        ActionDef {
            name: "accounting.restore_budget",
            permission: "accounting.admin",
            kind: ActionKind::Write,
            confirm: false,
            script_safe: false,
            summary: "Bring a budget back",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let at: crate::budget::At = read(input)?;
                    ctx.remember(&crate::budget::one(ctx.handle(), &at.id).await?);
                    out(&crate::budget::restore(&ctx, &at).await?)
                })
            },
        },
        ActionDef {
            name: "accounting.add_budget_line",
            permission: "accounting.admin",
            kind: ActionKind::Write,
            confirm: false,
            script_safe: false,
            summary: "A budget line: the account, maybe the cost centre, and the amount for the period",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move { out(&crate::budget::add_line(&ctx, read(input)?).await?) })
            },
        },
        ActionDef {
            name: "accounting.update_budget_line",
            permission: "accounting.admin",
            kind: ActionKind::Write,
            confirm: false,
            script_safe: false,
            summary: "A budget line's amount changed",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move { out(&crate::budget::update_line(&ctx, read(input)?).await?) })
            },
        },
    ]
}
