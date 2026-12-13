//! A dealer's card, the catalog the dealers are offered, the tiers' discounts
//! and the brand page's text (spec 086).

use rust_decimal::Decimal;
use xlarge_platform::context::Ctx;
use xlarge_platform::db::Handle;
use xlarge_platform::error::{AppError, Result};
use xlarge_platform::page::{Cursor, Listing, Page};

use crate::model::{
    Brand, BrandChange, Dealer, DealerChange, Link, NewDealer, Opening, PartnerCard, Price,
    PriceChange, TIERS, Tier, TierChange,
};

pub(crate) const DEALER_FIELDS: &str = "record::id(id) AS id, record::id(partner) AS partner, \
     partner.name AS name, territory, tier, credit_limit, note, active, listed, version";

const PRICE_FIELDS: &str = "record::id(id) AS id, product.sku AS product, product.sku AS sku, \
     product.name AS name, \
     price, vat, active, version";

pub(crate) const LINK_FIELDS: &str = "record::id(id) AS id, state, business_id, business_name, \
     invited_at, code_until, claimed_at, revoked_at, last_call_at, version";

fn tidy(text: Option<String>) -> Option<String> {
    text.map(|text| text.trim().to_string())
        .filter(|text| !text.is_empty())
}

fn a_tier(tier: &str) -> Result<String> {
    let tier = tier.trim().to_lowercase();
    if TIERS.contains(&tier.as_str()) {
        Ok(tier)
    } else {
        Err(AppError::new("dealers.no_such_tier")
            .with("tier", tier)
            .on_field("tier"))
    }
}

fn a_limit(limit: Option<Decimal>) -> Result<Option<Decimal>> {
    match limit {
        Some(limit) if limit < Decimal::ZERO => {
            Err(AppError::new("dealers.negative_limit").on_field("creditLimit"))
        }
        other => Ok(other),
    }
}

/// One card, or `dealers.not_found`.
pub async fn get(handle: &Handle, id: &str) -> Result<Dealer> {
    let mut response = handle
        .conn()
        .query(format!(
            "SELECT {DEALER_FIELDS} FROM type::record('dealer', $id)"
        ))
        .bind(("id", id.to_string()))
        .await
        .map_err(AppError::from)?;
    let row: Option<Dealer> = response.take(0).map_err(AppError::from)?;
    row.ok_or_else(|| AppError::not_found("dealers.not_found"))
}

/// A partner's slot: its card if it has one.
pub async fn of_partner(handle: &Handle, partner: &str) -> Result<PartnerCard> {
    let card = match get(handle, partner).await {
        Ok(card) => Some(card),
        Err(err) if err.code == "dealers.not_found" => None,
        Err(err) => return Err(err),
    };
    Ok(PartnerCard {
        id: partner.to_string(),
        dealer: card.is_some(),
        card,
    })
}

/// Mark a partner as a dealer: a card whose id is the partner's, so a second
/// card for one partner is refused by its id (189), whoever asks at once.
pub async fn mark(ctx: &Ctx, input: NewDealer) -> Result<Dealer> {
    let handle = ctx.handle();
    let partner = input.partner.trim().to_string();
    if xlarge_module_partners::published::kind_of(handle, &partner)
        .await?
        .is_none()
    {
        return Err(AppError::not_found("dealers.no_such_partner").on_field("partner"));
    }
    let tier = match input.tier.as_deref() {
        Some(tier) if !tier.trim().is_empty() => a_tier(tier)?,
        _ => "standard".to_string(),
    };
    let limit = a_limit(input.credit_limit)?;
    handle
        .guarded(
            "IF record::exists(type::record('dealer', $id)) {
                 THROW '{\"code\":\"dealers.already_a_dealer\",\"field\":\"partner\"}'
             };
             CREATE type::record('dealer', $id) SET
                 partner = type::record('partner', $id),
                 tier = $tier, territory = $territory ?? NONE,
                 -- No limit binds as null, which is falsy; a limit as its text.
                 credit_limit = IF $limit THEN <decimal>$limit ELSE NONE END,
                 note = $note ?? NONE,
                 listed = $listed,
                 created_by = type::record('app_user', $by);",
        )
        .bind("id", &partner)
        .bind("tier", tier)
        .bind("territory", tidy(input.territory))
        .bind("limit", limit.map(|limit| limit.to_string()))
        .bind("note", tidy(input.note))
        .bind("listed", input.listed)
        .bind("by", ctx.principal().user.clone())
        .run()
        .await?;
    get(handle, &partner).await
}

/// Change what was named, at the version read.
pub async fn update(handle: &Handle, change: DealerChange) -> Result<Dealer> {
    let tier = match change.tier.as_deref() {
        Some(tier) => Some(a_tier(tier)?),
        None => None,
    };
    let limit = match change.credit_limit {
        Some(limit) => Some(a_limit(limit)?),
        None => None,
    };
    let mut response = handle
        .conn()
        .query(format!(
            "UPDATE type::record('dealer', $id) SET
                 tier = IF $set_tier THEN $tier ELSE tier END,
                 territory = IF $set_territory THEN $territory ?? NONE ELSE territory END,
                 credit_limit = IF $set_limit THEN
                     (IF $limit THEN <decimal>$limit ELSE NONE END)
                     ELSE credit_limit END,
                 note = IF $set_note THEN $note ?? NONE ELSE note END,
                 listed = IF $set_listed THEN $listed ELSE listed END,
                 version = version + 1
             WHERE version = $version
             RETURN {DEALER_FIELDS}"
        ))
        .bind(("id", change.id.clone()))
        .bind(("version", change.version))
        .bind(("set_tier", tier.is_some()))
        .bind(("tier", tier.unwrap_or_default()))
        .bind(("set_territory", change.territory.is_some()))
        .bind(("territory", tidy(change.territory.flatten())))
        .bind(("set_limit", limit.is_some()))
        .bind(("limit", limit.flatten().map(|limit| limit.to_string())))
        .bind(("set_note", change.note.is_some()))
        .bind(("note", tidy(change.note.flatten())))
        .bind(("set_listed", change.listed.is_some()))
        .bind(("listed", change.listed.unwrap_or(false)))
        .await
        .map_err(AppError::from)?;
    let rows: Vec<Dealer> = response.take(0).map_err(AppError::from)?;
    rows.into_iter()
        .next()
        .ok_or_else(|| stale_or_gone(&change.id))
}

/// Archive or restore a card, at the version read (192). An archived
/// dealer's link answers nobody (855): the door asks the card first.
pub async fn set_active(handle: &Handle, id: &str, version: i64, active: bool) -> Result<Dealer> {
    let mut response = handle
        .conn()
        .query(format!(
            "UPDATE type::record('dealer', $id) SET active = $active, version = version + 1
             WHERE version = $version RETURN {DEALER_FIELDS}"
        ))
        .bind(("id", id.to_string()))
        .bind(("version", version))
        .bind(("active", active))
        .await
        .map_err(AppError::from)?;
    let rows: Vec<Dealer> = response.take(0).map_err(AppError::from)?;
    rows.into_iter().next().ok_or_else(|| stale_or_gone(id))
}

fn stale_or_gone(id: &str) -> AppError {
    AppError::new("dealers.stale")
        .with("id", id)
        .on_field("version")
}

/// The dealers, by name, a page at a time; archived ones when asked.
pub async fn list(handle: &Handle, page: Page, include_archived: bool) -> Result<Listing<Dealer>> {
    let mut filter: Vec<&'static str> = Vec::new();
    if !include_archived {
        filter.push("active = true");
    }
    if page.searched().is_some() {
        filter.push(
            "(fn::fold_key(partner.name) CONTAINS fn::fold_key($query)
              OR fn::fold_key(territory ?? '') CONTAINS fn::fold_key($query))",
        );
    }
    xlarge_platform::page::read(
        handle,
        xlarge_platform::page::Source {
            table: "dealer",
            fields: DEALER_FIELDS,
            // By the partner's id, in the order the partners were made: the
            // name is the partner's, read through the link, and a cursor can
            // only stand on a field of this table.
            order_by: "id",
            sort_key: xlarge_platform::page::SortKey::Id,
            newest_first: false,
            filter: &filter,
        },
        &page,
        page.query_binds(),
        |row: &Dealer| Cursor::by_id(row.id.clone()),
    )
    .await
}

/// A dealer's link, if it ever had one.
pub async fn link_of(handle: &Handle, dealer: &str) -> Result<Option<Link>> {
    let mut response = handle
        .conn()
        .query(format!(
            "SELECT {LINK_FIELDS} FROM type::record('dealer_link', $id)"
        ))
        .bind(("id", dealer.to_string()))
        .await
        .map_err(AppError::from)?;
    response.take(0).map_err(AppError::from)
}

// ────────────────────────────── the catalog ────────────────────────────

/// The catalog, by product name, a page at a time; closed rows too, as a
/// manager sees it.
pub async fn catalog(handle: &Handle, page: Page) -> Result<Listing<Price>> {
    let mut filter: Vec<&'static str> = Vec::new();
    if page.searched().is_some() {
        filter.push(
            "(fn::fold_key(product.name) CONTAINS fn::fold_key($query)
              OR fn::fold_key(product.sku) CONTAINS fn::fold_key($query))",
        );
    }
    xlarge_platform::page::read(
        handle,
        xlarge_platform::page::Source {
            table: "dealer_price",
            fields: PRICE_FIELDS,
            order_by: "id",
            sort_key: xlarge_platform::page::SortKey::Id,
            newest_first: false,
            filter: &filter,
        },
        &page,
        page.query_binds(),
        |row: &Price| Cursor::by_id(row.id.clone()),
    )
    .await
}

/// The active catalog, as the door reads it: a dealer sees this workspace's
/// rows and nothing else's (361).
pub async fn open_catalog(handle: &Handle, page: Page) -> Result<Listing<Price>> {
    xlarge_platform::page::read(
        handle,
        xlarge_platform::page::Source {
            table: "dealer_price",
            fields: PRICE_FIELDS,
            order_by: "id",
            sort_key: xlarge_platform::page::SortKey::Id,
            newest_first: false,
            filter: &["active = true"],
        },
        &page,
        Vec::new(),
        |row: &Price| Cursor::by_id(row.id.clone()),
    )
    .await
}

/// One catalog row.
pub async fn price(handle: &Handle, id: &str) -> Result<Price> {
    let mut response = handle
        .conn()
        .query(format!(
            "SELECT {PRICE_FIELDS} FROM type::record('dealer_price', $id)"
        ))
        .bind(("id", id.to_string()))
        .await
        .map_err(AppError::from)?;
    let row: Option<Price> = response.take(0).map_err(AppError::from)?;
    row.ok_or_else(|| AppError::not_found("dealers.not_in_catalog").with("sku", id))
}

async fn a_vat(handle: &Handle, code: &str) -> Result<String> {
    match xlarge_module_tax::published::by_code(handle, code).await? {
        Some(rate) if !rate.archived && rate.side == "sale" => Ok(rate.code),
        _ => Err(AppError::new("dealers.no_such_vat")
            .with("vat", code.trim())
            .on_field("vat")),
    }
}

fn a_price(price: Decimal) -> Result<Decimal> {
    if price < Decimal::ZERO {
        return Err(AppError::new("dealers.negative_price").on_field("price"));
    }
    Ok(price)
}

/// Open a product to the dealers at a price, or open it again at a new one:
/// its row's id is the product's, so it is one row however often it opens.
/// A row that is already there moves only at the version the caller read.
pub async fn open(ctx: &Ctx, input: Opening) -> Result<Price> {
    let handle = ctx.handle();
    let product = xlarge_module_products::published::by_sku(handle, &input.product)
        .await?
        .ok_or_else(|| AppError::not_found("dealers.no_such_product").on_field("product"))?;
    let vat = a_vat(handle, &input.vat).await?;
    let (_, places) = crate::orders::currency(ctx).await?;
    let price = at_places(a_price(input.price)?, places);
    let written = handle
        .guarded(
            "LET $row = type::record('dealer_price', $id);
             IF $version = 0 AND !record::exists($row) {
                 CREATE $row SET product = type::record('product', $id),
                     price = <decimal>$price, vat = $vat, version = 1;
             } ELSE {
                 LET $moved = (UPDATE $row SET
                     price = <decimal>$price, vat = $vat, active = true, version = version + 1
                     WHERE version = $version RETURN AFTER);
                 IF array::len($moved) = 0 {
                     THROW '{\"code\":\"dealers.stale\",\"field\":\"version\"}'
                 };
             };",
        )
        .bind("id", &product.id)
        .bind("price", price.to_string())
        .bind("vat", vat)
        .bind("version", input.version)
        .run()
        .await;
    if let Err(err) = written {
        if err.code == "db.duplicate" {
            return Err(AppError::new("dealers.stale").on_field("version"));
        }
        return Err(err);
    }
    self::price(handle, &product.id).await
}

/// Change a catalog row's price or rate, at the version read.
pub async fn change_price(ctx: &Ctx, change: PriceChange) -> Result<Price> {
    let handle = ctx.handle();
    let (_, places) = crate::orders::currency(ctx).await?;
    let price = change
        .price
        .map(|price| a_price(price).map(|price| at_places(price, places)))
        .transpose()?;
    let vat = match change.vat.as_deref() {
        Some(code) => Some(a_vat(handle, code).await?),
        None => None,
    };
    let mut response = handle
        .conn()
        .query(format!(
            "UPDATE type::record('dealer_price', $id) SET
                 price = IF $set_price THEN <decimal>$price ELSE price END,
                 vat = IF $set_vat THEN $vat ELSE vat END,
                 version = version + 1
             WHERE version = $version RETURN {PRICE_FIELDS}"
        ))
        .bind(("id", change.id.clone()))
        .bind(("version", change.version))
        .bind(("set_price", price.is_some()))
        .bind(("price", price.unwrap_or_default().to_string()))
        .bind(("set_vat", vat.is_some()))
        .bind(("vat", vat.unwrap_or_default()))
        .await
        .map_err(AppError::from)?;
    let rows: Vec<Price> = response.take(0).map_err(AppError::from)?;
    rows.into_iter()
        .next()
        .ok_or_else(|| stale_or_gone(&change.id))
}

/// Close a catalog row, or open it again, at the version read (355).
pub async fn set_open(handle: &Handle, id: &str, version: i64, active: bool) -> Result<Price> {
    let mut response = handle
        .conn()
        .query(format!(
            "UPDATE type::record('dealer_price', $id) SET active = $active, version = version + 1
             WHERE version = $version RETURN {PRICE_FIELDS}"
        ))
        .bind(("id", id.to_string()))
        .bind(("version", version))
        .bind(("active", active))
        .await
        .map_err(AppError::from)?;
    let rows: Vec<Price> = response.take(0).map_err(AppError::from)?;
    rows.into_iter().next().ok_or_else(|| stale_or_gone(id))
}

// ─────────────────────────────── the tiers ─────────────────────────────

/// The four tiers and what each takes off; a tier nobody set takes nothing.
pub async fn tiers(handle: &Handle) -> Result<Vec<Tier>> {
    let mut response = handle
        .conn()
        .query("SELECT record::id(id) AS id, discount, version FROM dealer_tier")
        .await
        .map_err(AppError::from)?;
    let set: Vec<Tier> = response.take(0).map_err(AppError::from)?;
    Ok(TIERS
        .iter()
        .map(|tier| {
            let found = set.iter().find(|row| row.id == *tier);
            Tier {
                id: (*tier).to_string(),
                discount: found.map_or(Decimal::ZERO, |row| row.discount),
                version: found.map_or(0, |row| row.version),
            }
        })
        .collect())
}

/// What a tier takes off, 0 to 100 per cent.
pub async fn set_tier(handle: &Handle, change: TierChange) -> Result<Vec<Tier>> {
    let tier = a_tier(&change.id)?;
    if change.discount < Decimal::ZERO || change.discount > Decimal::ONE_HUNDRED {
        return Err(AppError::new("dealers.discount_out_of_range").on_field("discount"));
    }
    let written = handle
        .guarded(
            "LET $row = type::record('dealer_tier', $id);
             IF $version = 0 AND !record::exists($row) {
                 CREATE $row SET discount = <decimal>$discount, version = 1;
             } ELSE {
                 LET $moved = (UPDATE $row SET discount = <decimal>$discount,
                     version = version + 1
                     WHERE version = $version RETURN AFTER);
                 IF array::len($moved) = 0 {
                     THROW '{\"code\":\"dealers.stale\",\"field\":\"version\"}'
                 };
             };",
        )
        .bind("id", tier)
        .bind("discount", change.discount.to_string())
        .bind("version", change.version)
        .run()
        .await;
    if let Err(err) = written {
        if err.code == "db.duplicate" {
            return Err(AppError::new("dealers.stale").on_field("version"));
        }
        return Err(err);
    }
    tiers(handle).await
}

/// What a tier takes off, as a fraction of the price kept.
pub async fn discount_of(handle: &Handle, tier: &str) -> Result<Decimal> {
    Ok(tiers(handle)
        .await?
        .into_iter()
        .find(|row| row.id == tier)
        .map_or(Decimal::ZERO, |row| row.discount))
}

/// A price less a tier's discount, at the currency's places.
pub fn for_tier(price: Decimal, discount: Decimal, places: u32) -> Decimal {
    at_places(
        price * (Decimal::ONE_HUNDRED - discount) / Decimal::ONE_HUNDRED,
        places,
    )
}

/// An amount rounded to a currency's places and written with all of them:
/// 90 is 90.00 in lira.
pub fn at_places(amount: Decimal, places: u32) -> Decimal {
    let mut rounded =
        amount.round_dp_with_strategy(places, rust_decimal::RoundingStrategy::MidpointAwayFromZero);
    rounded.rescale(places);
    rounded
}

// ─────────────────────────────── the brand ─────────────────────────────

/// The brand page a dealer reads at the door: the workspace's own name, from
/// its record and never from what a caller said (docs/invariants.md 857),
/// and the text the business wrote.
#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BrandPage {
    pub name: String,
    pub text: Option<String>,
    pub currency: String,
}

pub async fn brand_page(ctx: &Ctx) -> Result<BrandPage> {
    let record = xlarge_platform::tenant::get_by_handle(ctx).await?;
    Ok(BrandPage {
        name: record.name,
        text: brand(ctx.handle()).await?.text,
        currency: record.base_currency,
    })
}

pub async fn brand(handle: &Handle) -> Result<Brand> {
    let mut response = handle
        .conn()
        .query("SELECT record::id(id) AS id, text, version FROM dealer_brand:workspace")
        .await
        .map_err(AppError::from)?;
    let row: Option<Brand> = response.take(0).map_err(AppError::from)?;
    Ok(row.unwrap_or(Brand {
        id: "workspace".into(),
        text: None,
        version: 0,
    }))
}

/// The brand page's text, at the version read (0 for none yet).
pub async fn set_brand(handle: &Handle, change: BrandChange) -> Result<Brand> {
    let text = tidy(change.text.flatten());
    if text
        .as_ref()
        .is_some_and(|text| text.chars().count() > 2000)
    {
        return Err(AppError::new("dealers.brand_too_long").on_field("text"));
    }
    handle
        .guarded(
            "LET $was = dealer_brand:workspace.version ?? 0;
             IF $was != $version { THROW '{\"code\":\"dealers.stale\",\"field\":\"version\"}' };
             UPSERT dealer_brand:workspace SET text = $text ?? NONE, version = $was + 1;",
        )
        .bind("version", change.version)
        .bind("text", text)
        .run()
        .await?;
    brand(handle).await
}
