//! The lunch order (spec 178, C49): a supplier, a priced menu, one order a
//! person a day before the cut-off, a balance in whole minor currency units and the order
//! sent to its supplier, against a fake clock.

use xlarge_module_lunch::lunch;
use xlarge_module_lunch::model::{
    Cutoff, ItemEdit, NewItem, NewLine, NewMenu, NewSupplier, SupplierEdit, TopUp,
};
use xlarge_platform::clock::Clock;
use xlarge_platform::context::Ctx;
use xlarge_platform::db::{Db, Handle, TenantId};
use xlarge_platform::error::Result;
use xlarge_platform::files::Store;
use xlarge_platform::identity::{self, NewUser, Role};
use xlarge_platform::page::Page;
use xlarge_platform::tenant::{self, NewTenant};

struct World {
    db: Db,
    handle: Handle,
    person: String,
    ctx: Ctx,
}

async fn ready(at: &str) -> Result<World> {
    let db = Db::in_memory()
        .await?
        .with_clock(Clock::fixed(at).expect("an instant"));
    tenant::create(
        &db,
        NewTenant {
            key: "acme".into(),
            name: "Acme".into(),
            timezone: None,
            base_currency: None,
            state: None,
        },
    )
    .await?;
    let handle = db.tenant(&TenantId::parse("acme")?).await?;
    identity::migrate(&handle).await?;
    xlarge_module_lunch::migrate(&handle).await?;
    identity::create_user(
        &handle,
        NewUser {
            email: "ayse@example.com".into(),
            name: "Ayse Kaya".into(),
            role: Role::Staff,
            password: Some("a long enough password".into()),
        },
    )
    .await?;
    let grant = identity::sign_in(&handle, "ayse@example.com", "a long enough password").await?;
    let ctx = Ctx::open(&db, &Store::in_memory(), "acme", &grant.token).await?;
    let person = identity::list_users(&handle)
        .await?
        .into_iter()
        .find(|user| user.email == "ayse@example.com")
        .expect("the person")
        .id;
    Ok(World {
        db,
        handle,
        person,
        ctx,
    })
}

async fn menu(w: &World) -> Result<(String, String, String)> {
    let supplier = lunch::create_supplier(
        &w.handle,
        NewSupplier {
            name: "Lentil Kitchen".into(),
            email: Some("orders@lentil.example".into()),
            phone: None,
        },
    )
    .await?;
    lunch::create_menu(
        &w.handle,
        NewMenu {
            day: "2026-10-15".into(),
            supplier: supplier.id.clone(),
            note: None,
        },
    )
    .await?;
    let soup = lunch::add_item(
        &w.handle,
        NewItem {
            day: "2026-10-15".into(),
            name: "Lentil soup".into(),
            price: 1_250,
            vegetarian: true,
        },
    )
    .await?;
    let rice = lunch::add_item(
        &w.handle,
        NewItem {
            day: "2026-10-15".into(),
            name: "Rice".into(),
            price: 750,
            vegetarian: true,
        },
    )
    .await?;
    Ok((supplier.id, soup.id, rice.id))
}

#[tokio::test]
async fn a_person_orders_before_the_cut_off_and_its_balance_comes_back_on_cancel() -> Result<()> {
    let w = ready("2026-10-15T09:00:00Z").await?;
    let (_, soup, rice) = menu(&w).await?;
    assert_eq!(lunch::cutoff(&w.handle).await?, "10:00");
    assert_eq!(lunch::balance(&w.handle, &w.person).await?, 0);

    // No money, no order.
    let refused = lunch::place_order(
        &w.handle,
        &w.person,
        "2026-10-15",
        &[NewLine {
            item: soup.clone(),
            quantity: 2,
        }],
        "UTC",
    )
    .await
    .unwrap_err();
    assert_eq!(refused.code, "lunch.balance_low");

    let topped = lunch::top_up(
        &w.handle,
        &w.person,
        TopUp {
            person: w.person.clone(),
            amount: 5_000,
            note: None,
        },
    )
    .await?;
    assert_eq!(topped.balance, 5_000);
    assert_eq!(topped.currency, "TRY");
    assert_eq!((lunch::CURRENCY, lunch::CURRENCY_PLACES), ("TRY", 2));

    // Two soups and one rice: 3 250 minor currency units, taken from the balance.
    let ordered = lunch::place_order(
        &w.handle,
        &w.person,
        "2026-10-15",
        &[
            NewLine {
                item: soup.clone(),
                quantity: 2,
            },
            NewLine {
                item: rice.clone(),
                quantity: 1,
            },
        ],
        "UTC",
    )
    .await?;
    assert_eq!(ordered.total, 3_250);
    assert_eq!(ordered.state, "placed");
    assert_eq!(ordered.currency, "TRY");
    assert!(ordered.lines.iter().all(|line| line.currency == "TRY"));
    assert_eq!(lunch::balance(&w.handle, &w.person).await?, 1_750);
    let day = lunch::day_view(&w.handle, "2026-10-15", &w.person, "UTC").await?;
    assert_eq!(day.currency, "TRY");
    assert!(day.items.iter().all(|item| item.currency == "TRY"));
    let balances = lunch::balances(&w.handle, &Page::default()).await?;
    assert_eq!(balances.rows.len(), 1);
    assert_eq!(
        (balances.rows[0].balance, balances.rows[0].currency.as_str()),
        (1_750, "TRY")
    );

    let mut response = w
        .handle
        .conn()
        .query(
            "SELECT VALUE currency FROM lunch_item;
             SELECT VALUE currency FROM lunch_line;
             SELECT VALUE currency FROM lunch_order;
             SELECT VALUE currency FROM lunch_credit;",
        )
        .await?;
    for index in 0..4 {
        let currencies: Vec<String> = response.take(index)?;
        assert!(!currencies.is_empty());
        assert!(currencies.iter().all(|currency| currency == "TRY"));
    }

    let non_try = match w
        .handle
        .guarded(
            "UPDATE type::record('lunch_item', $id)
             SET currency = 'USD', version = version + 1;",
        )
        .bind("id", soup.clone())
        .run()
        .await
    {
        Err(error) => error,
        Ok(_) => panic!("another currency is not lunch money"),
    };
    assert!(non_try.code.starts_with("db."));
    let fractional = match w
        .handle
        .guarded(
            "UPDATE type::record('lunch_item', $id)
             SET price = 10.5, version = version + 1;",
        )
        .bind("id", soup.clone())
        .run()
        .await
    {
        Err(error) => error,
        Ok(_) => panic!("a fractional kurus is not lunch money"),
    };
    assert!(fractional.code.starts_with("db."));

    // The same day again is refused.
    let twice = lunch::place_order(
        &w.handle,
        &w.person,
        "2026-10-15",
        &[NewLine {
            item: soup.clone(),
            quantity: 1,
        }],
        "UTC",
    )
    .await
    .unwrap_err();
    assert_eq!(twice.code, "lunch.already_ordered");

    // Cancel before the cut-off gives it all back.
    let cancelled =
        lunch::cancel_order(&w.handle, &w.person, &ordered.id, ordered.version, "UTC").await?;
    assert_eq!(cancelled.state, "cancelled");
    assert_eq!(lunch::balance(&w.handle, &w.person).await?, 5_000);
    // A cancelled order is not placed, so it is not cancelled twice.
    let again = lunch::cancel_order(&w.handle, &w.person, &ordered.id, cancelled.version, "UTC")
        .await
        .unwrap_err();
    assert_eq!(again.code, "lunch.not_placed");
    Ok(())
}

/// Schema 2 rows already held whole kurus. Schema 3 labels them TRY once,
/// without changing an amount, and a repeated migration leaves them alone.
#[tokio::test]
async fn old_lunch_rows_gain_try_once_without_changing_amounts() -> Result<()> {
    let w = ready("2026-10-15T09:00:00Z").await?;
    menu(&w).await?;
    w.handle
        .guarded(
            "DEFINE FIELD OVERWRITE currency ON lunch_item TYPE option<string> DEFAULT NONE;
             DEFINE FIELD OVERWRITE currency ON lunch_order TYPE option<string> DEFAULT NONE;
             DEFINE FIELD OVERWRITE currency ON lunch_line TYPE option<string> DEFAULT NONE;
             DEFINE FIELD OVERWRITE currency ON lunch_credit TYPE option<string> DEFAULT NONE;
             LET $menu = (SELECT VALUE id FROM lunch_menu WHERE day = '2026-10-15')[0];
             LET $person = type::record('app_user', $person);
             CREATE lunch_item:old_item SET menu = $menu, name = 'Old soup', price = 100,
                 vegetarian = false;
             CREATE lunch_order:old_order SET day = '2026-10-14', person = $person;
             CREATE lunch_line:old_line SET lunch_order = lunch_order:old_order,
                 item = lunch_item:old_item, name = 'Old soup', price = 100, quantity = 1;
             CREATE lunch_credit:old_credit SET person = $person, amount = 5000,
                 reason = 'top_up', created_by = $person;
             UPDATE _schema_version:lunch SET fingerprint = NONE;",
        )
        .bind("person", w.person.clone())
        .run()
        .await?;
    xlarge_module_lunch::migrate(&w.handle).await?;
    w.handle
        .guarded("UPDATE _schema_version:lunch SET fingerprint = NONE;")
        .run()
        .await?;
    xlarge_module_lunch::migrate(&w.handle).await?;
    xlarge_module_lunch::migrate(&w.handle).await?;

    let mut response = w
        .handle
        .conn()
        .query(
            "SELECT currency, price, version FROM ONLY lunch_item:old_item;
             SELECT currency, state, version FROM ONLY lunch_order:old_order;
             SELECT currency, price, quantity FROM ONLY lunch_line:old_line;
             SELECT currency, amount FROM ONLY lunch_credit:old_credit;",
        )
        .await?;
    let item: Option<serde_json::Value> = response.take(0)?;
    let order: Option<serde_json::Value> = response.take(1)?;
    let line: Option<serde_json::Value> = response.take(2)?;
    let credit: Option<serde_json::Value> = response.take(3)?;
    let item = item.expect("the old item");
    let order = order.expect("the old order");
    let line = line.expect("the old line");
    let credit = credit.expect("the old credit");
    assert_eq!(
        item,
        serde_json::json!({ "currency": "TRY", "price": 100, "version": 2 })
    );
    assert_eq!(
        order,
        serde_json::json!({ "currency": "TRY", "state": "placed", "version": 2 })
    );
    assert_eq!(
        line,
        serde_json::json!({ "currency": "TRY", "price": 100, "quantity": 1 })
    );
    assert_eq!(
        credit,
        serde_json::json!({ "currency": "TRY", "amount": 5_000 })
    );
    Ok(())
}

/// Cancelling gives the money back and keeps the lines, so the order still
/// shows what was charged and the dish stays ordered.
#[tokio::test]
async fn a_cancelled_order_keeps_what_was_charged() -> Result<()> {
    let w = ready("2026-10-15T09:00:00Z").await?;
    let (_, soup, _) = menu(&w).await?;
    lunch::top_up(
        &w.handle,
        &w.person,
        TopUp {
            person: w.person.clone(),
            amount: 5_000,
            note: None,
        },
    )
    .await?;
    let ordered = lunch::place_order(
        &w.handle,
        &w.person,
        "2026-10-15",
        &[NewLine {
            item: soup.clone(),
            quantity: 2,
        }],
        "UTC",
    )
    .await?;
    let cancelled =
        lunch::cancel_order(&w.handle, &w.person, &ordered.id, ordered.version, "UTC").await?;
    assert_eq!(cancelled.state, "cancelled");
    assert_eq!(cancelled.lines.len(), 1, "{cancelled:?}");
    assert_eq!(cancelled.lines[0].name, "Lentil soup");
    assert_eq!(cancelled.lines[0].quantity, 2);
    assert_eq!(cancelled.total, 2_500);
    assert_eq!(lunch::balance(&w.handle, &w.person).await?, 5_000);
    let kept = lunch::remove_item(&w.handle, &soup).await.unwrap_err();
    assert_eq!(kept.code, "lunch.item_ordered");
    Ok(())
}

/// A dish may cost nothing. The order is kept and no credit is written,
/// because a credit of nought is not a credit.
#[tokio::test]
async fn a_free_dish_is_ordered_without_a_credit() -> Result<()> {
    let w = ready("2026-10-15T09:00:00Z").await?;
    menu(&w).await?;
    let bread = lunch::add_item(
        &w.handle,
        NewItem {
            day: "2026-10-15".into(),
            name: "Bread".into(),
            price: 0,
            vegetarian: true,
        },
    )
    .await?;
    let ordered = lunch::place_order(
        &w.handle,
        &w.person,
        "2026-10-15",
        &[NewLine {
            item: bread.id,
            quantity: 1,
        }],
        "UTC",
    )
    .await?;
    assert_eq!(ordered.total, 0);
    assert_eq!(ordered.state, "placed");
    assert_eq!(lunch::balance(&w.handle, &w.person).await?, 0);
    let cancelled =
        lunch::cancel_order(&w.handle, &w.person, &ordered.id, ordered.version, "UTC").await?;
    assert_eq!(cancelled.state, "cancelled");
    assert_eq!(lunch::balance(&w.handle, &w.person).await?, 0);
    Ok(())
}

#[tokio::test]
async fn the_cut_off_closes_ordering_and_sending_waits_for_it() -> Result<()> {
    let w = ready("2026-10-15T09:00:00Z").await?;
    let (supplier, soup, _) = menu(&w).await?;
    lunch::top_up(
        &w.handle,
        &w.person,
        TopUp {
            person: w.person.clone(),
            amount: 10_000,
            note: None,
        },
    )
    .await?;
    let ordered = lunch::place_order(
        &w.handle,
        &w.person,
        "2026-10-15",
        &[NewLine {
            item: soup,
            quantity: 1,
        }],
        "UTC",
    )
    .await?;

    // Eleven o'clock is past the cut-off: no new order, no cancellation, and
    // the day can now be sent.
    w.db.set_clock(Clock::fixed("2026-10-15T11:00:00Z").expect("an instant"));
    let refused = lunch::place_order(
        &w.handle,
        &w.person,
        "2026-10-15",
        &[NewLine {
            item: ordered.lines[0].item.clone(),
            quantity: 1,
        }],
        "UTC",
    )
    .await
    .unwrap_err();
    assert_eq!(refused.code, "lunch.closed");
    let no_cancel = lunch::cancel_order(&w.handle, &w.person, &ordered.id, ordered.version, "UTC")
        .await
        .unwrap_err();
    assert_eq!(no_cancel.code, "lunch.closed");

    let sent = lunch::send(&w.ctx, "2026-10-15").await?;
    assert_eq!(sent.orders, 1);
    assert_eq!(sent.total, 1_250);
    assert_eq!(sent.address, "orders@lentil.example");
    assert_eq!(sent.day, "2026-10-15");

    // It went to the supplier once, and the order says it was sent.
    let mut response = w
        .handle
        .conn()
        .query("SELECT VALUE address FROM mail WHERE kind = 'lunch.order'")
        .await
        .map_err(xlarge_platform::error::AppError::from)?;
    let addresses: Vec<String> = response
        .take(0)
        .map_err(xlarge_platform::error::AppError::from)?;
    assert_eq!(addresses, vec!["orders@lentil.example".to_string()]);
    let day = lunch::day_orders(&w.handle, "2026-10-15", "UTC").await?;
    assert!(day.sent);
    assert_eq!(day.total, 1_250);
    assert_eq!(day.orders.len(), 1);
    assert!(!supplier.is_empty());

    // Sending again finds nothing still placed.
    let none = lunch::send(&w.ctx, "2026-10-15").await.unwrap_err();
    assert_eq!(none.code, "lunch.nothing_to_send");

    // The cut-off itself is a setting, and a bad one is refused.
    assert_eq!(
        lunch::set_cutoff(
            &w.handle,
            Cutoff {
                cutoff: "11:30".into()
            }
        )
        .await?,
        "11:30"
    );
    assert_eq!(
        lunch::set_cutoff(
            &w.handle,
            Cutoff {
                cutoff: "25:00".into()
            }
        )
        .await
        .unwrap_err()
        .code,
        "lunch.bad_cutoff"
    );
    Ok(())
}

#[tokio::test]
async fn the_day_lists_its_menu_and_a_second_menu_for_one_day_is_refused() -> Result<()> {
    let w = ready("2026-10-15T09:00:00Z").await?;
    let (supplier, soup, rice) = menu(&w).await?;
    // A price is whole minor currency units: a negative one is refused.
    let priced = lunch::add_item(
        &w.handle,
        NewItem {
            day: "2026-10-15".into(),
            name: "Paid in fractions".into(),
            price: -1,
            vegetarian: false,
        },
    )
    .await
    .unwrap_err();
    assert_eq!(priced.code, "lunch.bad_price");
    // A dish nobody ordered comes off the menu.
    lunch::remove_item(&w.handle, &rice).await?;
    let day = lunch::day_view(&w.handle, "2026-10-15", &w.person, "UTC").await?;
    assert_eq!(day.day, "2026-10-15");
    assert_eq!(day.items.len(), 1);
    assert_eq!(day.items[0].name, "Lentil soup");
    assert!(day.items[0].vegetarian);
    assert_eq!(day.items[0].price, 1_250);
    assert!(day.may_order);
    assert!(day.mine.is_none());
    assert_eq!(day.balance, 0);
    assert!(
        lunch::menus(&w.handle, &Page::default())
            .await?
            .rows
            .iter()
            .any(|row| row.day == "2026-10-15")
    );

    let twice = lunch::create_menu(
        &w.handle,
        NewMenu {
            day: "2026-10-15".into(),
            supplier,
            note: None,
        },
    )
    .await
    .unwrap_err();
    assert_eq!(twice.code, "lunch.menu_exists");
    // A dish that is on an order is not taken off the menu.
    lunch::top_up(
        &w.handle,
        &w.person,
        TopUp {
            person: w.person.clone(),
            amount: 2_000,
            note: None,
        },
    )
    .await?;
    lunch::place_order(
        &w.handle,
        &w.person,
        "2026-10-15",
        &[NewLine {
            item: soup.clone(),
            quantity: 1,
        }],
        "UTC",
    )
    .await?;
    let kept = lunch::remove_item(&w.handle, &soup).await.unwrap_err();
    assert_eq!(kept.code, "lunch.item_ordered");
    Ok(())
}

fn refused_on(found: Result<impl std::fmt::Debug>, code: &str, field: &str) {
    match found {
        Err(err) => {
            assert_eq!(err.code, code, "{err:?}");
            assert_eq!(err.field.as_deref(), Some(field), "{err:?}");
        }
        Ok(answer) => panic!("expected {code} on {field}, got {answer:?}"),
    }
}

/// A price and a top-up stop at 100_000_000 minor currency units, named, and topping up
/// asks before it runs and is not for a script.
#[tokio::test]
async fn a_price_and_a_top_up_stop_at_a_hundred_million_kurus() -> Result<()> {
    let w = ready("2026-10-15T09:00:00Z").await?;
    let (_, soup, _) = menu(&w).await?;
    refused_on(
        lunch::add_item(
            &w.handle,
            NewItem {
                day: "2026-10-15".into(),
                name: "Too dear".into(),
                price: 100_000_001,
                vegetarian: false,
            },
        )
        .await,
        "lunch.too_much",
        "price",
    );
    let soup = lunch::items(
        &w.handle,
        &lunch::menu(&w.handle, "2026-10-15")
            .await?
            .expect("the menu")
            .id,
    )
    .await?
    .into_iter()
    .find(|item| item.id == soup)
    .expect("the soup");
    refused_on(
        lunch::update_item(
            &w.handle,
            ItemEdit {
                id: soup.id,
                version: soup.version,
                name: None,
                price: Some(100_000_001),
                vegetarian: None,
            },
        )
        .await,
        "lunch.too_much",
        "price",
    );
    refused_on(
        lunch::top_up(
            &w.handle,
            &w.person,
            TopUp {
                person: w.person.clone(),
                amount: 100_000_001,
                note: None,
            },
        )
        .await,
        "lunch.too_much",
        "amount",
    );
    let feast = lunch::add_item(
        &w.handle,
        NewItem {
            day: "2026-10-15".into(),
            name: "Feast".into(),
            price: 100_000_000,
            vegetarian: false,
        },
    )
    .await?;
    assert_eq!(feast.price, 100_000_000);
    let top_up = xlarge_module_lunch::actions::definitions()
        .into_iter()
        .find(|action| action.name == "lunch.top_up")
        .expect("lunch.top_up");
    assert!(top_up.confirm);
    assert!(!top_up.script_safe);
    Ok(())
}

/// The mail names the orders it was built from, so a later batch the same
/// day is a new mail, and only those orders are marked sent.
#[tokio::test]
async fn a_later_batch_the_same_day_is_its_own_mail() -> Result<()> {
    let w = ready("2026-10-15T09:00:00Z").await?;
    let (_, soup, _) = menu(&w).await?;
    lunch::top_up(
        &w.handle,
        &w.person,
        TopUp {
            person: w.person.clone(),
            amount: 5_000,
            note: None,
        },
    )
    .await?;
    let ordered = lunch::place_order(
        &w.handle,
        &w.person,
        "2026-10-15",
        &[NewLine {
            item: soup,
            quantity: 1,
        }],
        "UTC",
    )
    .await?;
    w.db.set_clock(Clock::fixed("2026-10-15T11:00:00Z").expect("an instant"));
    lunch::send(&w.ctx, "2026-10-15").await?;

    identity::create_user(
        &w.handle,
        NewUser {
            email: "cem@example.com".into(),
            name: "Cem Kaya".into(),
            role: Role::Staff,
            password: Some("a long enough password".into()),
        },
    )
    .await?;
    let cem = identity::list_users(&w.handle)
        .await?
        .into_iter()
        .find(|user| user.email == "cem@example.com")
        .expect("cem")
        .id;
    let late = xlarge_platform::ids::new_id();
    w.handle
        .guarded(
            "CREATE type::record('lunch_order', $id) SET day = '2026-10-15',
                 person = type::record('app_user', $person), state = 'placed';",
        )
        .bind("id", &late)
        .bind("person", &cem)
        .run()
        .await?;
    lunch::send(&w.ctx, "2026-10-15").await?;

    let mut response = w
        .handle
        .conn()
        .query("SELECT about FROM mail WHERE kind = 'lunch.order' ORDER BY created_at")
        .await
        .map_err(xlarge_platform::error::AppError::from)?;
    let rows: Vec<serde_json::Value> = response
        .take(0)
        .map_err(xlarge_platform::error::AppError::from)?;
    let abouts: Vec<String> = rows
        .iter()
        .filter_map(|row| row["about"].as_str().map(str::to_string))
        .collect();
    assert_eq!(abouts.len(), 2, "{abouts:?}");
    assert!(abouts[0].contains(&ordered.id), "{abouts:?}");
    assert!(!abouts[0].contains(&late), "{abouts:?}");
    assert!(abouts[1].contains(&late), "{abouts:?}");
    assert!(!abouts[1].contains(&ordered.id), "{abouts:?}");
    let day = lunch::day_orders(&w.handle, "2026-10-15", "UTC").await?;
    assert!(
        day.orders.iter().all(|order| order.state == "sent"),
        "{day:?}"
    );
    Ok(())
}

/// A supplier's name, e-mail, phone and archived flag can be corrected.
/// An archived supplier is not offered for a new menu.
#[tokio::test]
async fn a_supplier_can_be_corrected_and_put_away() -> Result<()> {
    let w = ready("2026-10-15T09:00:00Z").await?;
    let made = lunch::create_supplier(
        &w.handle,
        NewSupplier {
            name: "Lentil Kitchen".into(),
            email: Some("old@lentil.example".into()),
            phone: None,
        },
    )
    .await?;
    let corrected = lunch::update_supplier(
        &w.handle,
        SupplierEdit {
            id: made.id.clone(),
            version: made.version,
            name: Some("Lentil House".into()),
            email: Some("orders@lentil.example".into()),
            phone: Some("0555 000 00 00".into()),
            archived: None,
        },
    )
    .await?;
    assert_eq!(corrected.name, "Lentil House");
    assert_eq!(corrected.email.as_deref(), Some("orders@lentil.example"));
    assert_eq!(corrected.phone.as_deref(), Some("0555 000 00 00"));
    assert!(!corrected.archived);
    refused_on(
        lunch::update_supplier(
            &w.handle,
            SupplierEdit {
                id: made.id.clone(),
                version: made.version,
                name: Some("Too late".into()),
                email: None,
                phone: None,
                archived: None,
            },
        )
        .await,
        "lunch.stale",
        "version",
    );
    let away = lunch::update_supplier(
        &w.handle,
        SupplierEdit {
            id: made.id.clone(),
            version: corrected.version,
            name: None,
            email: None,
            phone: None,
            archived: Some(true),
        },
    )
    .await?;
    assert!(away.archived);
    assert!(
        lunch::suppliers(&w.handle)
            .await?
            .iter()
            .all(|supplier| supplier.id != made.id)
    );
    let refused = lunch::create_menu(
        &w.handle,
        NewMenu {
            day: "2026-10-16".into(),
            supplier: made.id.clone(),
            note: None,
        },
    )
    .await
    .unwrap_err();
    assert_eq!(refused.code, "lunch.no_such_supplier");
    let action = xlarge_module_lunch::actions::definitions()
        .into_iter()
        .find(|action| action.name == "lunch.update_supplier")
        .expect("lunch.update_supplier");
    assert_eq!(action.permission, "lunch.write");
    Ok(())
}

/// Two orders on different days read one balance. Without a row they both
/// write, both can see the old sum and both can debit it.
#[tokio::test(flavor = "multi_thread", worker_threads = 8)]
async fn two_days_at_once_cannot_overdraw_one_balance() -> Result<()> {
    let w = ready("2026-10-15T09:00:00Z").await?;
    lunch::top_up(
        &w.handle,
        &w.person,
        TopUp {
            person: w.person.clone(),
            amount: 5_000,
            note: None,
        },
    )
    .await?;
    // The same first statement as `place_order`: the purse, then the sum.
    // The pause is only here, so the two reads can overlap.
    let body = format!(
        "{PURSE}
         LET $balance = math::sum((SELECT VALUE amount FROM lunch_credit
             WHERE person = type::record('app_user', $person)));
         IF $balance < $total {{
             THROW '{{\"code\":\"lunch.balance_low\"}}'
         }};
         SLEEP 150ms;
         CREATE lunch_credit SET person = type::record('app_user', $person),
             amount = -$total, reason = 'order',
             created_by = type::record('app_user', $person);",
        PURSE = lunch::PURSE_LOCK
    );
    let mut tasks = Vec::new();
    for _ in 0..2 {
        let own = w.handle.own_session().await?;
        let person = w.person.clone();
        let statement = body.to_string();
        tasks.push(tokio::spawn(async move {
            own.guarded(statement)
                .bind("person", person)
                .bind("total", 4_000_i64)
                .run()
                .await
                .map(|_| ())
        }));
    }
    let mut won = 0;
    let mut codes = Vec::new();
    for task in tasks {
        match task.await.expect("a writer panicked") {
            Ok(()) => won += 1,
            Err(err) => codes.push(err.code),
        }
    }
    assert_eq!(won, 1, "{codes:?}");
    assert_eq!(codes, vec!["lunch.balance_low".to_string()]);
    assert_eq!(lunch::balance(&w.handle, &w.person).await?, 1_000);
    Ok(())
}

/// An order and a top-up both touch the person's purse, so the lock the race
/// above relies on is the one `place_order` actually takes.
#[tokio::test]
async fn an_order_holds_the_persons_purse() -> Result<()> {
    let w = ready("2026-10-15T09:00:00Z").await?;
    let (_, soup, _) = menu(&w).await?;
    lunch::top_up(
        &w.handle,
        &w.person,
        TopUp {
            person: w.person.clone(),
            amount: 5_000,
            note: None,
        },
    )
    .await?;
    lunch::place_order(
        &w.handle,
        &w.person,
        "2026-10-15",
        &[NewLine {
            item: soup,
            quantity: 1,
        }],
        "UTC",
    )
    .await?;
    let mut response = w
        .handle
        .conn()
        .query("SELECT VALUE touched FROM ONLY type::record('lunch_purse', $person)")
        .bind(("person", w.person.clone()))
        .await
        .map_err(xlarge_platform::error::AppError::from)?;
    let touched: Option<i64> = response
        .take(0)
        .map_err(xlarge_platform::error::AppError::from)?;
    assert_eq!(
        touched,
        Some(2),
        "a top-up and an order each take the purse"
    );
    Ok(())
}

/// The balance list is a page. Three people do not come back as one answer
/// when a page holds one.
#[tokio::test]
async fn balances_come_back_a_page_at_a_time() -> Result<()> {
    let w = ready("2026-10-15T09:00:00Z").await?;
    let empty = lunch::balances(
        &w.handle,
        &Page {
            limit: Some(1),
            ..Page::default()
        },
    )
    .await?;
    assert!(empty.rows.is_empty());
    assert!(empty.next_cursor.is_none());
    for (email, name) in [
        ("cem@example.com", "Cem Kaya"),
        ("eda@example.com", "Eda Kaya"),
    ] {
        identity::create_user(
            &w.handle,
            NewUser {
                email: email.into(),
                name: name.into(),
                role: Role::Staff,
                password: Some("a long enough password".into()),
            },
        )
        .await?;
    }
    let people = identity::list_users(&w.handle).await?;
    assert_eq!(people.len(), 3, "{people:?}");
    for person in &people {
        lunch::top_up(
            &w.handle,
            &w.person,
            TopUp {
                person: person.id.clone(),
                amount: 100,
                note: None,
            },
        )
        .await?;
    }
    let mut seen = Vec::new();
    let mut cursor = None;
    for _ in 0..5 {
        let listing = lunch::balances(
            &w.handle,
            &Page {
                limit: Some(1),
                cursor: cursor.clone(),
                query: None,
            },
        )
        .await?;
        assert_eq!(listing.rows.len(), 1, "{listing:?}");
        assert!(
            !seen.contains(&listing.rows[0].person),
            "the same person came back twice: {seen:?} {listing:?}"
        );
        seen.push(listing.rows[0].person.clone());
        match listing.next_cursor {
            Some(next) => cursor = Some(next),
            None => break,
        }
    }
    assert_eq!(seen.len(), 3, "{seen:?}");
    Ok(())
}
