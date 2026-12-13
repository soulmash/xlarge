//! Supplier scorecards (spec 025): a supplier scored once a period for
//! quality, delivery and price, each 1 to 5 (docs/invariants.md 332), only a
//! supplier (334), and the averages worked out from the rows, never stored
//! (320). The on-time percent is written with the score, from the receipts
//! of that quarter whose line named a day (spec 178); its average on the
//! card is worked out the same way.

use rust_decimal::Decimal;
use surrealdb::types::SurrealValue;
use xlarge_platform::context::Ctx;
use xlarge_platform::db::Handle;
use xlarge_platform::error::{AppError, Result};
use xlarge_platform::ids;
use xlarge_platform::money::Rounding;
use xlarge_platform::page::{Cursor, Listing, Page};

use crate::model::{Evaluation, NewEvaluation, Scorecard};
use crate::orders::tidy;

const FIELDS: &str = "record::id(id) AS id, record::id(partner) AS partner, \
     partner.name AS partner_name, period, quality, delivery, price, on_time, note, \
     by.email AS by";

pub async fn get(handle: &Handle, id: &str) -> Result<Evaluation> {
    let mut response = handle
        .conn()
        .query(format!(
            "SELECT {FIELDS} FROM type::record('supplier_evaluation', $id)"
        ))
        .bind(("id", id.trim().to_string()))
        .await
        .map_err(AppError::from)?;
    let found: Option<Evaluation> = response.take(0).map_err(AppError::from)?;
    found.ok_or_else(|| AppError::not_found("purchase.no_such_evaluation").on_field("id"))
}

/// A page of scores, newest first, by supplier or period.
pub async fn list(handle: &Handle, page: Page) -> Result<Listing<Evaluation>> {
    let mut conditions: Vec<&'static str> = Vec::new();
    if page.searched().is_some() {
        conditions.push(
            "(fn::fold_key(partner.name) CONTAINS fn::fold_key($query) \
              OR fn::fold_key(period) CONTAINS fn::fold_key($query))",
        );
    }
    let binds = page.query_binds();
    xlarge_platform::page::read(
        handle,
        xlarge_platform::page::Source {
            table: "supplier_evaluation",
            fields: FIELDS,
            order_by: "id",
            sort_key: xlarge_platform::page::SortKey::Id,
            newest_first: true,
            filter: &conditions,
        },
        &page,
        binds,
        |row: &Evaluation| Cursor::by_id(row.id.clone()),
    )
    .await
}

fn a_score(value: i64, field: &str) -> Result<i64> {
    if (1..=5).contains(&value) {
        Ok(value)
    } else {
        Err(AppError::new("purchase.score_one_to_five").on_field(field))
    }
}

/// A supplier scored for a period, once.
pub async fn evaluate(ctx: &Ctx, input: NewEvaluation) -> Result<Evaluation> {
    let handle = ctx.handle();
    let partner = crate::orders::supplier_named(handle, &input.partner).await?;
    let period = input.period.trim().to_ascii_uppercase();
    let valid = period.len() == 7
        && period[..4].chars().all(|c| c.is_ascii_digit())
        && matches!(&period[4..], "-Q1" | "-Q2" | "-Q3" | "-Q4");
    if !valid {
        return Err(AppError::new("purchase.bad_period").on_field("period"));
    }
    let quality = a_score(input.quality, "quality")?;
    let delivery = a_score(input.delivery, "delivery")?;
    let price = a_score(input.price, "price")?;
    let (from, to) = quarter(&period);
    let on_time = on_time_percent(handle, &partner, &from, &to).await?;
    let mut response = handle
        .conn()
        .query(
            "SELECT VALUE record::id(id) FROM supplier_evaluation
             WHERE partner = type::record('partner', $partner) AND period = $period",
        )
        .bind(("partner", partner.clone()))
        .bind(("period", period.clone()))
        .await
        .map_err(AppError::from)?;
    let already: Vec<String> = response.take(0).map_err(AppError::from)?;
    if !already.is_empty() {
        return Err(AppError::new("purchase.evaluated_for_period")
            .with("period", &period)
            .on_field("period"));
    }
    let id = ids::new_id();
    handle
        .guarded(
            "CREATE type::record('supplier_evaluation', $id) SET
                 partner = type::record('partner', $partner), period = $period,
                 quality = $quality, delivery = $delivery, price = $price,
                 on_time = $on_time ?? NONE,
                 note = $note ?? NONE, by = type::record('app_user', $by);",
        )
        .bind("id", id.clone())
        .bind("partner", partner)
        .bind("period", period)
        .bind("quality", quality)
        .bind("delivery", delivery)
        .bind("price", price)
        .bind("on_time", on_time)
        .bind("note", tidy(input.note))
        .bind("by", ctx.principal().user.clone())
        .run()
        .await?;
    get(handle, &id).await
}

/// Every scored supplier's averages and overall score, from the rows, the
/// best first (320). Summed as whole numbers and divided as decimals: a score
/// is never a float.
pub async fn scorecard(handle: &Handle) -> Result<Vec<Scorecard>> {
    let mut response = handle
        .conn()
        .query(
            "SELECT record::id(partner) AS partner, partner.name AS partner_name,
                    count() AS periods,
                    math::sum(quality) AS quality, math::sum(delivery) AS delivery,
                    math::sum(price) AS price
             FROM supplier_evaluation GROUP BY partner, partner_name",
        )
        .await
        .map_err(AppError::from)?;
    #[derive(serde::Deserialize, SurrealValue)]
    struct Summed {
        partner: String,
        partner_name: String,
        periods: i64,
        quality: i64,
        delivery: i64,
        price: i64,
    }
    let summed: Vec<Summed> = response.take(0).map_err(AppError::from)?;
    let mean = |sum: i64, of: i64| {
        xlarge_platform::money::Rounding::HalfUp
            .apply(Decimal::from(sum) / Decimal::from(of.max(1)), 2)
            .normalize()
    };
    let punctual = punctuality(handle).await?;
    let mut cards: Vec<Scorecard> = summed
        .into_iter()
        .map(|row| Scorecard {
            on_time: punctual.get(&row.partner).map(|&(sum, of)| mean(sum, of)),
            overall: mean(row.quality + row.delivery + row.price, row.periods * 3),
            quality: mean(row.quality, row.periods),
            delivery: mean(row.delivery, row.periods),
            price: mean(row.price, row.periods),
            partner: row.partner,
            partner_name: row.partner_name,
            periods: row.periods,
        })
        .collect();
    cards.sort_by(|a, b| {
        b.overall
            .cmp(&a.overall)
            .then(a.partner_name.cmp(&b.partner_name))
    });
    Ok(cards)
}

/// The first and last day of a `YYYY-Q#` period. The caller has already
/// checked the shape.
fn quarter(period: &str) -> (String, String) {
    let year = &period[..4];
    let (from, to) = match &period[5..] {
        "Q1" => ("01-01", "03-31"),
        "Q2" => ("04-01", "06-30"),
        "Q3" => ("07-01", "09-30"),
        _ => ("10-01", "12-31"),
    };
    (format!("{year}-{from}"), format!("{year}-{to}"))
}

/// Receipts in the quarter whose line named a day, as a percent that arrived
/// on or before that day. None when there was no such receipt. Each receipt
/// counts once, whatever its quantity.
async fn on_time_percent(
    handle: &Handle,
    partner: &str,
    from: &str,
    to: &str,
) -> Result<Option<i64>> {
    #[derive(serde::Deserialize, SurrealValue)]
    struct Dated {
        received_on: String,
        expected_on: String,
    }
    let mut response = handle
        .conn()
        .query(
            "SELECT received_on, order_line.expected_on AS expected_on
             FROM purchase_receipt
             WHERE order_line.purchase_order.partner = type::record('partner', $partner)
               AND order_line.expected_on != NONE
               AND received_on >= $from AND received_on <= $to",
        )
        .bind(("partner", partner.to_string()))
        .bind(("from", from.to_string()))
        .bind(("to", to.to_string()))
        .await
        .map_err(AppError::from)?;
    let rows: Vec<Dated> = response.take(0).map_err(AppError::from)?;
    if rows.is_empty() {
        return Ok(None);
    }
    let hit = rows
        .iter()
        .filter(|row| row.received_on.as_str() <= row.expected_on.as_str())
        .count() as i64;
    let rate = Rounding::HalfUp.apply(
        Decimal::from(hit) * Decimal::ONE_HUNDRED / Decimal::from(rows.len() as i64),
        0,
    );
    Ok(rate.normalize().to_string().parse().ok())
}

/// Each supplier's on-time percents, summed, and how many periods had one.
async fn punctuality(handle: &Handle) -> Result<std::collections::BTreeMap<String, (i64, i64)>> {
    #[derive(serde::Deserialize, SurrealValue)]
    struct Summed {
        partner: String,
        on_time: i64,
        counted: i64,
    }
    let mut response = handle
        .conn()
        .query(
            "SELECT record::id(partner) AS partner, math::sum(on_time) AS on_time, count() AS counted
             FROM supplier_evaluation
             WHERE on_time != NONE
             GROUP BY partner",
        )
        .await
        .map_err(AppError::from)?;
    let rows: Vec<Summed> = response.take(0).map_err(AppError::from)?;
    Ok(rows
        .into_iter()
        .map(|row| (row.partner, (row.on_time, row.counted)))
        .collect())
}
