//! Energy (spec 127): three electricity readings give two consumptions and
//! the month's total, worked out when read; a gas meter apart; and one
//! workspace's readings are another's never.

use chrono::NaiveDate;
use rust_decimal::Decimal;
use serde_json::json;
use xlarge_module_equipment::energy::{self, EnergyFilter};
use xlarge_module_equipment::model::{NewEquipment, NewReading};
use xlarge_module_equipment::{actions, meters};
use xlarge_platform::db::{Db, Handle, TenantId};
use xlarge_platform::error::Result;
use xlarge_platform::identity::{self, NewUser, Role};

fn from<T: serde::de::DeserializeOwned>(payload: serde_json::Value) -> T {
    serde_json::from_value(payload).expect("a payload a client could have sent")
}

async fn ready(db: &Db, key: &str) -> Result<(Handle, String)> {
    let handle = db.tenant(&TenantId::parse(key)?).await?;
    identity::migrate(&handle).await?;
    xlarge_module_departments::migrate(&handle).await?;
    xlarge_module_employees::migrate(&handle).await?;
    xlarge_module_equipment::migrate(&handle).await?;
    let me = identity::create_user(
        &handle,
        NewUser {
            email: "tech@acme.test".into(),
            name: "Tech".into(),
            role: Role::Operator,
            password: None,
        },
    )
    .await?;
    Ok((handle, me.id))
}

async fn meter(handle: &Handle, code: &str, unit: &str) -> Result<String> {
    Ok(actions::create(
        handle,
        from::<NewEquipment>(json!({ "code": code, "name": code, "meterUnit": unit })),
    )
    .await?
    .id)
}

async fn read(handle: &Handle, me: &str, id: &str, value: &str) -> Result<()> {
    meters::record(
        handle,
        me,
        from::<NewReading>(json!({ "id": id, "value": value })),
    )
    .await?;
    Ok(())
}

fn n(text: &str) -> Decimal {
    text.parse().expect("a number")
}

#[tokio::test]
async fn three_readings_give_two_consumptions_and_the_month_s_total() -> Result<()> {
    // invariant 1065: the totals are worked out when read, never kept.
    let db = Db::in_memory().await?;
    let (handle, me) = ready(&db, "acme").await?;
    let mains = meter(&handle, "ELEC-1", "kwh").await?;
    let gas = meter(&handle, "GAS-1", "gas_m3").await?;
    for value in ["1200", "1350", "1525.5"] {
        read(&handle, &me, &mains, value).await?;
    }
    read(&handle, &me, &gas, "40").await?;
    read(&handle, &me, &gas, "52").await?;
    let today = chrono::Utc::now().date_naive();
    let shown = energy::energy(&handle, "UTC", today, EnergyFilter::default()).await?;
    assert_eq!(shown.unit, "kwh");
    assert_eq!(shown.meters.len(), 1, "the gas meter is apart");
    let amounts: Vec<Decimal> = shown.used.iter().map(|one| one.amount).collect();
    assert_eq!(amounts, [n("175.5"), n("150")], "newest first");
    assert_eq!(shown.this_month, n("325.5"));
    assert_eq!(shown.meters[0].this_month, n("325.5"));
    assert_eq!(shown.meters[0].last, Some(n("1525.5")));
    assert_eq!(shown.months.len(), 12);
    assert_eq!(
        shown.months.last().map(|month| month.value),
        Some(n("325.5"))
    );
    let gas_shown = energy::energy(
        &handle,
        "UTC",
        today,
        EnergyFilter {
            unit: Some("gas_m3".into()),
        },
    )
    .await?;
    assert_eq!(gas_shown.this_month, n("12"));
    // Nothing is kept: no table of totals.
    let mut tables = handle.conn().query("INFO FOR DB").await?;
    let info: Option<serde_json::Value> = tables.take(0)?;
    assert!(
        !info
            .unwrap_or_default()
            .to_string()
            .contains("energy_total")
    );
    // A month long gone is nought, and its label is the month.
    assert_eq!(
        energy::energy(
            &handle,
            "UTC",
            NaiveDate::from_ymd_opt(2030, 6, 15).expect("a day"),
            EnergyFilter::default()
        )
        .await?
        .months
        .last()
        .map(|month| (month.label.clone(), month.value)),
        Some(("2030-06".to_string(), Decimal::ZERO))
    );
    Ok(())
}

#[tokio::test]
async fn one_workspace_s_readings_are_another_s_never() -> Result<()> {
    // invariant 1103: another workspace's reading list and trend are empty.
    let db = Db::in_memory().await?;
    let (handle, me) = ready(&db, "acme").await?;
    let mains = meter(&handle, "ELEC-1", "kwh").await?;
    read(&handle, &me, &mains, "10").await?;
    read(&handle, &me, &mains, "20").await?;
    let (other, _) = ready(&db, "globex").await?;
    let theirs = energy::energy(
        &other,
        "UTC",
        chrono::Utc::now().date_naive(),
        EnergyFilter::default(),
    )
    .await?;
    assert!(theirs.meters.is_empty() && theirs.used.is_empty());
    assert_eq!(theirs.this_month, Decimal::ZERO);
    Ok(())
}

#[tokio::test]
async fn the_newest_readings_stay_inside_the_cap_and_the_answer_says_it_was_cut() -> Result<()> {
    // Five readings and a cap of three. An oldest-first read keeps 10, 20 and
    // 30 and forgets 101. The view keeps 30, 100 and 101, and says it was cut.
    let db = Db::in_memory().await?;
    let (handle, me) = ready(&db, "acme").await?;
    let mains = meter(&handle, "ELEC-CAP", "kwh").await?;
    for value in ["10", "20", "30", "100", "101"] {
        read(&handle, &me, &mains, value).await?;
    }
    let today = chrono::Utc::now().date_naive();
    let shown = energy::with_cap(&handle, "UTC", today, EnergyFilter::default(), 3).await?;
    assert!(shown.cut, "an older reading was left out");
    assert_eq!(shown.meters[0].last, Some(n("101")));
    assert_eq!(shown.this_month, n("71"));
    let open = energy::energy(&handle, "UTC", today, EnergyFilter::default()).await?;
    assert!(!open.cut, "five readings are inside the screen's cap");
    Ok(())
}
