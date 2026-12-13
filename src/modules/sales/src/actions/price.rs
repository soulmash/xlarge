use xlarge_platform::context::Ctx;
use xlarge_platform::error::{AppError, Result};

use crate::model::{Price, PriceOf, SettingPrice};

use super::{a_price, base_of, listed, panels_here, price_key, vat_named};

/// `product:…` or `test_panel:…`: whether it is a panel, and its id; or the
/// refusal that says it names neither.
fn priced_row(id: &str) -> Result<(bool, String)> {
    match id.split_once(':') {
        Some(("product", key)) if !key.is_empty() => Ok((false, key.to_string())),
        Some(("test_panel", key)) if !key.is_empty() => Ok((true, key.to_string())),
        _ => Err(AppError::new("sales.not_priced_here").on_field("id")),
    }
}

/// What a product or a test panel sells for.
pub async fn price_of(ctx: &Ctx, of: PriceOf) -> Result<Price> {
    let id = match (of.product, of.panel) {
        (Some(product), _) => ["product:", &product].concat(),
        (None, Some(panel)) => ["test_panel:", &panel].concat(),
        (None, None) => return Err(AppError::new("sales.not_priced_here").on_field("id")),
    };
    read_price(ctx, &id).await
}

pub(super) async fn read_price(ctx: &Ctx, id: &str) -> Result<Price> {
    let (panel, key) = priced_row(id)?;
    if panel {
        panels_here(ctx)?;
    }
    let (price, vat) = listed(ctx.handle(), &price_key(panel, &key)).await?;
    Ok(Price {
        id: id.to_string(),
        price,
        vat,
        currency: base_of(ctx).await?,
    })
}

/// Set what a product or a test panel sells for: its list price before tax,
/// in the workspace's own currency, and the VAT rate a line takes when nobody
/// chooses another.
pub async fn set_price(ctx: &Ctx, input: SettingPrice) -> Result<Price> {
    let handle = ctx.handle();
    let (panel, key) = priced_row(&input.id)?;
    if panel {
        panels_here(ctx).map_err(|err| err.on_field("id"))?;
    }
    if let Some(Some(price)) = input.price {
        a_price(price).map_err(|err| err.on_field("price"))?;
    }
    let vat = match &input.vat {
        Some(Some(code)) if !code.trim().is_empty() => {
            Some(Some(vat_named(handle, code).await?.code))
        }
        Some(_) => Some(None),
        None => None,
    };
    handle
        .conn()
        .query(
            "UPSERT type::record('list_price', $entry) SET
                 product = IF $panel THEN NONE ELSE type::record('product', $item) END,
                 panel = IF $panel THEN type::record('test_panel', $item) ELSE NONE END,
                 price = IF $set_price THEN $price ELSE price END,
                 vat = IF $set_vat THEN $vat ELSE vat END",
        )
        .bind(("entry", price_key(panel, &key)))
        .bind(("panel", panel))
        .bind(("item", key))
        .bind(("set_price", input.price.is_some()))
        .bind(("price", input.price.flatten()))
        .bind(("set_vat", vat.is_some()))
        .bind(("vat", vat.flatten()))
        .await
        .map_err(AppError::from)?
        .check()
        .map_err(AppError::from)?;
    read_price(ctx, &input.id).await
}

/// The write that adds a loyalty discount to a draft quote or order. Loyalty
/// runs it in the same transaction that spends the code (spec 178, A54).
/// `$document` is the id and `$amount` the whole minor units. The text lives
/// here, not on the published door: a published door reads.
pub(crate) fn loyalty_discount_statement(kind: &str) -> Option<&'static str> {
    match kind {
        "quote" => Some(
            "UPDATE type::record('quote', $document) SET \
                 loyalty_discount = loyalty_discount + $amount, version = version + 1 \
             WHERE state = 'draft' RETURN VALUE record::id(id)",
        ),
        "order" => Some(
            "UPDATE type::record('sales_order', $document) SET \
                 loyalty_discount = loyalty_discount + $amount, version = version + 1 \
             WHERE state = 'draft' RETURN VALUE record::id(id)",
        ),
        _ => None,
    }
}
