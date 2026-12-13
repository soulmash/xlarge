use super::*;

/// A menu address is a path on this site, or an `http`/`https` URL. Anything
/// else, including `javascript:` and a protocol-relative address, is drawn as
/// `href` and is refused.
fn menu_path(raw: &str) -> Result<String> {
    let text = raw.trim();
    if text.is_empty() || text.chars().count() > 500 || !menu_path_ok(text) {
        return Err(AppError::new("website.bad_path").on_field("path"));
    }
    Ok(text.to_string())
}

fn menu_path_ok(text: &str) -> bool {
    let site = text.starts_with('/')
        && !text.starts_with("//")
        && !text.contains("..")
        && !text.contains('\\')
        && !text.contains(':')
        && !text.chars().any(|ch| ch.is_whitespace() || ch.is_control());
    if site {
        return true;
    }
    let lower = text.to_ascii_lowercase();
    let rest = lower
        .strip_prefix("https://")
        .or_else(|| lower.strip_prefix("http://"));
    let Some(rest) = rest else {
        return false;
    };
    !rest.is_empty()
        && !rest.starts_with('/')
        && !lower.contains("javascript:")
        && !text
            .chars()
            .any(|ch| ch.is_whitespace() || ch.is_control() || ch == '\\')
}

/// Replace the menu. Positions follow the order given. The delete and the
/// new rows are one script, so a refusal keeps the menu that was there.
pub async fn save_menu(handle: &Handle, save: MenuSave) -> Result<Vec<MenuItem>> {
    let mut items = Vec::with_capacity(save.items.len());
    for (position, item) in save.items.iter().enumerate() {
        items.push(serde_json::json!({
            "label": item.label.trim(),
            "path": menu_path(&item.path)?,
            "position": position as i64,
            "new_window": item.new_window,
            "mega": item.mega,
        }));
    }
    handle
        .guarded(
            "DELETE menu;
             FOR $item IN $items {
                 CREATE menu SET label = $item.label, path = $item.path,
                     position = $item.position, new_window = $item.new_window,
                     mega = $item.mega;
             }",
        )
        .bind("items", items)
        .run()
        .await?;
    menu(handle).await
}

pub async fn menu(handle: &Handle) -> Result<Vec<MenuItem>> {
    let mut response = handle
        .conn()
        .query(
            "SELECT label, path, new_window ?? false AS new_window, mega ?? false AS mega \
             FROM menu ORDER BY position",
        )
        .await
        .map_err(AppError::from)?;
    response.take(0).map_err(AppError::from)
}
