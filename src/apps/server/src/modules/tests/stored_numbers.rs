#![cfg(test)]
//! The numbers every module stores.

use super::*;

/// Every decimal column of a workspace carries the bound that keeps a sum over
/// it inside a decimal's range (GHSA-g422-fj9r-m92g). A computed column has no
/// rule of its own; what it is computed from does.
#[tokio::test]
async fn every_decimal_a_workspace_stores_is_bounded() -> Result<()> {
    let (_db, handle) = super::jobs::a_workspace().await?;
    let info: Option<serde_json::Value> = handle.conn().query("INFO FOR DB").await?.take(0)?;
    let info = info.expect("the database");
    let tables = info["tables"].as_object().expect("its tables");
    let mut seen = 0;
    let mut unbounded = Vec::new();
    for table in tables.keys() {
        let info: Option<serde_json::Value> = handle
            .conn()
            .query(format!("INFO FOR TABLE {table}"))
            .await?
            .take(0)?;
        let info = info.expect("the table");
        for (field, text) in info["fields"].as_object().expect("its fields") {
            let text = text.as_str().unwrap_or_default();
            let stored = text.contains("decimal") && !text.contains(" COMPUTED ");
            if !stored {
                continue;
            }
            seen += 1;
            if !text.contains("1000000000000000dec") {
                unbounded.push(format!("{table}.{field}: {text}"));
            }
        }
    }
    assert!(seen > 250, "only {seen} decimal columns were looked at");
    assert!(unbounded.is_empty(), "{}", unbounded.join("\n"));
    Ok(())
}
