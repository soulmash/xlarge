use super::*;
use rust_decimal::Decimal;
use xlarge_platform::db::{Db, TenantId};

/// The read said the code was missing and the insert then lost to the
/// unique index. The loss is not an error: the name stays, and a code
/// later in the list is still stored.
#[tokio::test]
async fn a_blind_second_load_keeps_the_stored_name_and_the_rest() -> Result<()> {
    let db = Db::in_memory().await?;
    let handle = db.tenant(&TenantId::parse("held")?).await?;
    xlarge_platform::identity::migrate(&handle).await?;
    crate::migrate(&handle).await?;
    let first = [crate::published::WithholdingToLoad {
        code: "601".into(),
        name: "Kept".into(),
        fraction: Decimal::new(4, 1),
    }];
    assert_eq!(load_withholding_codes(&handle, &first).await?, 1);
    insert_withholdings_blindly(u32::MAX);
    let second = [
        crate::published::WithholdingToLoad {
            code: "601".into(),
            name: "Other".into(),
            fraction: Decimal::new(9, 1),
        },
        crate::published::WithholdingToLoad {
            code: "602".into(),
            name: "Next".into(),
            fraction: Decimal::new(5, 1),
        },
    ];
    assert_eq!(load_withholding_codes(&handle, &second).await?, 1);
    let mut response = handle
        .conn()
        .query(
            "SELECT name, fraction FROM invoice_withholding WHERE code = '601';
                 SELECT code FROM invoice_withholding WHERE code = '602'",
        )
        .await
        .map_err(AppError::from)?;
    let kept: Vec<serde_json::Value> = response.take(0).map_err(AppError::from)?;
    let next: Vec<serde_json::Value> = response.take(1).map_err(AppError::from)?;
    assert_eq!(kept[0]["name"], "Kept");
    assert_eq!(next.len(), 1);
    Ok(())
}
