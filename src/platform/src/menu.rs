//! The menu's order for everybody in a workspace (spec 081): the groups, and
//! the screens inside them, as the owner arranged them. The door's shell sorts
//! the menu by it; a group or a screen the order does not name comes after
//! those it names, in the product's own order, so a module switched on later
//! comes in at the end of its group. A person's own favourites still come
//! first: they are the client's, in the person's own browser.

use serde::{Deserialize, Serialize};
use surrealdb::types::SurrealValue;

use crate::db::Handle;
use crate::error::Result;

/// What the owner arranged, and the version it was read at; empty lists at
/// version 0 where nobody has.
#[derive(Debug, Clone, Default, Serialize, Deserialize, SurrealValue)]
pub struct MenuOrder {
    pub groups: Vec<String>,
    pub screens: Vec<String>,
    pub version: i64,
}

impl MenuOrder {
    /// Where a group comes: its place in the order, or after every one the
    /// order names, at its place in the product's own list.
    pub fn group_at(&self, group: &str, product_rank: usize) -> usize {
        self.groups
            .iter()
            .position(|named| named == group)
            .unwrap_or(self.groups.len() + product_rank)
    }

    /// Where a screen comes inside its group: its place in the order, or
    /// after every one the order names, by its own `order`.
    pub fn screen_at(&self, screen: &str, own_order: i64) -> (usize, i64) {
        match self.screens.iter().position(|named| named == screen) {
            Some(at) => (at, 0),
            None => (self.screens.len(), own_order),
        }
    }
}

/// The workspace's order, or the product's own (empty) where nobody set one.
pub async fn get(handle: &Handle) -> Result<MenuOrder> {
    let mut response = handle
        .conn()
        .query("SELECT groups, screens, version FROM ONLY type::record('menu_order', 'current')")
        .await
        .map_err(crate::error::AppError::from)?;
    let found: Option<MenuOrder> = response.take(0).map_err(crate::error::AppError::from)?;
    Ok(found.unwrap_or_default())
}

/// Keep an order, at the version it was read at: one row, written in the
/// statement that checks its version, so two owners arranging at once both
/// write the same record and the second is told the order moved
/// (`workspace.menu_stale`) rather than putting theirs over the first one's
/// unseen. Empty lists are the product's own order.
pub async fn keep(
    handle: &Handle,
    groups: &[String],
    screens: &[String],
    version: i64,
) -> Result<MenuOrder> {
    handle
        .guarded(
            "LET $row = type::record('menu_order', 'current');
             LET $was = (SELECT VALUE version FROM ONLY $row) ?? 0;
             IF $was != $version {
                 THROW '{\"code\":\"workspace.menu_stale\",\"field\":\"version\"}'
             };
             UPSERT $row SET groups = $groups, screens = $screens, version = $was + 1;",
        )
        .bind("version", version)
        .bind("groups", groups)
        .bind("screens", screens)
        .run()
        .await?;
    get(handle).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_the_order_does_not_name_comes_after_what_it_names_in_the_product_s_order() {
        let order = MenuOrder {
            groups: vec!["commercial".into(), "daily_work".into()],
            screens: vec!["sales.orders".into(), "sales.quotes".into()],
            version: 1,
        };
        assert_eq!(order.group_at("commercial", 3), 0);
        assert_eq!(order.group_at("daily_work", 0), 1);
        // The product's laboratory (1) before its system (5), both after.
        assert!(order.group_at("laboratory", 1) < order.group_at("system", 5));
        assert!(order.group_at("laboratory", 1) > 1);
        assert!(order.screen_at("sales.orders", 20) < order.screen_at("sales.quotes", 10));
        assert!(order.screen_at("sales.quotes", 10) < order.screen_at("sales.performance", 22));
        assert!(order.screen_at("stock.list", 1) < order.screen_at("sales.performance", 22));
        let none = MenuOrder::default();
        assert!(none.screen_at("sales.quotes", 10) < none.screen_at("sales.orders", 20));
    }
}
