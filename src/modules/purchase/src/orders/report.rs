//! What was bought: the last price paid and the purchase analysis.

use std::collections::BTreeMap;

use rust_decimal::Decimal;
use serde::Deserialize;
use surrealdb::types::SurrealValue;
use xlarge_platform::clock::LocalDay;
use xlarge_platform::company;
use xlarge_platform::db::Handle;
use xlarge_platform::error::{AppError, Result};

use super::{discounted, money, places_of};
use crate::model::PurchaseAnalysis;
use crate::wall::ORDER_IN;

/// The last price a product was bought at, for a line nobody priced yet.
pub(crate) async fn last_price(handle: &Handle, product: &str) -> Result<Option<Decimal>> {
    #[derive(Deserialize, SurrealValue)]
    struct Priced {
        unit_price: Decimal,
        at: chrono::DateTime<chrono::Utc>,
    }
    let (open, companies) = company::bound(handle);
    let mut response = handle
        .conn()
        .query(format!(
            "SELECT unit_price, purchase_order.created_at AS at FROM purchase_order_line
             WHERE product = type::record('product', $product)
               AND purchase_order.state IN ['approved', 'partly_received', 'received']
               AND {ORDER_IN}"
        ))
        .bind(("xl_open", open))
        .bind(("xl_companies", companies))
        .bind(("product", product.to_string()))
        .await
        .map_err(AppError::from)?;
    let found: Vec<Priced> = response.take(0).map_err(AppError::from)?;
    Ok(found
        .into_iter()
        .max_by_key(|priced| priced.at)
        .map(|priced| priced.unit_price))
}

/// What was bought, by supplier, product, unit, currency and the local month
/// where the workspace is when the order was approved (spec 178). A draft, a
/// waiting order and a cancelled order are not in it. Value is the lines' net
/// in the order's currency.
pub async fn analysis(handle: &Handle, timezone: &str) -> Result<Vec<PurchaseAnalysis>> {
    #[derive(Deserialize, SurrealValue)]
    struct LineFact {
        id: String,
        partner: String,
        partner_name: String,
        currency: String,
        product: String,
        unit: Option<String>,
        qty: Decimal,
        unit_price: Decimal,
        discount: Decimal,
        approved_at: chrono::DateTime<chrono::Utc>,
    }
    #[derive(Deserialize, SurrealValue)]
    struct Arrived {
        line: String,
        qty: Decimal,
    }
    let (open, companies) = company::bound(handle);
    let mut response = handle
        .conn()
        .query(format!(
            "SELECT record::id(id) AS id,
                    record::id(purchase_order.partner) AS partner,
                    purchase_order.partner.name AS partner_name,
                    purchase_order.currency AS currency,
                    product.sku AS product,
                    unit, qty, unit_price, discount ?? 0dec AS discount,
                    purchase_order.approved_at AS approved_at
             FROM purchase_order_line
             WHERE purchase_order.state IN ['approved', 'partly_received', 'received']
               AND purchase_order.approved_at != NONE
               AND {ORDER_IN};
             SELECT record::id(order_line) AS line, <decimal> math::sum(qty) AS qty
             FROM purchase_receipt GROUP BY line;"
        ))
        .bind(("xl_open", open))
        .bind(("xl_companies", companies))
        .await
        .map_err(AppError::from)?;
    let lines: Vec<LineFact> = response.take(0).map_err(AppError::from)?;
    let arrived: Vec<Arrived> = response.take(1).map_err(AppError::from)?;
    let arrived: BTreeMap<String, Decimal> =
        arrived.into_iter().map(|row| (row.line, row.qty)).collect();
    #[derive(Ord, PartialOrd, Eq, PartialEq)]
    struct Key {
        month: String,
        partner: String,
        product: String,
        unit: String,
        currency: String,
    }
    struct Bucket {
        partner_name: String,
        ordered: Decimal,
        received: Decimal,
        value: Decimal,
        places: u32,
    }
    let mut places: BTreeMap<String, u32> = BTreeMap::new();
    let mut groups: BTreeMap<Key, Bucket> = BTreeMap::new();
    for line in lines {
        let day = LocalDay::of(line.approved_at, timezone);
        let month = format!("{}-{:02}", day.year(), day.month());
        let scale = match places.get(&line.currency) {
            Some(scale) => *scale,
            None => {
                let scale = places_of(handle, &line.currency).await?;
                places.insert(line.currency.clone(), scale);
                scale
            }
        };
        let key = Key {
            month,
            partner: line.partner,
            product: line.product,
            unit: line.unit.clone().unwrap_or_default(),
            currency: line.currency,
        };
        let bucket = groups.entry(key).or_insert_with(|| Bucket {
            partner_name: line.partner_name.clone(),
            ordered: Decimal::ZERO,
            received: Decimal::ZERO,
            value: Decimal::ZERO,
            places: scale,
        });
        bucket.ordered += line.qty;
        bucket.received += arrived.get(&line.id).copied().unwrap_or_default();
        bucket.value += discounted(line.qty, line.unit_price, line.discount, scale);
    }
    let mut rows: Vec<PurchaseAnalysis> = groups
        .into_iter()
        .map(|(key, bucket)| PurchaseAnalysis {
            partner: key.partner,
            partner_name: bucket.partner_name,
            product: key.product,
            month: key.month,
            unit: if key.unit.is_empty() {
                None
            } else {
                Some(key.unit)
            },
            currency: key.currency,
            ordered: bucket.ordered,
            received: bucket.received,
            value: money(bucket.value, bucket.places),
        })
        .collect();
    rows.sort_by(|a, b| {
        a.month
            .cmp(&b.month)
            .then(a.partner_name.cmp(&b.partner_name))
            .then(a.product.cmp(&b.product))
    });
    Ok(rows)
}
