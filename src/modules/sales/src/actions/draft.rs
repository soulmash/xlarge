use xlarge_platform::company::{self, READ_IN};
use xlarge_platform::context::Ctx;
use xlarge_platform::db::Handle;
use xlarge_platform::error::{AppError, Result};
use xlarge_platform::{ids, series};

use crate::model::{NewQuote, Quote, QuoteChange, QuoteRow};

use super::{SERIES, base_of, currency_named, customer_named, day_named, get, row, tidy};

/// A new draft quote for a customer, numbered from the workspace's series in
/// the same transaction that writes it, so a refused one takes its number back.
pub async fn create(ctx: &Ctx, input: NewQuote) -> Result<Quote> {
    let by = ctx.principal().user.clone();
    write_draft(ctx, input, &by, None, None).await
}

/// A draft whose `created_by` is a person this workspace has, rather than
/// whoever is holding the call. The stage robot writes the draft as the
/// deal's salesperson (spec 174): the script's own name is not an account.
pub(crate) async fn create_as(ctx: &Ctx, input: NewQuote, by: &str) -> Result<Quote> {
    write_draft(ctx, input, by, None, None).await
}

/// The draft named by `key`, created once. The same key returns that draft
/// and writes nothing, so a caller that died after the draft and before it
/// could remember the id finds this one (design rule 8).
pub(crate) async fn create_keyed(
    ctx: &Ctx,
    input: NewQuote,
    by: &str,
    key: &str,
    company: &str,
) -> Result<Quote> {
    write_draft(ctx, input, by, Some(key), Some(company)).await
}

/// The quote's id when that record is already there.
pub async fn id_if_any(handle: &Handle, id: &str) -> Result<Option<String>> {
    match row(handle, id).await {
        Ok(found) => Ok(Some(found.id)),
        Err(err) if err.code == "sales.quote_not_found" => Ok(None),
        Err(err) => Err(err),
    }
}

async fn write_draft(
    ctx: &Ctx,
    input: NewQuote,
    by: &str,
    key: Option<&str>,
    asked_company: Option<&str>,
) -> Result<Quote> {
    let handle = ctx.handle();
    if let Some(key) = key
        && let Some(found) = id_if_any(handle, key).await?
    {
        return get(handle, &found).await;
    }
    let partner = customer_named(handle, &input.partner).await?;
    let base = base_of(ctx).await?;
    let currency = currency_named(handle, input.currency.as_deref(), &base).await?;
    let valid_until = day_named(input.valid_until.as_deref(), "validUntil")?;
    let prepayment_percent = crate::prepay::checked(input.prepayment_percent)?;
    let company = company::write_company(handle, asked_company)?;
    let series_key = company::series_key(SERIES, &company);
    series::ensure(
        handle,
        series::NewSeries {
            key: series_key.clone(),
            prefix: "TKF-".into(),
            padding: 4,
            reset: series::Reset::Yearly,
            show_period: true,
        },
    )
    .await?;
    let period = series::period_now(handle, &series_key, ctx.timezone()).await?;
    let take = series::taking(&series_key, &period, "code")?;
    let _one_at_a_time = series::hold(handle).await;
    let id = key.map(str::to_string).unwrap_or_else(ids::new_id);
    let written = handle
        .guarded(format!(
            "{take}
             CREATE type::record('quote', $id) SET
                 company = type::record('company', $company),
                 code = $code, revision = 0,
                 partner = type::record('partner', $partner),
                 currency = $currency, valid_until = $valid_until ?? NONE,
                 note = $note ?? NONE, prepayment_percent = $percent ?? NONE,
                 created_by = type::record('app_user', $by);"
        ))
        .bind("company", company)
        .bind("id", id.clone())
        .bind("partner", partner)
        .bind("currency", currency)
        .bind("valid_until", valid_until)
        .bind("note", tidy(input.note))
        .bind("percent", prepayment_percent)
        .bind("by", by.to_string())
        .run()
        .await;
    match written {
        Err(err) if err.code == "db.duplicate" && key.is_some() => get(handle, &id).await,
        other => {
            other?;
            get(handle, &id).await
        }
    }
}

/// Refused unless the quote is a draft, in words, before the database says
/// the same thing in its own.
pub(crate) fn a_draft(row: &QuoteRow) -> Result<()> {
    if row.state == "draft" {
        Ok(())
    } else {
        Err(AppError::new("sales.quote_not_draft")
            .with("state", format!("sales.quote_state.{}", row.state))
            .on_field("state"))
    }
}

/// Change what was mentioned on a draft quote, at the version read.
pub async fn update(ctx: &Ctx, change: QuoteChange) -> Result<Quote> {
    let handle = ctx.handle();
    let before = row(handle, &change.id).await?;
    a_draft(&before)?;
    let partner = match &change.partner {
        Some(partner) => Some(customer_named(handle, partner).await?),
        None => None,
    };
    let currency = match &change.currency {
        Some(currency) => Some(currency_named(handle, Some(currency), &base_of(ctx).await?).await?),
        None => None,
    };
    let valid_until = match &change.valid_until {
        Some(day) => Some(day_named(day.as_deref(), "validUntil")?),
        None => None,
    };
    let prepayment_percent = match change.prepayment_percent {
        Some(percent) => Some(crate::prepay::checked(percent)?),
        None => None,
    };
    let (open, companies) = company::bound(handle);
    let mut response = handle
        .company_read()
        .conn()
        .query(format!(
            "UPDATE type::record('quote', $id) SET
                 partner = IF $partner = NONE THEN partner ELSE type::record('partner', $partner) END,
                 currency = $currency ?? currency,
                 valid_until = IF $set_valid THEN $valid_until ELSE valid_until END,
                 note = IF $set_note THEN $note ELSE note END,
                 prepayment_percent = IF $set_percent THEN $percent ?? NONE ELSE prepayment_percent END,
                 version = version + 1
             WHERE version = $version AND {READ_IN}
             RETURN VALUE record::id(id)"
        ))
        .bind(("xl_open", open))
        .bind(("xl_companies", companies))
        .bind(("id", change.id.clone()))
        .bind(("version", change.version))
        .bind(("partner", partner))
        .bind(("currency", currency))
        .bind(("set_valid", valid_until.is_some()))
        .bind(("valid_until", valid_until.flatten()))
        .bind(("set_note", change.note.is_some()))
        .bind(("note", tidy(change.note.flatten())))
        .bind(("set_percent", prepayment_percent.is_some()))
        .bind(("percent", prepayment_percent.flatten()))
        .await
        .map_err(AppError::from)?;
    let changed: Vec<String> = response.take(0).map_err(AppError::from)?;
    if changed.is_empty() {
        return Err(AppError::conflict("sales.stale").on_field("version"));
    }
    get(handle, &change.id).await
}
