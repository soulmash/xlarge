//! The contract lock is one row, and a later schema apply leaves its clock
//! (spec 198). A short apply offers the file again while an index is still
//! building. The recompute used to set `at` to now every time, so the row
//! moved. It is created once, and a clock already stored stays.

use xlarge_platform::db::{Db, Handle, TenantId};
use xlarge_platform::error::{AppError, Result};
use xlarge_platform::identity;
use xlarge_platform::tenant;

async fn workspace() -> Result<Handle> {
    let db = Db::in_memory().await?;
    tenant::create(
        &db,
        tenant::NewTenant {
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
    xlarge_module_departments::migrate(&handle).await?;
    xlarge_module_employees::migrate(&handle).await?;
    Ok(handle)
}

async fn forget(handle: &Handle) -> Result<()> {
    handle
        .conn()
        .query("UPDATE _schema_version:employees SET fingerprint = NONE;")
        .await
        .map_err(AppError::from)?
        .check()
        .map_err(AppError::from)?;
    Ok(())
}

async fn clocks(handle: &Handle) -> Result<Vec<String>> {
    let mut response = handle
        .conn()
        .query("SELECT <string>at AS at FROM employment_contract_lock;")
        .await
        .map_err(AppError::from)?;
    let rows: Vec<serde_json::Value> = response.take(0).map_err(AppError::from)?;
    Ok(rows
        .iter()
        .filter_map(|row| {
            row.get("at")
                .and_then(|value| value.as_str())
                .map(str::to_string)
        })
        .collect())
}

#[tokio::test]
async fn a_second_apply_makes_the_lock_once_and_leaves_its_clock() -> Result<()> {
    let handle = workspace().await?;
    // A workspace being born does not recompute. The lock is not there yet.
    assert!(clocks(&handle).await?.is_empty());
    forget(&handle).await?;
    assert!(xlarge_module_employees::migrate(&handle).await?);
    let made = clocks(&handle).await?;
    assert_eq!(made.len(), 1, "{made:?}");
    handle
        .conn()
        .query("UPDATE employment_contract_lock:only SET at = d'2020-01-01T00:00:00Z';")
        .await
        .map_err(AppError::from)?
        .check()
        .map_err(AppError::from)?;
    forget(&handle).await?;
    assert!(xlarge_module_employees::migrate(&handle).await?);
    assert_eq!(
        clocks(&handle).await?,
        vec!["2020-01-01T00:00:00Z".to_string()]
    );
    Ok(())
}
