//! The menu as the owner arranges it.

use super::*;

/// Every entry the menu holds for this workspace, whoever reads it: the
/// platform's own and those of every module it has, as `(group, screen,
/// label, order)`. The customer's portal is not in it: only a customer
/// following their link is shown that group, and it is theirs alone.
fn entries(ctx: &Ctx) -> Result<Vec<(String, String, String, i64)>> {
    let product = xlarge_door::product();
    let mut all: Vec<(String, String, String, i64)> = product
        .platform_nav()
        .iter()
        .map(|&(surface, label, group, order, _)| {
            (
                group.to_string(),
                surface.to_string(),
                label.to_string(),
                i64::from(order),
            )
        })
        .collect();
    for manifest in modules::manifests()? {
        if !ctx.workspace_has(&manifest.key) {
            continue;
        }
        for entry in &manifest.extends.nav {
            all.push((
                entry.group.clone(),
                entry.surface.clone(),
                entry.label.clone(),
                i64::from(entry.order),
            ));
        }
    }
    all.retain(|(group, ..)| group != "portal");
    Ok(all)
}

/// The menu in the order everybody here sees it, as the owner arranges it.
pub(super) async fn menu(ctx: &Ctx) -> Result<serde_json::Value> {
    let arranged = xlarge_platform::menu::get(ctx.handle()).await?;
    let mut entries = entries(ctx)?;
    entries.sort_by_key(|(group, screen, _, order)| {
        (
            arranged.group_at(group, xlarge_door::shell::group_rank(group)),
            group.clone(),
            arranged.screen_at(screen, *order),
        )
    });
    let mut groups: Vec<serde_json::Value> = Vec::new();
    for (group, screen, label, _) in entries {
        let field =
            serde_json::json!({ "key": screen, "label": label, "shown": true, "kept": true });
        match groups.iter_mut().find(|g| g["kind"] == group.as_str()) {
            Some(found) => found["fields"]
                .as_array_mut()
                .expect("a group's fields")
                .push(field),
            None => groups.push(serde_json::json!({
                "kind": group,
                "label": format!("shell.group.{group}"),
                "shown": true,
                "kept": true,
                "fields": [field],
            })),
        }
    }
    Ok(serde_json::json!({ "groups": groups, "version": arranged.version }))
}

/// Keep the order the owner arranged: groups and screens the menu knows,
/// each once, in the order given.
pub(super) async fn order_menu(ctx: &Ctx, asked: Ordering) -> Result<serde_json::Value> {
    let product = xlarge_door::product();
    let known_group = |group: &str| product.groups().iter().any(|(known, _)| *known == group);
    let manifests = modules::manifests()?;
    let known_screen = |screen: &str| {
        product.platform_nav().iter().any(|entry| entry.0 == screen)
            || manifests
                .iter()
                .any(|m| m.extends.nav.iter().any(|entry| entry.surface == screen))
    };
    let mut groups: Vec<String> = Vec::new();
    let mut screens: Vec<String> = Vec::new();
    for group in asked.menu {
        if !known_group(&group.kind) {
            return Err(AppError::new("workspace.menu_unknown")
                .with("name", &group.kind)
                .on_field("menu"));
        }
        if !groups.contains(&group.kind) {
            groups.push(group.kind);
        }
        for screen in group.fields {
            if !known_screen(&screen.key) {
                return Err(AppError::new("workspace.menu_unknown")
                    .with("name", &screen.key)
                    .on_field("menu"));
            }
            if !screens.contains(&screen.key) {
                screens.push(screen.key);
            }
        }
    }
    let kept = xlarge_platform::menu::keep(ctx.handle(), &groups, &screens, asked.version).await?;
    Ok(serde_json::json!({ "id": "menu", "version": kept.version, "groups": groups }))
}
