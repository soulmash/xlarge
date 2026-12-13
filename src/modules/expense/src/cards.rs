//! Company cards (spec 178): a card the workspace pays with, and the claim it
//! paid. The account the card settles against is where the payment goes, never
//! the person's own cash.

use xlarge_platform::company::{self, READ_IN};
use xlarge_platform::context::Ctx;
use xlarge_platform::db::Handle;
use xlarge_platform::error::{AppError, Result};
use xlarge_platform::ids;
use xlarge_platform::wire::tidy;

use crate::categories;
use crate::claims;
use crate::model::{Card, CardOnClaim, Claim, NewCard};

const FIELDS: &str = "record::id(id) AS id, name, account, last_four, archived, version";

pub async fn list(handle: &Handle) -> Result<Vec<Card>> {
    let mut found = handle
        .conn()
        .query(format!("SELECT {FIELDS} FROM expense_card ORDER BY name"))
        .await
        .map_err(AppError::from)?;
    found.take(0).map_err(AppError::from)
}

/// A card by its id or its name.
pub async fn named(handle: &Handle, named: &str) -> Result<Card> {
    let named = named.trim().trim_start_matches("expense_card:");
    list(handle)
        .await?
        .into_iter()
        .find(|card| card.id == named || card.name.eq_ignore_ascii_case(named))
        .ok_or_else(|| AppError::not_found("expense.no_such_card").on_field("card"))
}

pub async fn add(ctx: &Ctx, input: NewCard) -> Result<Card> {
    let name = tidy(Some(input.name))
        .ok_or_else(|| AppError::new("expense.card_name_needed").on_field("name"))?;
    let account = tidy(input.account).unwrap_or_else(|| "102".to_string());
    categories::an_account(&account, "account")?;
    let last_four = match tidy(input.last_four) {
        Some(four) if four.chars().count() == 4 && four.chars().all(|ch| ch.is_ascii_digit()) => {
            Some(four)
        }
        Some(_) => return Err(AppError::new("expense.bad_last_four").on_field("lastFour")),
        None => None,
    };
    let id = ids::new_id();
    ctx.handle()
        .guarded(
            "IF count(SELECT VALUE id FROM expense_card
                 WHERE name = string::trim($name)) > 0 {
                 THROW '{\"code\":\"expense.card_taken\",\"field\":\"name\"}'
             };
             CREATE type::record('expense_card', $id) SET name = $name, account = $account,
                 last_four = $last_four ?? NONE;",
        )
        .bind("id", &id)
        .bind("name", name)
        .bind("account", account)
        .bind("last_four", last_four)
        .run()
        .await?;
    named(ctx.handle(), &id).await
}

/// Put a draft claim on a card, or take it off one (an empty card clears it).
pub async fn set_on_claim(ctx: &Ctx, input: CardOnClaim) -> Result<Claim> {
    let was = claims::row(ctx.handle(), &input.id).await?;
    claims::may_change(ctx, &was)?;
    let card = match tidy(input.card) {
        Some(asked) => Some(named(ctx.handle(), &asked).await?.id),
        None => None,
    };
    let (open, companies) = company::bound(ctx.handle());
    ctx.handle()
        .guarded(format!(
            "LET $moved = (UPDATE type::record('expense_claim', $id) SET
                 card = IF $card = NONE THEN NONE ELSE type::record('expense_card', $card) END,
                 version = version + 1
                 WHERE version = $version AND state = 'draft' AND {READ_IN} RETURN VALUE id);
             IF array::len($moved) = 0 {{ THROW '{{\"code\":\"expense.stale\",\"field\":\"version\"}}' }};"
        ))
        .bind("xl_open", open)
        .bind("xl_companies", companies)
        .bind("id", &was.id)
        .bind("version", input.version)
        .bind("card", card)
        .run()
        .await?;
    claims::claim(ctx, &was.id).await
}
