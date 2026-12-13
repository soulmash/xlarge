//! The weighbridge (spec 127): weighing tickets numbered KNT-2026-0001 with
//! a vehicle's plate, a partner and a product where named, in or out; the
//! first and the second weight in grams or kilograms, whole grams stored; deleted
//! only by a manager, softly, with the reason, a second deletion no fault
//! and the number never used again.

use surrealdb::types::SurrealValue;
use xlarge_platform::company::{self, READ_IN};
use xlarge_platform::context::Ctx;
use xlarge_platform::db::Handle;
use xlarge_platform::error::{AppError, Result};
use xlarge_platform::page::{Cursor, Listing, Page};
use xlarge_platform::series;
use xlarge_platform::wire::tidy;

use crate::model::{Deleting, Filter, NewTicket, Second, Ticket, TicketRow};

/// The tickets' numbers: KNT-2026-0001.
pub const SERIES: &str = "weighbridge.weighing";

const FIELDS: &str = "record::id(id) AS id, record::id(company ?? company:the) AS company, code, plate, partner, partner_name, product, \
     product_name, direction, unit, first_g, second_g, note, deleted_at, reason, created_at, version";

const STALE: &str = "{\"code\":\"weighbridge.stale\",\"field\":\"version\"}";

/// The heaviest a weighing can be: two hundred tonnes.
pub const MOST_KG: i64 = 200_000;

async fn the_series(handle: &Handle, key: &str) -> Result<()> {
    series::ensure(
        handle,
        series::NewSeries {
            key: key.into(),
            prefix: "KNT-".into(),
            padding: 4,
            reset: series::Reset::Yearly,
            show_period: true,
        },
    )
    .await
    .map(|_| ())
}

/// The net of two weights: the heavier less the lighter.
pub fn net(first: i64, second: Option<i64>) -> Option<i64> {
    second.map(|second| (first - second).abs())
}

pub async fn row(handle: &Handle, id: &str) -> Result<TicketRow> {
    let (open, companies) = company::bound(handle);
    let mut found = handle
        .company_read()
        .conn()
        .query(format!(
            "SELECT {FIELDS} FROM type::record('weighing', $id) WHERE {READ_IN}"
        ))
        .bind(("id", id.trim().to_string()))
        .bind(("xl_open", open))
        .bind(("xl_companies", companies))
        .await
        .map_err(AppError::from)?;
    let one: Option<TicketRow> = found.take(0).map_err(AppError::from)?;
    one.ok_or_else(|| AppError::not_found("weighbridge.no_such_ticket").with("id", id))
}

fn in_ticket_unit(grams: i64, unit: &str) -> i64 {
    if unit == "g" { grams } else { grams / 1000 }
}

fn shown(row: TicketRow) -> Ticket {
    let first = in_ticket_unit(row.first_g, &row.unit);
    let second = row.second_g.map(|grams| in_ticket_unit(grams, &row.unit));
    let net = net(row.first_g, row.second_g).map(|grams| in_ticket_unit(grams, &row.unit));
    Ticket {
        first,
        second,
        net,
        awaiting_second: row.second_g.is_none() && row.deleted_at.is_none(),
        live: row.deleted_at.is_none(),
        row,
    }
}

pub async fn ticket(ctx: &Ctx, id: &str) -> Result<Ticket> {
    Ok(shown(row(ctx.handle(), id).await?))
}

/// The tickets, the latest first, in, out or both, the deleted ones only
/// when asked; searched by number and plate.
pub async fn list(ctx: &Ctx, filter: Filter) -> Result<Listing<Ticket>> {
    let page = Page {
        cursor: filter.cursor.clone(),
        limit: filter.limit.and_then(|limit| u32::try_from(limit).ok()),
        query: filter.query.clone(),
    };
    let mut conditions: Vec<&'static str> = vec![READ_IN];
    let mut binds = page.query_binds();
    company::extend_binds(ctx.handle(), &mut binds);
    if !filter.deleted.unwrap_or(false) {
        conditions.push("deleted_at = NONE");
    }
    if let Some(direction) = tidy(filter.direction).filter(|one| one != "all") {
        conditions.push("direction = $direction");
        binds.push(("direction", serde_json::json!(direction)));
    }
    if page.searched().is_some() {
        conditions.push(
            "(fn::fold_key(code) CONTAINS fn::fold_key($query)
              OR fn::fold_key(plate) CONTAINS fn::fold_key($query))",
        );
    }
    let listing = xlarge_platform::page::read(
        ctx.handle(),
        xlarge_platform::page::Source {
            table: "weighing",
            fields: FIELDS,
            order_by: "id",
            sort_key: xlarge_platform::page::SortKey::Id,
            newest_first: true,
            filter: &conditions,
        },
        &page,
        binds,
        |row: &TicketRow| Cursor::by_id(row.id.clone()),
    )
    .await?;
    let rows = listing.rows.into_iter().map(shown).collect();
    Ok(Listing {
        rows,
        next_cursor: listing.next_cursor,
    })
}

fn a_weight(value: i64, unit: &str, field: &str) -> Result<i64> {
    let valid = match unit {
        "g" => (1..=MOST_KG * 1000).contains(&value),
        "kg" => (1..=MOST_KG).contains(&value),
        _ => false,
    };
    if !valid {
        return Err(AppError::new("weighbridge.bad_weight").on_field(field));
    }
    Ok(if unit == "kg" { value * 1000 } else { value })
}

/// A new ticket, numbered: in unless said (1047), its first weight and,
/// where the vehicle was weighed twice at once, its second.
pub async fn create(ctx: &Ctx, input: NewTicket) -> Result<Ticket> {
    let handle = ctx.handle();
    let plate: String = input
        .plate
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect::<String>()
        .to_uppercase();
    if plate.is_empty() || plate.chars().count() > 20 {
        return Err(AppError::new("weighbridge.say_plate").on_field("plate"));
    }
    let direction = tidy(input.direction).unwrap_or_else(|| "in".into());
    if direction != "in" && direction != "out" {
        return Err(AppError::new("weighbridge.in_or_out").on_field("direction"));
    }
    let unit = tidy(input.unit).unwrap_or_else(|| "kg".into());
    if unit != "g" && unit != "kg" {
        return Err(AppError::new("weighbridge.bad_unit").on_field("unit"));
    }
    let first = a_weight(input.first, &unit, "first")?;
    let second = input
        .second
        .map(|value| a_weight(value, &unit, "second"))
        .transpose()?;
    // The names are copied here, into the same statement as the ticket. A
    // later rename of the partner or the product does not change the ticket.
    let (partner, partner_name) = match tidy(input.partner) {
        Some(id) => {
            let found = xlarge_module_partners::published::by_id(handle, &id)
                .await?
                .ok_or_else(|| {
                    AppError::not_found("weighbridge.no_such_partner").on_field("partner")
                })?;
            (Some(found.id), Some(found.name))
        }
        None => (None, None),
    };
    let (product, product_name) = match tidy(input.product) {
        Some(id) if ctx.workspace_has("products") => {
            let found = xlarge_module_products::published::by_id(handle, &id)
                .await?
                .ok_or_else(|| {
                    AppError::not_found("weighbridge.no_such_product").on_field("product")
                })?;
            (Some(found.id), Some(found.name))
        }
        Some(_) => {
            return Err(AppError::not_found("weighbridge.no_such_product").on_field("product"));
        }
        None => (None, None),
    };
    let company_id = company::write_company(handle, None)?;
    let series_key = company::series_key(SERIES, &company_id);
    the_series(handle, &series_key).await?;
    let period = series::period_now(handle, &series_key, ctx.timezone()).await?;
    let take = series::taking(&series_key, &period, "code")?;
    let id = xlarge_platform::ids::new_id();
    let _one_at_a_time = series::hold(handle).await;
    handle
        .guarded(format!(
            "{take}
             CREATE type::record('weighing', $id) SET company = type::record('company', $company),
                 code = $code, plate = $plate,
                 partner = $partner ?? NONE, partner_name = $partner_name ?? NONE,
                 product = $product ?? NONE, product_name = $product_name ?? NONE,
                 direction = $direction, unit = $unit,
                 first_g = $first, second_g = $second ?? NONE, note = $note ?? NONE,
                 created_by = type::record('app_user', $me);"
        ))
        .bind("id", &id)
        .bind("company", &company_id)
        .bind("plate", plate)
        .bind("partner", partner)
        .bind("partner_name", partner_name)
        .bind("product", product)
        .bind("product_name", product_name)
        .bind("direction", direction)
        .bind("unit", unit)
        .bind("first", first)
        .bind("second", second)
        .bind("note", tidy(input.note))
        .bind("me", ctx.actor())
        .run()
        .await?;
    ticket(ctx, &id).await
}

/// The second weight, typed once, at the version read.
pub async fn second(ctx: &Ctx, input: Second) -> Result<Ticket> {
    let was = row(ctx.handle(), &input.id).await?;
    company::write_company(ctx.handle(), Some(&was.company))?;
    if was.deleted_at.is_some() {
        return Err(AppError::new("weighbridge.deleted").on_field("second"));
    }
    if was.second_g.is_some() {
        return Err(AppError::new("weighbridge.second_once").on_field("second"));
    }
    let grams = a_weight(input.second, &was.unit, "second")?;
    ctx.handle()
        .guarded(format!(
            "LET $kept = (UPDATE type::record('weighing', $id) SET second_g = $grams,
                 version = version + 1
                 WHERE version = $version AND second_g = NONE AND deleted_at = NONE
                 RETURN VALUE id);
             IF array::len($kept) = 0 {{ THROW '{STALE}' }};"
        ))
        .bind("id", &was.id)
        .bind("version", input.version)
        .bind("grams", grams)
        .run()
        .await?;
    ticket(ctx, &was.id).await
}

/// Deleted by a manager, softly, with the reason (the action's permission
/// is the admin's); one deleted already deletes nothing and is no fault
/// (917). Answers how many went.
pub async fn delete(ctx: &Ctx, input: Deleting) -> Result<serde_json::Value> {
    let was = row(ctx.handle(), &input.id).await?;
    company::write_company(ctx.handle(), Some(&was.company))?;
    let reason = input.reason.trim();
    if reason.is_empty() || reason.chars().count() > 500 {
        return Err(AppError::new("weighbridge.say_why").on_field("reason"));
    }
    if was.deleted_at.is_some() {
        return Ok(serde_json::json!({ "deleted": 0 }));
    }
    let mut done = ctx
        .handle()
        .guarded(
            "UPDATE type::record('weighing', $id) SET deleted_at = time::now(),
                 deleted_by = type::record('app_user', $me), reason = $reason,
                 version = version + 1
             WHERE deleted_at = NONE RETURN VALUE record::id(id);",
        )
        .bind("id", &was.id)
        .bind("me", ctx.actor())
        .bind("reason", reason)
        .run()
        .await?;
    let gone: Vec<String> = done.take(0)?;
    Ok(serde_json::json!({
        "deleted": gone.len(),
        "next": { "screen": "screen:weighbridge.list" },
    }))
}

pub async fn convert_kilograms(handle: &Handle) -> Result<()> {
    handle
        .guarded(
            "UPDATE weighing SET unit = 'kg', first_g = first_kg * 1000,
                 second_g = IF second_kg = NONE THEN NONE ELSE second_kg * 1000 END,
                 first_kg = NONE, second_kg = NONE,
                 company = company ?? type::record('company', 'the'),
                 version = version + 1
             WHERE first_g = NONE AND first_kg != NONE;",
        )
        .run()
        .await?;
    Ok(())
}

#[derive(Debug, serde::Deserialize, SurrealValue)]
struct NameGap {
    id: String,
    partner: Option<String>,
    product: Option<String>,
    partner_name: Option<String>,
    product_name: Option<String>,
}

/// Copy a partner's or a product's name onto a ticket that has the id and
/// not the name. A ticket written by `create` already has both. This is for
/// a ticket stored before the names were kept, and it is safe to run on
/// every boot: a name already there is not touched, and a deleted ticket is
/// left as it was (an update of one is refused).
pub async fn copy_missing_names(handle: &Handle) -> Result<()> {
    let mut response = handle
        .conn()
        .query(
            "SELECT record::id(id) AS id, partner, partner_name, product, product_name
             FROM weighing
             WHERE deleted_at = NONE AND (
                 (partner != NONE AND partner_name = NONE)
                 OR (product != NONE AND product_name = NONE)
             )",
        )
        .await
        .map_err(AppError::from)?;
    let gaps: Vec<NameGap> = response.take(0).map_err(AppError::from)?;
    for gap in gaps {
        let partner_name = match &gap.partner {
            Some(id) if gap.partner_name.is_none() => {
                xlarge_module_partners::published::by_id(handle, id)
                    .await?
                    .map(|partner| partner.name)
            }
            _ => None,
        };
        let product_name = match &gap.product {
            Some(id) if gap.product_name.is_none() => {
                xlarge_module_products::published::by_id(handle, id)
                    .await?
                    .map(|product| product.name)
            }
            _ => None,
        };
        if partner_name.is_none() && product_name.is_none() {
            continue;
        }
        handle
            .guarded(
                "UPDATE type::record('weighing', $id) SET
                     partner_name = IF partner_name = NONE THEN $partner_name ELSE partner_name END,
                     product_name = IF product_name = NONE THEN $product_name ELSE product_name END,
                     version = version + 1
                 WHERE deleted_at = NONE AND (
                     (partner != NONE AND partner_name = NONE)
                     OR (product != NONE AND product_name = NONE)
                 );",
            )
            .bind("id", &gap.id)
            .bind("partner_name", partner_name)
            .bind("product_name", product_name)
            .run()
            .await?;
    }
    Ok(())
}
