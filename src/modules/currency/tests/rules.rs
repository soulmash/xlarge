//! Every rule this module promises, with a test that tries to break it.

use rust_decimal::Decimal;
use xlarge_module_currency::actions;
use xlarge_module_currency::model::{At, Filter, RatesOf, SettingRate};
use xlarge_module_currency::published;
use xlarge_platform::db::{Db, Handle, TenantId};
use xlarge_platform::error::Result;
use xlarge_platform::identity::Role;
use xlarge_platform::page::Page;

async fn workspace(db: &Db, key: &str) -> Result<Handle> {
    let handle = db.tenant(&TenantId::parse(key)?).await?;
    // The platform's own tables and functions, as every workspace has them:
    // a rate shows who typed it through `fn::who` (spec 029).
    xlarge_platform::identity::migrate(&handle).await?;
    xlarge_module_currency::migrate(&handle).await?;
    actions::seed(&handle).await?;
    Ok(handle)
}

async fn ready() -> Result<Handle> {
    workspace(&Db::in_memory().await?, "acme").await
}

fn number(text: &str) -> Decimal {
    Decimal::from_str_exact(text).expect("a number")
}

fn every() -> Page {
    Page {
        limit: Some(200),
        ..Page::default()
    }
}

async fn offered(handle: &Handle, base: &str) -> Result<Vec<String>> {
    Ok(actions::list(handle, every(), Filter::default(), base)
        .await?
        .rows
        .into_iter()
        .map(|row| row.code)
        .collect())
}

async fn row(
    handle: &Handle,
    code: &str,
    base: &str,
) -> Result<xlarge_module_currency::model::Record> {
    let found = published::by_code(handle, code).await?.expect(code);
    actions::get(handle, &found.id, base).await
}

fn rate(code: &str, day: Option<&str>, value: &str) -> SettingRate {
    SettingRate {
        id: None,
        currency: Some(code.into()),
        day: day.map(str::to_string),
        rate: number(value),
    }
}

async fn set(handle: &Handle, input: SettingRate) -> Result<xlarge_module_currency::model::Rate> {
    actions::set_rate(handle, input, "TRY", "2026-09-30", "owner@example.com").await
}

#[tokio::test]
async fn every_iso_currency_is_there_and_four_are_offered() -> Result<()> {
    let handle = ready().await?;
    let all = actions::list(
        &handle,
        every(),
        Filter {
            show: Some("all".into()),
        },
        "TRY",
    )
    .await?;
    assert_eq!(all.rows.len(), 155);
    assert_eq!(offered(&handle, "TRY").await?, ["EUR", "GBP", "TRY", "USD"]);
    let yen = row(&handle, "jpy", "TRY").await?;
    assert_eq!(yen.places, 0);
    assert!(!yen.in_use);

    // Sown again, nothing is added and nothing somebody chose is undone.
    let pound = row(&handle, "GBP", "TRY").await?;
    actions::set_in_use(
        &handle,
        At {
            id: pound.id,
            version: pound.version,
        },
        false,
        "TRY",
    )
    .await?;
    assert_eq!(actions::seed(&handle).await?, 0);
    assert_eq!(offered(&handle, "TRY").await?, ["EUR", "TRY", "USD"]);
    Ok(())
}

/// Boot sows again, so a code the ISO list gained after the first boot is
/// inserted, and a currency somebody switched off stays off.
#[tokio::test]
async fn a_later_boot_adds_a_missing_code_and_leaves_a_switched_off_currency() -> Result<()> {
    let handle = ready().await?;
    assert_eq!(xlarge_module_currency::seed(&handle).await?, Some(0));
    let pound = row(&handle, "GBP", "TRY").await?;
    actions::set_in_use(
        &handle,
        At {
            id: pound.id,
            version: pound.version,
        },
        false,
        "TRY",
    )
    .await?;
    let removed = handle
        .conn()
        .query("DELETE currency WHERE code = 'JPY'")
        .await
        .map_err(xlarge_platform::error::AppError::from)?;
    removed
        .check()
        .map_err(xlarge_platform::error::AppError::from)?;
    assert!(published::by_code(&handle, "JPY").await?.is_none());

    assert_eq!(xlarge_module_currency::seed(&handle).await?, Some(1));
    let yen = row(&handle, "JPY", "TRY").await?;
    assert!(!yen.in_use);
    assert!(!row(&handle, "GBP", "TRY").await?.in_use);
    Ok(())
}

/// A rate a person types does not keep the bank's selling figure beside it.
#[tokio::test]
async fn a_typed_rate_clears_the_bank_s_selling_rate() -> Result<()> {
    let handle = ready().await?;
    let dollar = published::by_code(&handle, "USD").await?.expect("USD");
    let written = handle
        .conn()
        .query(
            "CREATE type::record('exchange_rate', $key) SET
                 currency = type::record('currency', $currency), day = '2026-09-30',
                 rate = <decimal> $rate, selling = <decimal> $selling,
                 source = 'tcmb', entered_by = 'bank'",
        )
        .bind(("key", "USD_2026-09-30"))
        .bind(("currency", dollar.id))
        .bind(("rate", "41.621"))
        .bind(("selling", "41.696"))
        .await
        .map_err(xlarge_platform::error::AppError::from)?;
    written
        .check()
        .map_err(xlarge_platform::error::AppError::from)?;

    let typed = set(&handle, rate("USD", Some("2026-09-30"), "34.5")).await?;
    assert_eq!(typed.rate, number("34.5"));
    assert_eq!(typed.source, "manual");

    let mut response = handle
        .conn()
        .query("SELECT VALUE selling FROM type::record('exchange_rate', $key)")
        .bind(("key", "USD_2026-09-30"))
        .await
        .map_err(xlarge_platform::error::AppError::from)?;
    let selling: Option<Decimal> = response
        .take(0)
        .map_err(xlarge_platform::error::AppError::from)?;
    assert_eq!(selling, None);
    Ok(())
}

/// The workspace's own currency is offered whether or not it is switched on,
/// and it cannot be switched off.
#[tokio::test]
async fn the_workspace_s_own_currency_is_always_offered() -> Result<()> {
    let handle = ready().await?;
    assert_eq!(
        offered(&handle, "JPY").await?,
        ["EUR", "GBP", "JPY", "TRY", "USD"]
    );
    let lira = row(&handle, "TRY", "TRY").await?;
    assert!(lira.base);
    let refused = actions::set_in_use(
        &handle,
        At {
            id: lira.id.clone(),
            version: lira.version,
        },
        false,
        "TRY",
    )
    .await
    .expect_err("the base stays");
    assert_eq!(refused.code, "currency.base_stays_in_use");

    // And a change at a version somebody else moved is refused.
    let dollar = row(&handle, "USD", "TRY").await?;
    actions::set_in_use(
        &handle,
        At {
            id: dollar.id.clone(),
            version: dollar.version,
        },
        false,
        "TRY",
    )
    .await?;
    let late = actions::set_in_use(
        &handle,
        At {
            id: dollar.id,
            version: dollar.version,
        },
        true,
        "TRY",
    )
    .await
    .expect_err("stale");
    assert_eq!(late.code, "currency.stale");
    Ok(())
}

// invariant 458
#[tokio::test]
async fn a_rate_typed_again_for_a_day_replaces_the_first() -> Result<()> {
    let handle = ready().await?;
    set(&handle, rate("EUR", Some("2026-09-29"), "38.10")).await?;
    let again = set(&handle, rate("eur", Some("2026-09-29"), "38.4217")).await?;
    assert_eq!(again.currency, "EUR");
    assert_eq!(again.rate, number("38.4217"));
    let listed = actions::rates(&handle, every(), RatesOf::default()).await?;
    assert_eq!(
        listed.rows.len(),
        1,
        "one rate for one day and one currency"
    );

    // Left out, the day is the workspace's today.
    let today = set(&handle, rate("EUR", None, "38.5")).await?;
    assert_eq!(today.day, "2026-09-30");

    // The rate on a day is that day's, or the last one before it.
    let on = |day: &'static str| published::rate_on(&handle, "EUR", day);
    assert_eq!(
        on("2026-09-29").await?.map(|r| r.rate),
        Some(number("38.4217"))
    );
    assert_eq!(
        on("2026-10-02").await?.map(|r| r.rate),
        Some(number("38.5"))
    );
    assert_eq!(on("2026-09-01").await?, None);
    Ok(())
}

#[tokio::test]
async fn a_rate_is_positive_six_places_at_most_and_only_for_a_currency_offered() -> Result<()> {
    let handle = ready().await?;
    for (input, code) in [
        (rate("EUR", None, "0"), "currency.rate_not_positive"),
        (rate("EUR", None, "-1"), "currency.rate_not_positive"),
        (rate("EUR", None, "38.1234567"), "currency.rate_too_precise"),
        (
            rate("EUR", Some("30.09.2026"), "38"),
            "currency.day_invalid",
        ),
        (rate("TRY", None, "1"), "currency.no_rate_for_base"),
        (rate("JPY", None, "0.26"), "currency.not_in_use"),
        (rate("XYZ", None, "1"), "currency.not_found"),
    ] {
        let refused = set(&handle, input).await.expect_err(code);
        assert_eq!(refused.code, code);
    }
    // Six places are six places, trailing noughts or not.
    set(&handle, rate("USD", None, "34.1234560")).await?;

    // And the database says a rate is more than nought, whoever writes.
    let raw = handle
        .conn()
        .query(
            "CREATE exchange_rate SET currency = (SELECT VALUE id FROM currency WHERE code = 'EUR')[0],
                 day = '2026-09-30', rate = 0dec, entered_by = 'raw'",
        )
        .await?
        .check();
    assert!(raw.is_err(), "the database let in a rate of nought");
    Ok(())
}

// invariant 454
#[tokio::test]
async fn a_rate_is_the_workspace_s_own() -> Result<()> {
    let db = Db::in_memory().await?;
    let acme = workspace(&db, "acme").await?;
    let globex = workspace(&db, "globex").await?;
    set(&acme, rate("EUR", Some("2026-09-30"), "38.42")).await?;
    assert!(
        actions::rates(&globex, every(), RatesOf::default())
            .await?
            .rows
            .is_empty()
    );
    assert!(
        published::rate_on(&globex, "EUR", "2026-09-30")
            .await?
            .is_none()
    );
    Ok(())
}

/// A rate keeps at most six places in the table, not only at the door.
#[tokio::test]
async fn the_table_refuses_a_seventh_place() -> Result<()> {
    let handle = ready().await?;
    let seventh = handle
        .conn()
        .query(
            "CREATE exchange_rate SET
                 currency = (SELECT VALUE id FROM currency WHERE code = 'EUR')[0],
                 day = '2026-08-01', rate = 1.1234567dec, entered_by = 'raw'",
        )
        .await?
        .check();
    assert!(seventh.is_err(), "a seventh place was stored");
    let six = handle
        .conn()
        .query(
            "CREATE exchange_rate SET
                 currency = (SELECT VALUE id FROM currency WHERE code = 'EUR')[0],
                 day = '2026-08-02', rate = 1.123456dec, entered_by = 'raw'",
        )
        .await?
        .check();
    assert!(six.is_ok(), "six places were refused: {six:?}");
    Ok(())
}

/// One rate for a currency and a day, whatever record id the write picks.
#[tokio::test]
async fn a_second_record_for_the_same_currency_and_day_is_refused() -> Result<()> {
    let handle = ready().await?;
    let first = handle
        .conn()
        .query(
            "CREATE exchange_rate SET
                 currency = (SELECT VALUE id FROM currency WHERE code = 'USD')[0],
                 day = '2026-08-03', rate = 34dec, entered_by = 'raw'",
        )
        .await?
        .check();
    assert!(first.is_ok(), "the first rate was refused: {first:?}");
    let second = handle
        .conn()
        .query(
            "CREATE exchange_rate SET
                 currency = (SELECT VALUE id FROM currency WHERE code = 'USD')[0],
                 day = '2026-08-03', rate = 35dec, entered_by = 'raw'",
        )
        .await?
        .check();
    assert!(second.is_err(), "a second rate for the same day was stored");
    let mut count = handle
        .conn()
        .query(
            "RETURN array::len(SELECT VALUE id FROM exchange_rate
                 WHERE day = '2026-08-03' AND currency.code = 'USD')",
        )
        .await?;
    let rows: Option<i64> = count.take(0)?;
    assert_eq!(rows, Some(1));
    Ok(())
}

/// Choosing the currencies and typing a rate is the owner's and a manager's.
#[test]
fn only_an_owner_or_a_manager_chooses_currencies_and_types_rates() {
    use xlarge_platform::permission::allows;
    for role in [Role::Owner, Role::Manager] {
        assert!(allows(role, "currency.admin"), "{role}");
    }
    for role in [Role::Operator, Role::Accountant, Role::Staff] {
        assert!(!allows(role, "currency.admin"), "{role}");
        assert!(allows(role, "currency.read"), "{role}");
    }
}
