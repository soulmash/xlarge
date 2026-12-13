use rust_decimal::Decimal;
use xlarge_platform::company::{self, READ_AND};
use xlarge_platform::context::Ctx;
use xlarge_platform::db::Handle;
use xlarge_platform::error::{AppError, Result};

use crate::model::{Amount, Figures, LineRow, QuoteRow};

use super::{QUOTE_FIELDS, get, lines_of, places_of};

/// An amount as a printed document writes it: at its currency's places,
/// trailing noughts kept, with the currency after it.
pub(crate) fn printed_amount(amount: Decimal, places: i64, currency: &str) -> String {
    let mut shown = amount;
    shown.rescale(u32::try_from(places).unwrap_or(2));
    [shown.to_string(), " ".into(), currency.to_string()].concat()
}

/// A quote as a printed document (spec 013): its lines as rows, and what it
/// says about itself above them and comes to under them — the labels are
/// dictionary codes, printed in the reader's language on the workspace's own
/// paper (`export:sales.quote_sheet?shape=pdf`).
pub async fn sheet(ctx: &Ctx, id: &str, language: Option<&str>) -> Result<serde_json::Value> {
    let handle = ctx.handle();
    let mut quote = get(handle, id).await?;
    crate::cost::fill(ctx, &quote.row.currency, &mut quote.lines).await?;
    let line = |label: &str, value: String| serde_json::json!({ "label": label, "value": value });
    let mut heading = vec![
        line("sales.field.code", quote.label.clone()),
        line("sales.field.partner", quote.row.partner_name.clone()),
        line("sales.field.currency", quote.row.currency.clone()),
    ];
    if let Some(until) = &quote.row.valid_until {
        heading.push(line("sales.field.valid_until", until.clone()));
    }
    if let Some(note) = &quote.row.note {
        heading.push(line("sales.field.note", note.clone()));
    }
    let currency = quote.row.currency.as_str();
    let mut closing = vec![line(
        "sales.field.net",
        printed_amount(quote.net, quote.places, currency),
    )];
    for share in &quote.vat_by_rate {
        closing.push(line(
            "sales.field.vat_amount",
            [
                share.code.clone(),
                " · ".into(),
                printed_amount(share.vat, quote.places, currency),
            ]
            .concat(),
        ));
    }
    closing.push(line(
        "sales.field.gross",
        printed_amount(quote.gross, quote.places, currency),
    ));
    // With the workspace's own opening and closing words in the language it
    // is printed in, when it wrote any (spec 133).
    let mut printed =
        xlarge_platform::document_words::printed(handle, "quote", language, heading, closing)
            .await?;
    // Uploaded PDF pages, in the order they are appended to the printed quote.
    if let Some(map) = printed.as_object_mut() {
        map.insert(
            "extraPages".to_string(),
            serde_json::json!(crate::extras::file_ids(handle, id).await?),
        );
    }
    Ok(serde_json::json!({ "rows": quote.lines, "printed": printed }))
}

/// A year's quotes in figures, the year counted where the workspace is: a
/// quote written at 01:00 on 1 January in Istanbul is that year's, whatever
/// the clock in London said.
pub async fn figures(handle: &Handle, year: i32, timezone: &str) -> Result<Figures> {
    let starts = |year: i32| -> Result<chrono::DateTime<chrono::Utc>> {
        let date = chrono::NaiveDate::from_ymd_opt(year, 1, 1)
            .ok_or_else(|| AppError::new("sales.bad_year").on_field("year"))?;
        Ok(xlarge_platform::clock::LocalDay {
            date,
            timezone: timezone.to_string(),
        }
        .starts_at())
    };
    let (open, companies) = company::bound(handle);
    let mut response = handle
        .company_read()
        .conn()
        .query(format!(
            "SELECT {QUOTE_FIELDS} FROM quote WHERE created_at >= $from AND created_at < $until {READ_AND}"
        ))
        .bind(("xl_open", open))
        .bind(("xl_companies", companies))
        .bind(("from", starts(year)?))
        .bind(("until", starts(year + 1)?))
        .await
        .map_err(AppError::from)?;
    let rows: Vec<QuoteRow> = response.take(0).map_err(AppError::from)?;
    let count = |state: &str| rows.iter().filter(|row| row.state == state).count();
    let (accepted, rejected) = (count("accepted"), count("rejected"));
    let decided = accepted + rejected;
    let win_rate = if decided == 0 {
        None
    } else {
        Some(xlarge_platform::money::Rounding::HalfUp.apply(
            xlarge_platform::formula::divide(
                Decimal::from(accepted as u64) * Decimal::ONE_HUNDRED,
                Decimal::from(decided as u64),
            )?,
            1,
        ))
    };
    let won: Vec<&QuoteRow> = rows.iter().filter(|row| row.state == "accepted").collect();
    let ids: Vec<String> = won.iter().map(|row| row.id.clone()).collect();
    let lines = lines_of(handle, &ids).await?;
    let mut value: Vec<Amount> = Vec::new();
    for row in won {
        let places = places_of(handle, &row.currency).await?;
        let own: Vec<LineRow> = lines
            .iter()
            .filter(|line| line.quote == row.id)
            .cloned()
            .collect();
        let net = crate::totals::work_out_with_discount(own, places, row.loyalty_discount)?.net;
        match value
            .iter_mut()
            .find(|amount| amount.currency == row.currency)
        {
            Some(amount) => amount.amount = xlarge_platform::formula::add(amount.amount, net)?,
            None => value.push(Amount {
                currency: row.currency.clone(),
                amount: net,
            }),
        }
    }
    value.sort_by(|a, b| a.currency.cmp(&b.currency));
    let mut text = Vec::with_capacity(value.len());
    for amount in &value {
        let places = places_of(handle, &amount.currency).await?;
        text.push(printed_amount(
            amount.amount,
            i64::from(places),
            &amount.currency,
        ));
    }
    Ok(Figures {
        year,
        total: rows.len(),
        draft: count("draft"),
        sent: count("sent"),
        accepted,
        rejected,
        superseded: count("superseded"),
        win_rate,
        accepted_value: value,
        accepted_value_text: text.join(" · "),
    })
}
