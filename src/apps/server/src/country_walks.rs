//! Opening a workspace asks for the country (spec 186). `tr` is the only
//! accepted answer, and it is chosen before the grants, so the package
//! loads and the old seeds do not assume Turkiye on their own. The package
//! follows the country: a euro book still loads Turkiye.

#![cfg(test)]

use xlarge_module_accounting::published::LEN;
use xlarge_platform::db::{Db, Handle};
use xlarge_platform::error::{AppError, Result};
use xlarge_platform::tenant::{self, NewTenant};

async fn count(handle: &Handle, table: &str) -> Result<i64> {
    let mut response = handle
        .conn()
        .query(format!("SELECT count() FROM {table} GROUP ALL"))
        .await
        .map_err(AppError::from)?;
    let rows: Vec<serde_json::Value> = response.take(0).map_err(AppError::from)?;
    Ok(rows
        .first()
        .and_then(|row| row.get("count"))
        .and_then(serde_json::Value::as_i64)
        .unwrap_or(0))
}

async fn rate_codes(handle: &Handle) -> Result<Vec<String>> {
    let mut response = handle
        .conn()
        .query("SELECT VALUE code FROM tax ORDER BY code")
        .await
        .map_err(AppError::from)?;
    response.take(0).map_err(AppError::from)
}

async fn exemption(handle: &Handle) -> Result<Option<String>> {
    let mut response = handle
        .conn()
        .query("SELECT VALUE exemption_code FROM type::record('fiscal_position', 'export')")
        .await
        .map_err(AppError::from)?;
    let found: Vec<Option<String>> = response.take(0).map_err(AppError::from)?;
    Ok(found.into_iter().next().flatten())
}

#[tokio::test]
async fn opening_with_tr_loads_the_package_and_another_id_is_refused() {
    let db = Db::in_memory().await.expect("a database");
    let refused = crate::provision_as(
        &db,
        NewTenant {
            key: "nope".into(),
            name: "Nope".into(),
            timezone: None,
            base_currency: None,
            state: None,
        },
        Some("wholesale"),
        Some("de"),
    )
    .await
    .expect_err("germany is not a package");
    assert_eq!(refused.code, "country.unknown");
    assert_eq!(refused.field.as_deref(), Some("country"));
    assert!(
        tenant::get(&db, "nope").await.is_err(),
        "an unknown country made a workspace"
    );

    let (opened, _) = crate::provision_as(
        &db,
        NewTenant {
            key: "shop".into(),
            name: "Shop".into(),
            timezone: None,
            base_currency: Some("EUR".into()),
            state: None,
        },
        Some("wholesale"),
        Some(" TR "),
    )
    .await
    .expect("opened");
    assert_eq!(opened.country.as_deref(), Some("tr"));
    assert_eq!(opened.base_currency, "EUR");
    let handle = db
        .tenant(&opened.id().expect("an id"))
        .await
        .expect("a handle");
    assert_eq!(
        count(&handle, "account").await.expect("accounts"),
        LEN as i64
    );
    assert_eq!(
        rate_codes(&handle).await.expect("rates"),
        vec![
            "KDV0", "KDV0A", "KDV1", "KDV10", "KDV10A", "KDV1A", "KDV20", "KDV20A",
        ]
    );
    assert_eq!(
        exemption(&handle)
            .await
            .expect("the export position")
            .as_deref(),
        Some("301")
    );
    assert_eq!(
        xlarge_platform::country::chosen(&handle)
            .await
            .expect("chosen")
            .as_deref(),
        Some("tr")
    );
}

/// A workspace that already exists is marked `tr` on boot, and the GIB lists
/// load in that same pass. The chart may already be there from the seeds
/// that ran while the country was empty. The lists used to wait for the
/// next boot.
#[tokio::test]
async fn marking_an_existing_workspace_loads_the_lists_in_that_pass() -> Result<()> {
    let db = Db::in_memory().await?;
    let (opened, _) = crate::provision_as(
        &db,
        NewTenant {
            key: "old".into(),
            name: "Old".into(),
            timezone: None,
            base_currency: Some("EUR".into()),
            state: None,
        },
        None,
        None,
    )
    .await?;
    assert_eq!(opened.country, None);
    let handle = db.tenant_as_server(&opened.id()?).await?;
    assert_eq!(count(&handle, "country_exemption").await?, 0);
    assert_eq!(count(&handle, "invoice_withholding").await?, 0);
    assert_eq!(count(&handle, "account").await?, LEN as i64);

    assert!(crate::mark_existing_and_load(&db, &handle, "old").await?);
    let list = xlarge_module_country::gib::list();
    assert_eq!(
        count(&handle, "country_exemption").await?,
        list.exemptions.len() as i64
    );
    assert_eq!(
        count(&handle, "invoice_withholding").await?,
        list.withholdings.len() as i64
    );
    assert_eq!(count(&handle, "account").await?, LEN as i64);
    assert_eq!(
        xlarge_platform::country::chosen(&handle).await?.as_deref(),
        Some("tr")
    );
    assert_eq!(
        tenant::get(&db, "old").await?.country.as_deref(),
        Some("tr")
    );
    assert_eq!(tenant::get(&db, "old").await?.base_currency, "EUR");

    assert!(!crate::mark_existing_and_load(&db, &handle, "old").await?);
    assert_eq!(
        count(&handle, "country_exemption").await?,
        list.exemptions.len() as i64
    );
    Ok(())
}

/// The ledger is turned on after the country package has already been
/// seeded. Accounting then adds no chart of its own, because a country is
/// chosen. The grant still loads the chart.
#[tokio::test]
async fn granting_the_ledger_after_the_country_loads_the_chart() -> Result<()> {
    let db = Db::in_memory().await?;
    let record = tenant::create(
        &db,
        NewTenant {
            key: "late".into(),
            name: "Late".into(),
            timezone: Some("Europe/Istanbul".into()),
            base_currency: None,
            state: None,
        },
    )
    .await?;
    let handle = db.tenant_as_server(&record.id()?).await?;
    xlarge_platform::identity::migrate(&handle).await?;
    xlarge_module_partners::migrate(&handle).await?;
    xlarge_module_uom::migrate(&handle).await?;
    xlarge_module_tax::migrate(&handle).await?;
    xlarge_module_currency::migrate(&handle).await?;
    xlarge_module_products::migrate(&handle).await?;
    xlarge_module_sales::migrate(&handle).await?;
    xlarge_module_sales::extend(&handle).await?;
    xlarge_module_invoice::migrate(&handle).await?;
    xlarge_module_invoice::extend(&handle).await?;
    xlarge_module_country::migrate(&handle).await?;
    xlarge_platform::country::remember(&handle, "tr").await?;
    xlarge_module_country::seed(&handle).await?;
    // The ledger is not granted yet, so it has no chart. A missing table is
    // that same fact.
    assert_eq!(count(&handle, "account").await.unwrap_or(0), 0);

    assert!(crate::modules::enable(&handle, "accounting").await?);
    assert_eq!(count(&handle, "account").await?, LEN as i64);
    Ok(())
}
