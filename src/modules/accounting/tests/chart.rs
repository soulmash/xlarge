//! The uniform chart as a template (spec 178): loading adds what is missing
//! and leaves an account the workspace already has.

use xlarge_module_accounting::chart::{self, TEMPLATE};
use xlarge_module_accounting::ledger;
use xlarge_platform::db::{Db, Handle, TenantId};
use xlarge_platform::error::{AppError, Result};
use xlarge_platform::tenant;

async fn open(db: &Db, key: &str) -> Result<Handle> {
    tenant::create(
        db,
        tenant::NewTenant {
            key: key.into(),
            name: key.into(),
            timezone: Some("Europe/Istanbul".into()),
            base_currency: None,
            state: None,
        },
    )
    .await?;
    let handle = db.tenant(&TenantId::parse(key)?).await?;
    xlarge_module_accounting::migrate(&handle).await?;
    Ok(handle)
}

async fn count(handle: &Handle) -> Result<i64> {
    let mut response = handle
        .conn()
        .query("SELECT count() FROM account GROUP ALL")
        .await
        .map_err(AppError::from)?;
    let rows: Vec<serde_json::Value> = response.take(0).map_err(AppError::from)?;
    Ok(rows
        .first()
        .and_then(|row| row.get("count"))
        .and_then(serde_json::Value::as_i64)
        .unwrap_or(0))
}

async fn put(handle: &Handle, code: &str, name: &str) -> Result<()> {
    handle
        .guarded("CREATE account SET code = $code, name = $name, kind = 'asset';")
        .bind("code", code.to_string())
        .bind("name", name.to_string())
        .run()
        .await
        .map(|_| ())
}

/// A workspace that already has accounts keeps them. Loading fills the rest
/// of the uniform chart, and a second load adds nothing.
// invariant 443
#[tokio::test]
async fn loading_the_uniform_chart_adds_only_what_is_missing() -> Result<()> {
    let db = Db::in_memory().await?;
    let kept = open(&db, "kept").await?;
    put(&kept, "100", "Özel Kasa").await?;
    put(&kept, "100.99", "Petty cash").await?;

    let first = chart::load(&kept, TEMPLATE).await?;
    assert_eq!(first.template, TEMPLATE);
    assert_eq!(first.total, chart::LEN);
    assert_eq!(first.added, chart::LEN - 1, "100 was already there");
    assert_eq!(
        count(&kept).await?,
        i64::try_from(chart::LEN).expect("fits") + 1
    );

    let cash = ledger::by_code(&kept, "100").await?.expect("100");
    assert_eq!(cash.name, "Özel Kasa");
    assert_eq!(cash.kind, "asset");
    let own = ledger::by_code(&kept, "100.99").await?.expect("100.99");
    assert_eq!(own.name, "Petty cash");
    let buyers = ledger::by_code(&kept, "120").await?.expect("120");
    assert_eq!(buyers.name, "Alıcılar");
    assert!(ledger::by_code(&kept, "799").await?.is_some());
    assert!(ledger::by_code(&kept, "698").await?.is_some());

    kept.guarded("UPDATE account SET archived = true, version = version + 1 WHERE code = '120';")
        .run()
        .await?;
    let again = chart::load(&kept, TEMPLATE).await?;
    assert_eq!(again.added, 0);
    let buyers = ledger::by_code(&kept, "120").await?.expect("120");
    assert!(buyers.archived, "an archived account stays archived");
    assert_eq!(buyers.name, "Alıcılar");
    assert_eq!(ledger::seed(&kept).await?, 0);

    let fresh = open(&db, "fresh").await?;
    assert_eq!(ledger::seed(&fresh).await?, chart::LEN);
    assert_eq!(
        count(&fresh).await?,
        i64::try_from(chart::LEN).expect("fits")
    );
    assert_eq!(ledger::seed(&fresh).await?, 0);
    let cheques = ledger::by_code(&fresh, "103").await?.expect("103");
    assert_eq!(cheques.name, "Verilen Çekler ve Ödeme Emirleri");
    assert_eq!(cheques.kind, "asset");

    let refused = chart::load(&fresh, "other")
        .await
        .expect_err("no such chart");
    assert_eq!(refused.code, "accounting.no_such_chart");
    Ok(())
}
