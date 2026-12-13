//! A GS1 code and an in-store weight barcode find the product they name (spec 178).

use xlarge_module_products::actions;
use xlarge_module_products::model::NewRecord;
use xlarge_module_products::published;
use xlarge_platform::db::{Db, Handle, TenantId};
use xlarge_platform::error::Result;

async fn ready() -> Result<Handle> {
    let db = Db::in_memory().await?;
    let handle = db.tenant(&TenantId::parse("acme")?).await?;
    xlarge_platform::identity::migrate(&handle).await?;
    xlarge_module_uom::migrate(&handle).await?;
    xlarge_module_uom::actions::seed(&handle).await?;
    xlarge_module_products::migrate(&handle).await?;
    Ok(handle)
}

#[tokio::test]
async fn a_gs1_code_and_a_weight_barcode_find_the_product() -> Result<()> {
    let handle = ready().await?;
    actions::create(
        &handle,
        NewRecord {
            sku: "SODA".into(),
            name: "Caustic soda".into(),
            barcode: Some("8690000000017".into()),
            customs_code: None,
            unit: "KG".into(),
            kind: None,
        },
    )
    .await?;
    actions::create(
        &handle,
        NewRecord {
            sku: "FLOUR".into(),
            name: "Flour".into(),
            barcode: Some("2112345".into()),
            customs_code: None,
            unit: "KG".into(),
            kind: None,
        },
    )
    .await?;

    let found =
        published::by_sku_or_barcode(&handle, "(01)08690000000017(17)271231(10)LOT-9").await?;
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].sku, "SODA");

    let weighed = published::by_sku_or_barcode(&handle, "2112345001500").await?;
    assert_eq!(weighed.len(), 1, "{weighed:?}");
    assert_eq!(weighed[0].sku, "FLOUR");
    let read = published::read_barcode("2112345001500");
    assert_eq!(read.weight.map(|n| n.to_string()).as_deref(), Some("1.50"));
    Ok(())
}
