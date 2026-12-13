//! Reconciliation rules (spec 178): a description, an amount, or both, name
//! the ledger account and the partner a statement line belongs to.
//!
//! A rule proposes. A person confirms. The confirmation is the record of that
//! choice. It does not post a payment: the invoice match already does, and a
//! second posting of the same line would count the money twice.

use std::sync::atomic::{AtomicBool, Ordering};

use rust_decimal::Decimal;
use xlarge_platform::company::{self, READ_IN};
use xlarge_platform::context::Ctx;
use xlarge_platform::db::Handle;
use xlarge_platform::error::{AppError, Result};
use xlarge_platform::ids;
use xlarge_platform::import::fold;

use crate::banking::{self, tidy};

static OVERLAP: AtomicBool = AtomicBool::new(false);

/// Lets two confirms meet the unique line, for the race test.
pub fn overlap_for_test(on: bool) {
    OVERLAP.store(on, Ordering::SeqCst);
}

async fn overlap() {
    if !OVERLAP.load(Ordering::SeqCst) {
        return;
    }
    let mut pending = true;
    std::future::poll_fn(move |cx| {
        if pending {
            pending = false;
            cx.waker().wake_by_ref();
            std::task::Poll::Pending
        } else {
            std::task::Poll::Ready(())
        }
    })
    .await;
}
use crate::model::{Line, NewRule, ReconcileRule, Reconciliation, RuleChange, RuleProposal};

const FIELDS: &str = "record::id(id) AS id, \
     record::id(company ?? type::record('company', 'the')) AS company, \
     name, text, amount, direction, account, \
     IF partner = NONE THEN NONE ELSE record::id(partner) END AS partner, \
     IF partner = NONE THEN NONE ELSE partner.name END AS partner_name, \
     archived, version";

const CONFIRMED: &str = "record::id(id) AS id, \
     record::id(company ?? type::record('company', 'the')) AS company, \
     record::id(line) AS line, \
     record::id(rule) AS rule, account, \
     IF partner = NONE THEN NONE ELSE record::id(partner) END AS partner, \
     IF partner = NONE THEN NONE ELSE partner.name END AS partner_name, \
     fn::who(confirmed_by) AS confirmed_by, version";

pub async fn list(handle: &Handle) -> Result<Vec<ReconcileRule>> {
    let (open, companies) = company::bound(handle);
    let mut response = handle
        .company_read()
        .conn()
        .query(format!(
            "SELECT {FIELDS} FROM bank_reconcile_rule WHERE archived = false AND {READ_IN} ORDER BY name"
        ))
        .bind(("xl_open", open))
        .bind(("xl_companies", companies))
        .await
        .map_err(AppError::from)?;
    response.take(0).map_err(AppError::from)
}

pub async fn add(ctx: &Ctx, input: NewRule) -> Result<ReconcileRule> {
    let handle = ctx.handle();
    let (name, text, amount, direction, account, partner) = checked(handle, &input).await?;
    let id = ids::new_id();
    let company = company::write_company(handle, None)?;
    handle
        .guarded(
            "CREATE type::record('bank_reconcile_rule', $id) SET
                 company = type::record('company', $company),
                 name = $name, text = $text ?? NONE,
                 amount = IF ($amount ?? NONE) = NONE THEN NONE ELSE type::decimal($amount) END,
                 direction = $direction ?? NONE, account = $account,
                 partner = IF ($partner ?? NONE) = NONE THEN NONE
                           ELSE type::record('partner', $partner) END;",
        )
        .bind("id", id.clone())
        .bind("company", company)
        .bind("name", name)
        .bind("text", text)
        .bind("amount", amount.map(|amount| amount.to_string()))
        .bind("direction", direction)
        .bind("account", account)
        .bind("partner", partner)
        .run()
        .await?;
    get(handle, &id).await
}

pub async fn update(ctx: &Ctx, change: RuleChange) -> Result<ReconcileRule> {
    let handle = ctx.handle();
    let was = get(handle, &change.id).await?;
    if was.version != change.version {
        return Err(AppError::conflict("bank.stale").on_field("version"));
    }
    let (name, text, amount, direction, account, partner) = checked(
        handle,
        &NewRule {
            name: change.name,
            text: change.text,
            amount: change.amount,
            direction: change.direction,
            account: change.account,
            partner: change.partner,
        },
    )
    .await?;
    let (open, companies) = company::bound(handle);
    handle
        .guarded(format!(
            "LET $changed = (UPDATE type::record('bank_reconcile_rule', $id) SET
                 name = $name, text = $text ?? NONE,
                 amount = IF ($amount ?? NONE) = NONE THEN NONE ELSE type::decimal($amount) END,
                 direction = $direction ?? NONE, account = $account,
                 partner = IF ($partner ?? NONE) = NONE THEN NONE
                           ELSE type::record('partner', $partner) END,
                 archived = $archived, version = version + 1
             WHERE version = $version AND {READ_IN} RETURN VALUE id);
             IF array::len($changed) = 0 {{ THROW '{{\"code\":\"bank.stale\",\"field\":\"version\"}}' }};"
        ))
        .bind("xl_open", open)
        .bind("xl_companies", companies)
        .bind("id", was.id.clone())
        .bind("name", name)
        .bind("text", text)
        .bind("amount", amount.map(|amount| amount.to_string()))
        .bind("direction", direction)
        .bind("account", account)
        .bind("partner", partner)
        .bind("archived", change.archived)
        .bind("version", change.version)
        .run()
        .await?;
    get(handle, &was.id).await
}

/// The rules an open line fits, the most specific first. Nothing is stored:
/// the list is worked out when it is asked.
pub async fn proposals(ctx: &Ctx, line_id: &str) -> Result<Vec<RuleProposal>> {
    let found = banking::line(ctx.handle(), line_id).await?;
    if found.state != "open" {
        return Ok(Vec::new());
    }
    let rules = list(ctx.handle()).await?;
    let mut fits: Vec<ReconcileRule> = rules
        .into_iter()
        .filter(|rule| fits_rule(&found, rule))
        .collect();
    fits.sort_by(|a, b| specific(b).cmp(&specific(a)).then(a.name.cmp(&b.name)));
    Ok(fits
        .into_iter()
        .map(|rule| RuleProposal {
            id: format!("{}#{}", found.id, rule.id),
            line: found.id.clone(),
            rule: rule.id,
            name: rule.name,
            account: rule.account,
            partner: rule.partner,
            partner_name: rule.partner_name,
        })
        .collect())
}

/// The person confirms one proposal. The same proposal again is the row
/// already written. A different rule for a line that already has a
/// confirmation is refused. The line stays open for an invoice match: this
/// does not post.
pub async fn confirm(ctx: &Ctx, proposal: &str, version: i64) -> Result<Reconciliation> {
    let handle = ctx.handle();
    let (line_id, rule_id) = proposal
        .split_once('#')
        .ok_or_else(|| AppError::not_found("bank.no_such_rule").on_field("id"))?;
    let found = banking::line(handle, line_id).await?;
    if found.version != version {
        return Err(AppError::conflict("bank.stale").on_field("version"));
    }
    if found.state != "open" {
        return Err(AppError::new("bank.line_not_open").on_field("state"));
    }
    let rule = get(handle, rule_id).await?;
    if rule.archived || !fits_rule(&found, &rule) {
        return Err(AppError::new("bank.rule_does_not_fit").on_field("id"));
    }
    if let Some(existing) = confirmed_for(handle, &found.id).await? {
        if existing.rule == rule.id {
            return Ok(existing);
        }
        return Err(AppError::conflict("bank.rule_already_confirmed").on_field("id"));
    }
    let id = ids::new_id();
    // The match takes the line's company. The rule was already the same
    // company's, or it would not have fitted (spec 189).
    let company = company::write_company(handle, Some(&found.company))?;
    overlap().await;
    // The open check and the version the person saw are this statement.
    // Two confirms that both passed the read meet on the unique line.
    let written = handle
        .guarded(
            r#"LET $row = (SELECT state, version FROM type::record('bank_line', $line))[0];
             IF $row.version != $version { THROW '{"code":"bank.stale","field":"version"}' };
             IF $row.state != 'open' { THROW '{"code":"bank.line_not_open","field":"state"}' };
             CREATE type::record('bank_reconciliation', $id) SET
                 company = type::record('company', $company),
                 line = type::record('bank_line', $line),
                 rule = type::record('bank_reconcile_rule', $rule),
                 account = $account,
                 partner = IF ($partner ?? NONE) = NONE THEN NONE
                           ELSE type::record('partner', $partner) END,
                 confirmed_by = $by;"#,
        )
        .bind("id", id.clone())
        .bind("company", company)
        .bind("line", found.id.clone())
        .bind("rule", rule.id.clone())
        .bind("account", rule.account.clone())
        .bind("partner", rule.partner.clone())
        .bind("by", ctx.principal().user.clone())
        .bind("version", version)
        .run()
        .await;
    if let Err(err) = written {
        if err.code == "db.duplicate" || err.code == "db.conflict" {
            return Err(AppError::conflict("bank.rule_already_confirmed").on_field("id"));
        }
        return Err(err);
    }
    confirmation(handle, &id).await
}

async fn get(handle: &Handle, id: &str) -> Result<ReconcileRule> {
    let (open, companies) = company::bound(handle);
    let mut response = handle
        .company_read()
        .conn()
        .query(format!(
            "SELECT {FIELDS} FROM type::record('bank_reconcile_rule', $id) WHERE {READ_IN}"
        ))
        .bind(("id", id.trim().to_string()))
        .bind(("xl_open", open))
        .bind(("xl_companies", companies))
        .await
        .map_err(AppError::from)?;
    let found: Option<ReconcileRule> = response.take(0).map_err(AppError::from)?;
    found.ok_or_else(|| AppError::not_found("bank.no_such_rule").on_field("id"))
}

async fn confirmation(handle: &Handle, id: &str) -> Result<Reconciliation> {
    let (open, companies) = company::bound(handle);
    let mut response = handle
        .company_read()
        .conn()
        .query(format!(
            "SELECT {CONFIRMED} FROM type::record('bank_reconciliation', $id) WHERE {READ_IN}"
        ))
        .bind(("id", id.trim().to_string()))
        .bind(("xl_open", open))
        .bind(("xl_companies", companies))
        .await
        .map_err(AppError::from)?;
    let found: Option<Reconciliation> = response.take(0).map_err(AppError::from)?;
    found.ok_or_else(|| AppError::internal("bank.no_such_reconciliation"))
}

async fn confirmed_for(handle: &Handle, line: &str) -> Result<Option<Reconciliation>> {
    let (open, companies) = company::bound(handle);
    let mut response = handle
        .company_read()
        .conn()
        .query(format!(
            "SELECT {CONFIRMED} FROM bank_reconciliation
             WHERE line = type::record('bank_line', $line) AND {READ_IN} LIMIT 1"
        ))
        .bind(("line", line.to_string()))
        .bind(("xl_open", open))
        .bind(("xl_companies", companies))
        .await
        .map_err(AppError::from)?;
    let found: Vec<Reconciliation> = response.take(0).map_err(AppError::from)?;
    Ok(found.into_iter().next())
}

async fn checked(
    handle: &Handle,
    input: &NewRule,
) -> Result<(
    String,
    Option<String>,
    Option<Decimal>,
    Option<String>,
    String,
    Option<String>,
)> {
    let name = tidy(Some(input.name.clone())).unwrap_or_default();
    if name.is_empty() || name.chars().count() > 80 {
        return Err(AppError::new("bank.rule_name").on_field("name"));
    }
    let text = tidy(input.text.clone()).filter(|text| text.chars().count() <= 200);
    if input
        .text
        .as_ref()
        .is_some_and(|text| !text.trim().is_empty() && text.trim().chars().count() > 200)
    {
        return Err(AppError::new("bank.rule_text").on_field("text"));
    }
    let amount = input.amount;
    if amount.is_some_and(|amount| amount <= Decimal::ZERO) {
        return Err(AppError::new("bank.amount_is_nought").on_field("amount"));
    }
    let direction = match tidy(input.direction.clone()).as_deref() {
        None => None,
        Some("in") => Some("in".to_string()),
        Some("out") => Some("out".to_string()),
        Some(_) => return Err(AppError::new("bank.no_such_direction").on_field("direction")),
    };
    if text.is_none() && amount.is_none() {
        return Err(AppError::new("bank.rule_needs_a_mark").on_field("text"));
    }
    let account = input.account.trim().to_ascii_uppercase();
    if !xlarge_module_accounting::published::account_in_use(handle, &account).await? {
        return Err(AppError::not_found("bank.no_such_ledger_account")
            .with("code", &account)
            .on_field("account"));
    }
    let partner = match tidy(input.partner.clone()) {
        Some(partner) => {
            if xlarge_module_partners::published::kind_of(handle, &partner)
                .await?
                .is_none()
            {
                return Err(AppError::not_found("bank.no_such_partner").on_field("partner"));
            }
            Some(partner)
        }
        None => None,
    };
    Ok((name, text, amount, direction, account, partner))
}

fn fits_rule(line: &Line, rule: &ReconcileRule) -> bool {
    // A rule of one company never matches a line of another (spec 189).
    if rule.archived || rule.company != line.company {
        return false;
    }
    if let Some(direction) = &rule.direction
        && direction != &line.direction
    {
        return false;
    }
    if let Some(amount) = rule.amount
        && amount != line.amount
    {
        return false;
    }
    if let Some(text) = &rule.text {
        let wanted = fold(text);
        if wanted.is_empty() || !fold(&line.description).contains(&wanted) {
            return false;
        }
    }
    true
}

/// Both a text and an amount outrank either one; a longer text outranks a
/// shorter one.
fn specific(rule: &ReconcileRule) -> (u8, usize) {
    let text = rule.text.as_ref().map(|text| fold(text).len()).unwrap_or(0);
    let marks = u8::from(text > 0) + u8::from(rule.amount.is_some());
    (marks, text)
}
