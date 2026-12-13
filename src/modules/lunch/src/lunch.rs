//! The lunch order (spec 178, C49): a supplier, a menu with prices in minor
//! currency units, one order a person a day before the cut-off, a balance kept as a
//! ledger, and the day's order sent to its supplier.

use chrono::{DateTime, Utc};
use xlarge_platform::context::Ctx;
use xlarge_platform::db::Handle;
use xlarge_platform::error::{AppError, Result};
use xlarge_platform::outgoing::{self, Outgoing};
use xlarge_platform::page::{Cursor, Listing, Page};
use xlarge_platform::wire::tidy;

use crate::model::{
    Balance, BalanceRow, Cutoff, Day, DayOrder, DayOrderLite, DayView, Item, ItemEdit, Line, Menu,
    NewItem, NewLine, NewMenu, NewSupplier, Order, Sent, Supplier, SupplierEdit, TopUp,
};

/// Every lunch amount is an integer at this currency's declared places.
pub const CURRENCY: &str = "TRY";
pub const CURRENCY_PLACES: u32 = 2;

const SUPPLIER_FIELDS: &str = "record::id(id) AS id, name, email, phone, archived, version";
const MENU_FIELDS: &str = "record::id(id) AS id, day, \
     IF supplier = NONE THEN '' ELSE record::id(supplier) END AS supplier, \
     IF supplier = NONE THEN '' ELSE supplier.name END AS supplier_name, note, version";
const ITEM_FIELDS: &str =
    "record::id(id) AS id, name, price, currency ?? 'TRY' AS currency, vegetarian, version";

/// The most a price or a top-up may be, in minor currency units. The credit and the
/// dish already refuse more; this names it before the write.
const MOST_KURUS: i64 = 100_000_000;
const LINE_FIELDS: &str = "record::id(id) AS id, record::id(item) AS item, name, price, \
     currency ?? 'TRY' AS currency, quantity";
const ORDER_FIELDS: &str = "record::id(id) AS id, day, \
     IF person = NONE THEN '' ELSE record::id(person) END AS person, state, placed_at, \
     sent_at, version, 0 AS total, currency ?? 'TRY' AS currency, [] AS lines";

const DEFAULT_CUTOFF: &str = "10:00";

/// The person's purse, touched before a balance is read or a credit is
/// written. Two orders on different days both run this first, so the second
/// meets the first here and reads the balance the first has already changed.
pub const PURSE_LOCK: &str = "UPSERT type::record('lunch_purse', $person) SET touched += 1;";

fn day(text: &str) -> Result<String> {
    chrono::NaiveDate::parse_from_str(text.trim(), "%Y-%m-%d")
        .map(|day| day.format("%Y-%m-%d").to_string())
        .map_err(|_| AppError::new("lunch.not_a_day").on_field("day"))
}

/// The instant an order for `day` closes, where the workspace is.
pub fn closes_at(day: &str, cutoff: &str, timezone: &str) -> Option<DateTime<Utc>> {
    xlarge_platform::clock::instant(&format!("{day}T{cutoff}"), timezone)
}

pub async fn cutoff(handle: &Handle) -> Result<String> {
    let mut response = handle
        .conn()
        .query("SELECT VALUE cutoff FROM ONLY lunch_setting:the")
        .await
        .map_err(AppError::from)?;
    let cutoff: Option<String> = response.take(0).map_err(AppError::from)?;
    Ok(cutoff.unwrap_or_else(|| DEFAULT_CUTOFF.to_string()))
}

pub async fn set_cutoff(handle: &Handle, input: Cutoff) -> Result<String> {
    let cutoff = input.cutoff.trim().to_string();
    let right = cutoff.len() == 5
        && cutoff.as_bytes()[2] == b':'
        && cutoff[..2].parse::<u32>().is_ok_and(|hour| hour < 24)
        && cutoff[3..].parse::<u32>().is_ok_and(|minute| minute < 60);
    if !right {
        return Err(AppError::new("lunch.bad_cutoff").on_field("cutoff"));
    }
    handle
        .guarded(
            "UPSERT lunch_setting:the
                 SET cutoff = $cutoff, version = (version ?? 0) + 1;",
        )
        .bind("cutoff", cutoff.clone())
        .run()
        .await?;
    Ok(cutoff)
}

// ─────────────────────────── suppliers ───────────────────────────

pub async fn suppliers(handle: &Handle) -> Result<Vec<Supplier>> {
    let mut response = handle
        .conn()
        .query(format!(
            "SELECT {SUPPLIER_FIELDS} FROM lunch_supplier WHERE archived = false ORDER BY name"
        ))
        .await
        .map_err(AppError::from)?;
    response.take(0).map_err(AppError::from)
}

pub async fn create_supplier(handle: &Handle, input: NewSupplier) -> Result<Supplier> {
    let name = input.name.trim().to_string();
    if name.is_empty() || name.chars().count() > 200 {
        return Err(AppError::new("lunch.supplier_name").on_field("name"));
    }
    let email = tidy(input.email);
    if let Some(address) = email.as_deref()
        && (!address.contains('@') || address.len() < 3)
    {
        return Err(AppError::new("field.not_an_email").on_field("email"));
    }
    let phone = tidy(input.phone);
    let mut response = handle
        .conn()
        .query(format!(
            "CREATE lunch_supplier SET name = $name, email = $email, phone = $phone
             RETURN {SUPPLIER_FIELDS}"
        ))
        .bind(("name", name))
        .bind(("email", email))
        .bind(("phone", phone))
        .await
        .map_err(AppError::from)?;
    let made: Option<Supplier> = response.take(0).map_err(AppError::from)?;
    made.ok_or_else(|| AppError::internal("lunch.supplier_not_kept"))
}

/// Correct a supplier's name, e-mail, phone or archived flag, at the version
/// read. An archived supplier is not offered for a new menu.
pub async fn update_supplier(handle: &Handle, input: SupplierEdit) -> Result<Supplier> {
    let name = match input.name {
        Some(name) => {
            let name = name.trim().to_string();
            if name.is_empty() || name.chars().count() > 200 {
                return Err(AppError::new("lunch.supplier_name").on_field("name"));
            }
            Some(name)
        }
        None => None,
    };
    let set_email = input.email.is_some();
    let email = tidy(input.email);
    if let Some(address) = email.as_deref()
        && (!address.contains('@') || address.len() < 3)
    {
        return Err(AppError::new("field.not_an_email").on_field("email"));
    }
    let set_phone = input.phone.is_some();
    let phone = tidy(input.phone);
    let mut response = handle
        .conn()
        .query(format!(
            "UPDATE type::record('lunch_supplier', $id) SET
                 name = $name ?? name,
                 email = IF $set_email THEN $email ELSE email END,
                 phone = IF $set_phone THEN $phone ELSE phone END,
                 archived = $archived ?? archived,
                 version = version + 1
             WHERE version = $version
             RETURN {SUPPLIER_FIELDS}"
        ))
        .bind(("id", input.id))
        .bind(("version", input.version))
        .bind(("name", name))
        .bind(("set_email", set_email))
        .bind(("email", email))
        .bind(("set_phone", set_phone))
        .bind(("phone", phone))
        .bind(("archived", input.archived))
        .await
        .map_err(AppError::from)?;
    let found: Option<Supplier> = response.take(0).map_err(AppError::from)?;
    found.ok_or_else(|| AppError::conflict("lunch.stale").on_field("version"))
}

// ─────────────────────────── menus ───────────────────────────

pub async fn menus(handle: &Handle, page: &Page) -> Result<xlarge_platform::page::Listing<Menu>> {
    xlarge_platform::page::read(
        handle,
        xlarge_platform::page::Source {
            table: "lunch_menu",
            fields: MENU_FIELDS,
            order_by: "id",
            sort_key: xlarge_platform::page::SortKey::Id,
            newest_first: true,
            filter: &[],
        },
        page,
        Vec::new(),
        |row: &Menu| xlarge_platform::page::Cursor::by_id(row.id.clone()),
    )
    .await
}

pub async fn menu(handle: &Handle, text: &str) -> Result<Option<Menu>> {
    let day = day(text)?;
    let mut response = handle
        .conn()
        .query(format!(
            "SELECT {MENU_FIELDS} FROM lunch_menu WHERE day = $day"
        ))
        .bind(("day", day))
        .await
        .map_err(AppError::from)?;
    let rows: Vec<Menu> = response.take(0).map_err(AppError::from)?;
    Ok(rows.into_iter().next())
}

pub async fn create_menu(handle: &Handle, input: NewMenu) -> Result<Menu> {
    let day = day(&input.day)?;
    let supplier = input.supplier.trim().to_string();
    let note = tidy(input.note);
    handle
        .guarded(
            "LET $s = type::record('lunch_supplier', $supplier);
             IF !record::exists($s) OR $s.archived {
                 THROW '{\"code\":\"lunch.no_such_supplier\",\"field\":\"supplier\"}'
             };
             CREATE lunch_menu SET day = $day, supplier = $s, note = $note ?? NONE;",
        )
        .bind("day", day.clone())
        .bind("supplier", supplier)
        .bind("note", note)
        .run()
        .await
        .map_err(|err| match err.code.as_str() {
            "db.duplicate" => AppError::conflict("lunch.menu_exists").on_field("day"),
            _ => err,
        })?;
    menu(handle, &day)
        .await?
        .ok_or_else(|| AppError::internal("lunch.menu_not_kept"))
}

pub async fn items(handle: &Handle, menu: &str) -> Result<Vec<Item>> {
    let mut response = handle
        .conn()
        .query(format!(
            "SELECT {ITEM_FIELDS} FROM lunch_item
             WHERE menu = type::record('lunch_menu', $menu) ORDER BY name"
        ))
        .bind(("menu", menu.to_string()))
        .await
        .map_err(AppError::from)?;
    response.take(0).map_err(AppError::from)
}

pub async fn add_item(handle: &Handle, input: NewItem) -> Result<Item> {
    let day = day(&input.day)?;
    let name = input.name.trim().to_string();
    if name.is_empty() || name.chars().count() > 120 {
        return Err(AppError::new("lunch.item_name").on_field("name"));
    }
    if input.price < 0 {
        return Err(AppError::new("lunch.bad_price").on_field("price"));
    }
    if input.price > MOST_KURUS {
        return Err(AppError::new("lunch.too_much").on_field("price"));
    }
    handle
        .guarded(
            "LET $m = (SELECT VALUE id FROM lunch_menu WHERE day = $day)[0];
             IF $m IS NONE {
                 THROW '{\"code\":\"lunch.no_such_menu\",\"field\":\"day\"}'
             };
             CREATE lunch_item SET menu = $m, name = $name, price = $price,
                 vegetarian = $vegetarian;",
        )
        .bind("day", day.clone())
        .bind("name", name.clone())
        .bind("price", input.price)
        .bind("vegetarian", input.vegetarian)
        .run()
        .await
        .map_err(|err| match err.code.as_str() {
            "db.duplicate" => AppError::conflict("lunch.item_exists").on_field("name"),
            _ => err,
        })?;
    let mut response = handle
        .conn()
        .query(format!(
            "SELECT {ITEM_FIELDS} FROM lunch_item
             WHERE menu = type::record('lunch_menu', $menu) AND name_key = fn::fold_key($name)"
        ))
        .bind((
            "menu",
            menu(handle, &day)
                .await?
                .map(|menu| menu.id)
                .unwrap_or_default(),
        ))
        .bind(("name", name))
        .await
        .map_err(AppError::from)?;
    let rows: Vec<Item> = response.take(0).map_err(AppError::from)?;
    rows.into_iter()
        .next()
        .ok_or_else(|| AppError::internal("lunch.item_not_kept"))
}

pub async fn update_item(handle: &Handle, input: ItemEdit) -> Result<Item> {
    let name = tidy(input.name);
    if name
        .as_deref()
        .is_some_and(|name| name.is_empty() || name.chars().count() > 120)
    {
        return Err(AppError::new("lunch.item_name").on_field("name"));
    }
    if input.price.is_some_and(|price| price < 0) {
        return Err(AppError::new("lunch.bad_price").on_field("price"));
    }
    if input.price.is_some_and(|price| price > MOST_KURUS) {
        return Err(AppError::new("lunch.too_much").on_field("price"));
    }
    let mut response = handle
        .conn()
        .query(format!(
            "UPDATE type::record('lunch_item', $id)
                 SET name = $name ?? name, price = $price ?? price,
                     vegetarian = $vegetarian ?? vegetarian, version = version + 1
                 WHERE version = $version
             RETURN {ITEM_FIELDS}"
        ))
        .bind(("id", input.id.clone()))
        .bind(("version", input.version))
        .bind(("name", name))
        .bind(("price", input.price))
        .bind(("vegetarian", input.vegetarian))
        .await
        .map_err(AppError::from)?;
    let found: Option<Item> = response.take(0).map_err(AppError::from)?;
    found.ok_or_else(|| AppError::conflict("lunch.stale").on_field("version"))
}

pub async fn remove_item(handle: &Handle, id: &str) -> Result<()> {
    let key = id.trim().to_string();
    handle
        .guarded(
            "LET $i = type::record('lunch_item', $id);
             IF count(SELECT VALUE id FROM lunch_line WHERE item = $i LIMIT 1) > 0 {
                 THROW '{\"code\":\"lunch.item_ordered\",\"field\":\"id\"}'
             };
             DELETE $i;",
        )
        .bind("id", key)
        .run()
        .await?;
    Ok(())
}

// ─────────────────────────── orders ───────────────────────────

async fn lines_of(handle: &Handle, order: &str) -> Result<Vec<Line>> {
    let mut response = handle
        .conn()
        .query(format!(
            "SELECT {LINE_FIELDS} FROM lunch_line
             WHERE lunch_order = type::record('lunch_order', $order) ORDER BY name"
        ))
        .bind(("order", order.to_string()))
        .await
        .map_err(AppError::from)?;
    response.take(0).map_err(AppError::from)
}

fn total_of(lines: &[Line]) -> i64 {
    lines.iter().map(|line| line.price * line.quantity).sum()
}

pub async fn order_of(handle: &Handle, text: &str, person: &str) -> Result<Option<Order>> {
    let day = day(text)?;
    let mut response = handle
        .conn()
        .query(format!(
            "SELECT {ORDER_FIELDS} FROM lunch_order
             WHERE day = $day AND person = type::record('app_user', $person)"
        ))
        .bind(("day", day))
        .bind(("person", person.to_string()))
        .await
        .map_err(AppError::from)?;
    let found: Vec<Order> = response.take(0).map_err(AppError::from)?;
    let Some(mut order) = found.into_iter().next() else {
        return Ok(None);
    };
    order.lines = lines_of(handle, &order.id).await?;
    order.total = total_of(&order.lines);
    Ok(Some(order))
}

pub async fn day_view(handle: &Handle, text: &str, person: &str, timezone: &str) -> Result<Day> {
    let date = day(text)?;
    let cutoff = cutoff(handle).await?;
    let closes = closes_at(&date, &cutoff, timezone);
    let found = menu(handle, &date).await?;
    let items = match &found {
        Some(menu) => items(handle, &menu.id).await?,
        None => Vec::new(),
    };
    Ok(Day {
        day: date.clone(),
        menu: found,
        items,
        mine: order_of(handle, &date, person).await?,
        balance: balance(handle, person).await?,
        currency: CURRENCY.to_string(),
        closes_at: closes.unwrap_or_else(Utc::now),
        may_order: closes.is_some_and(|closes| handle.now() < closes),
    })
}

pub async fn place_order(
    handle: &Handle,
    person: &str,
    text: &str,
    asked: &[NewLine],
    timezone: &str,
) -> Result<Order> {
    let date = day(text)?;
    if asked.is_empty() {
        return Err(AppError::new("lunch.no_lines").on_field("lines"));
    }
    let cutoff = cutoff(handle).await?;
    let closes = closes_at(&date, &cutoff, timezone)
        .ok_or_else(|| AppError::internal("lunch.bad_cutoff"))?;
    if handle.now() >= closes {
        return Err(AppError::conflict("lunch.closed").on_field("day"));
    }
    let menu = menu(handle, &date)
        .await?
        .ok_or_else(|| AppError::not_found("lunch.no_such_menu").on_field("day"))?;
    let on_menu = items(handle, &menu.id).await?;
    let mut lines = Vec::new();
    for wanted in asked {
        let item = on_menu
            .iter()
            .find(|item| item.id == wanted.item.trim())
            .ok_or_else(|| AppError::new("lunch.item_not_on_menu").on_field("lines"))?;
        if wanted.quantity < 1 || wanted.quantity > 20 {
            return Err(AppError::new("lunch.bad_quantity").on_field("lines"));
        }
        lines.push((
            item.id.clone(),
            item.name.clone(),
            item.price,
            wanted.quantity,
        ));
    }
    let total: i64 = lines.iter().map(|(_, _, price, qty)| price * qty).sum();
    let balance = balance(handle, person).await?;
    if balance < total {
        return Err(AppError::conflict("lunch.balance_low").with("balance", balance));
    }
    let id = xlarge_platform::ids::new_id();
    handle
        .guarded(format!(
            "{PURSE_LOCK}
             LET $o = type::record('lunch_order', $id);
             LET $balance = math::sum((SELECT VALUE amount FROM lunch_credit
                 WHERE person = type::record('app_user', $person)));
             IF $balance < $total {{
                 THROW '{{\"code\":\"lunch.balance_low\"}}'
             }};
             IF count(SELECT VALUE id FROM lunch_order
                      WHERE day = $day AND person = type::record('app_user', $person)) > 0 {{
                 THROW '{{\"code\":\"lunch.already_ordered\",\"field\":\"day\"}}'
             }};
             CREATE $o SET day = $day, person = type::record('app_user', $person);
             FOR $line IN $lines {{
                 CREATE lunch_line SET lunch_order = $o, item = type::record('lunch_item', $line.item),
                     name = $line.name, price = $line.price, quantity = $line.quantity;
             }};
             IF $total != 0 {{
                 CREATE lunch_credit SET person = type::record('app_user', $person), amount = -$total,
                     reason = 'order', lunch_order = $o, created_by = type::record('app_user', $person);
             }};"
        ))
        .bind("id", &id)
        .bind("day", date.clone())
        .bind("person", person.to_string())
        .bind("total", total)
        .bind(
            "lines",
            lines
                .iter()
                .map(|(item, name, price, quantity)| {
                    serde_json::json!({
                        "item": item, "name": name, "price": price, "quantity": quantity
                    })
                })
                .collect::<Vec<_>>(),
        )
        .run()
        .await
        .map_err(|err| match err.code.as_str() {
            "db.duplicate" => AppError::conflict("lunch.already_ordered").on_field("day"),
            _ => err,
        })?;
    let order = order_of(handle, &date, person)
        .await?
        .ok_or_else(|| AppError::internal("lunch.order_not_kept"))?;
    Ok(order)
}

pub async fn cancel_order(
    handle: &Handle,
    person: &str,
    id: &str,
    version: i64,
    timezone: &str,
) -> Result<Order> {
    let mut response = handle
        .conn()
        .query(format!(
            "SELECT {ORDER_FIELDS} FROM ONLY type::record('lunch_order', $id)"
        ))
        .bind(("id", id.trim().to_string()))
        .await
        .map_err(AppError::from)?;
    let found: Option<Order> = response.take(0).map_err(AppError::from)?;
    let order = found.ok_or_else(|| AppError::not_found("lunch.no_such_order"))?;
    if order.person != person {
        return Err(AppError::forbidden("lunch.not_yours"));
    }
    if order.state != "placed" {
        return Err(AppError::conflict("lunch.not_placed"));
    }
    let cutoff = cutoff(handle).await?;
    let closes = closes_at(&order.day, &cutoff, timezone)
        .ok_or_else(|| AppError::internal("lunch.bad_cutoff"))?;
    if handle.now() >= closes {
        return Err(AppError::conflict("lunch.closed").on_field("day"));
    }
    let lines = lines_of(handle, &order.id).await?;
    let refund = total_of(&lines);
    let order_id = order.id.clone();
    handle
        .guarded(format!(
            "{PURSE_LOCK}
             LET $touched = (UPDATE type::record('lunch_order', $id)
                 SET state = 'cancelled', version = version + 1
                 WHERE version = $version AND state = 'placed' RETURN VALUE id);
             IF array::len($touched) = 0 {{
                 THROW '{{\"code\":\"lunch.stale\",\"field\":\"version\"}}'
             }};
             IF $refund != 0 {{
                 CREATE lunch_credit SET person = type::record('app_user', $person), amount = $refund,
                     reason = 'cancel', lunch_order = type::record('lunch_order', $id),
                     created_by = type::record('app_user', $person);
             }};"
        ))
        .bind("id", order_id.clone())
        .bind("version", version)
        .bind("person", person.to_string())
        .bind("refund", refund)
        .run()
        .await?;
    order_of(handle, &order.day, person)
        .await?
        .ok_or_else(|| AppError::internal("lunch.order_not_kept"))
}

// ─────────────────────────── the balance ───────────────────────────

pub async fn balance(handle: &Handle, person: &str) -> Result<i64> {
    let mut response = handle
        .conn()
        .query(
            "RETURN math::sum((SELECT VALUE amount FROM lunch_credit
                 WHERE person = type::record('app_user', $person)));",
        )
        .bind(("person", person.to_string()))
        .await
        .map_err(AppError::from)?;
    let total: Option<i64> = response.take(0).map_err(AppError::from)?;
    Ok(total.unwrap_or(0))
}

/// Everybody's balance, one page at a time, ordered by the person. A caller
/// who asks for the next page hands back the cursor from the page before.
pub async fn balances(handle: &Handle, page: &Page) -> Result<Listing<BalanceRow>> {
    let mut response = match page.cursor.as_deref() {
        Some(cursor) => {
            let at = Cursor::decode(cursor)?;
            handle
                .conn()
                .query(
                    "SELECT record::id(person) AS person,
                         array::first(array::group(person.name)) AS name,
                         math::sum(amount) AS balance, array::first(array::group('TRY')) AS currency
                     FROM lunch_credit
                     WHERE person IS NOT NONE AND person > type::record('app_user', $after)
                     GROUP BY person ORDER BY person LIMIT $probe TIMEOUT 30s",
                )
                .bind(("after", at.id))
                .bind(("probe", page.probe()))
                .await
                .map_err(AppError::from)?
                .check()
                .map_err(AppError::from)
        }
        None => handle
            .conn()
            .query(
                "SELECT record::id(person) AS person,
                         array::first(array::group(person.name)) AS name,
                         math::sum(amount) AS balance, array::first(array::group('TRY')) AS currency
                     FROM lunch_credit WHERE person IS NOT NONE
                     GROUP BY person ORDER BY person LIMIT $probe TIMEOUT 30s",
            )
            .bind(("probe", page.probe()))
            .await
            .map_err(AppError::from)?
            .check()
            .map_err(AppError::from),
    }?;
    let rows: Vec<BalanceRow> = response.take(0).map_err(AppError::from)?;
    Ok(Listing::from_probe(rows, page, |row| {
        Cursor::by_id(row.person.clone())
    }))
}

pub async fn top_up(handle: &Handle, by: &str, input: TopUp) -> Result<Balance> {
    if input.amount <= 0 {
        return Err(AppError::new("lunch.bad_amount").on_field("amount"));
    }
    if input.amount > MOST_KURUS {
        return Err(AppError::new("lunch.too_much").on_field("amount"));
    }
    let person = input.person.trim().to_string();
    let response = handle
        .guarded(format!(
            "{PURSE_LOCK}
             LET $p = type::record('app_user', $person);
             IF !record::exists($p) {{
                 THROW '{{\"code\":\"lunch.no_such_person\",\"field\":\"person\"}}'
             }};
             CREATE lunch_credit SET person = $p, amount = $amount, reason = 'top_up',
                 note = $note ?? NONE, created_by = type::record('app_user', $by);"
        ))
        .bind("person", person.clone())
        .bind("by", by.to_string())
        .bind("amount", input.amount)
        .bind("note", tidy(input.note))
        .run()
        .await?;
    let _ = response;
    Ok(Balance {
        person: person.clone(),
        balance: balance(handle, &person).await?,
        currency: CURRENCY.to_string(),
    })
}

// ─────────────────────────── the day, and sending it ───────────────────────────

pub async fn day_orders(handle: &Handle, text: &str, timezone: &str) -> Result<DayView> {
    let date = day(text)?;
    let found = menu(handle, &date).await?;
    let mut response = handle
        .conn()
        .query(
            "SELECT record::id(id) AS id, record::id(person) AS person, person.name AS name,
                 state FROM lunch_order WHERE day = $day AND state IN ['placed', 'sent']
             ORDER BY person",
        )
        .bind(("day", date.clone()))
        .await
        .map_err(AppError::from)?;
    let rows: Vec<DayOrderLite> = response.take(0).map_err(AppError::from)?;
    let mut orders = Vec::new();
    for row in rows {
        let lines = lines_of(handle, &row.id).await?;
        orders.push(DayOrder {
            id: row.id,
            person: row.person,
            name: row.name,
            state: row.state,
            total: total_of(&lines),
            currency: CURRENCY.to_string(),
            lines,
        });
    }
    let total = orders.iter().map(|order| order.total).sum();
    let sent = !orders.is_empty() && orders.iter().all(|order| order.state == "sent");
    let cutoff = cutoff(handle).await?;
    Ok(DayView {
        day: date.clone(),
        supplier: found.as_ref().map(|menu| menu.supplier.clone()),
        supplier_name: found.as_ref().map(|menu| menu.supplier_name.clone()),
        orders,
        total,
        currency: CURRENCY.to_string(),
        sent,
        closes_at: closes_at(&date, &cutoff, timezone),
    })
}

/// Send one day's placed orders to its supplier, and mark them sent. Only
/// after the cut-off, so nobody's order changes under the supplier's eyes.
pub async fn send(ctx: &Ctx, text: &str) -> Result<Sent> {
    let date = day(text)?;
    let handle = ctx.handle();
    let view = day_orders(handle, &date, ctx.timezone()).await?;
    let menu = menu(handle, &date)
        .await?
        .ok_or_else(|| AppError::not_found("lunch.no_such_menu").on_field("day"))?;
    let cutoff = cutoff(handle).await?;
    let closes = closes_at(&date, &cutoff, ctx.timezone())
        .ok_or_else(|| AppError::internal("lunch.bad_cutoff"))?;
    if ctx.now() < closes {
        return Err(AppError::conflict("lunch.too_early").on_field("day"));
    }
    let placed: Vec<&DayOrder> = view
        .orders
        .iter()
        .filter(|order| order.state == "placed")
        .collect();
    if placed.is_empty() {
        return Err(AppError::conflict("lunch.nothing_to_send").on_field("day"));
    }
    // The ids just read, in a stable order. They are what the mail is about,
    // so a later batch the same day is a different mail, and they are the
    // only rows marked sent.
    let mut ids: Vec<String> = placed.iter().map(|order| order.id.clone()).collect();
    ids.sort();
    let about = format!("lunch:{date}:{}", ids.join(","));
    let mut response = handle
        .conn()
        .query(format!(
            "SELECT {SUPPLIER_FIELDS} FROM ONLY type::record('lunch_supplier', $id)"
        ))
        .bind(("id", menu.supplier.clone()))
        .await
        .map_err(AppError::from)?;
    let supplier: Option<Supplier> = response.take(0).map_err(AppError::from)?;
    let address = supplier
        .and_then(|supplier| supplier.email)
        .ok_or_else(|| AppError::new("lunch.supplier_no_email").on_field("supplier"))?;

    let say = |code: &str, params: &[(&str, &str)]| {
        xlarge_platform::i18n::say_from(crate::dictionary, ctx.language(), code, params)
    };
    let mut body = String::new();
    for order in &placed {
        for line in &order.lines {
            body.push_str(&say(
                "lunch.mail.line",
                &[
                    ("person", order.name.as_deref().unwrap_or(&order.person)),
                    ("name", &line.name),
                    ("quantity", &line.quantity.to_string()),
                    ("amount", &(line.price * line.quantity).to_string()),
                ],
            ));
            body.push('\n');
        }
    }
    body.push_str(&say(
        "lunch.mail.total",
        &[(
            "total",
            &placed
                .iter()
                .map(|order| order.total)
                .sum::<i64>()
                .to_string(),
        )],
    ));
    let sent_to = address.clone();
    outgoing::queue(
        ctx,
        Outgoing {
            kind: "lunch.order".into(),
            about,
            address,
            subject: say("lunch.mail.subject", &[("day", &date)]),
            body,
            files: Vec::new(),
            draft: false,
            for_whom: None,
        },
    )
    .await?;
    let count = placed.len() as i64;
    let total = placed.iter().map(|order| order.total).sum();
    handle
        .guarded(
            "UPDATE lunch_order SET state = 'sent', sent_at = time::now(), version = version + 1
                 WHERE day = $day AND state = 'placed' AND record::id(id) IN $ids;",
        )
        .bind("day", date.clone())
        .bind("ids", ids)
        .run()
        .await?;
    Ok(Sent {
        day: date,
        orders: count,
        total,
        currency: CURRENCY.to_string(),
        address: sent_to,
    })
}
