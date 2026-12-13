use super::*;

/// Replace every redirect. The delete and the new rows are one script, so a
/// refusal keeps the redirects that were there.
pub async fn save_redirects(handle: &Handle, save: RedirectSave) -> Result<Vec<Redirect>> {
    let mut items = Vec::with_capacity(save.items.len());
    for item in &save.items {
        if !item.from_path.starts_with('/') || !item.to_path.starts_with('/') {
            return Err(AppError::new("website.bad_path").on_field("path"));
        }
        let status = crate::parity::redirect_status(item.status, item.permanent)?;
        items.push(serde_json::json!({
            "from_path": item.from_path.trim(),
            "to_path": item.to_path.trim(),
            "permanent": crate::parity::status_is_permanent(status),
            "status": status,
        }));
    }
    handle
        .guarded(
            "DELETE redirect;
             FOR $item IN $items {
                 CREATE redirect SET from_path = $item.from_path, to_path = $item.to_path,
                     permanent = $item.permanent, status = $item.status;
             }",
        )
        .bind("items", items)
        .run()
        .await?;
    redirects(handle).await
}

pub async fn redirects(handle: &Handle) -> Result<Vec<Redirect>> {
    let mut response = handle
        .conn()
        .query(
            "SELECT from_path, to_path, permanent, status ?? 301 AS status \
             FROM redirect ORDER BY from_path",
        )
        .await
        .map_err(AppError::from)?;
    response.take(0).map_err(AppError::from)
}
