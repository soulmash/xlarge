use xlarge_platform::db::Handle;
use xlarge_platform::error::{AppError, Result};
use xlarge_platform::ids;
use xlarge_platform::page::{Cursor, Listing, Page, SortKey, Source};

use crate::model::{At, NewPosition, Position, PositionChange};

use super::*;

// ────────────────────────────── positions ────────────────────────────

pub async fn add_position(handle: &Handle, input: NewPosition) -> Result<Position> {
    let id = ids::new_id();
    handle
        .guarded(
            "CREATE type::record('positions', $id) SET
                 code = $code, name = $name, collar = $collar,
                 sort_order = $sort_order ?? 0",
        )
        .bind("id", &id)
        // Sent as it was typed; the schema folds it, so every write path gets
        // the same answer.
        .bind("code", input.code)
        .bind("name", input.name)
        .bind("collar", input.collar)
        .bind("sort_order", input.sort_order)
        .run()
        .await
        .map_err(|err| {
            if err.code == "db.duplicate" {
                AppError::new("employees.position_code_taken").on_field("code")
            } else {
                err
            }
        })?;
    position(handle, &id)
        .await
        .map_err(|_| AppError::internal("employees.position_not_created"))
}

pub async fn position(handle: &Handle, id: &str) -> Result<Position> {
    let mut response = handle
        .conn()
        .query(format!(
            "SELECT {POSITION_FIELDS} FROM type::record('positions', $id)"
        ))
        .bind(("id", id.to_string()))
        .await
        .map_err(AppError::from)?;
    let row: Option<Position> = response.take(0).map_err(AppError::from)?;
    row.ok_or_else(|| AppError::not_found("employees.position_not_found").with("id", id))
}

pub async fn update_position(handle: &Handle, change: PositionChange) -> Result<Position> {
    let wrote = touched(
        handle
            .guarded(
                "UPDATE type::record('positions', $id) SET
                     name = IF $set_name THEN $name ELSE name END,
                     collar = IF $set_collar THEN $collar ELSE collar END,
                     sort_order = IF $set_sort_order THEN $sort_order ELSE sort_order END,
                     version = version + 1
                 WHERE version = $version
                     RETURN VALUE record::id(id)",
            )
            .bind("id", &change.id)
            .bind("version", change.version)
            .bind("set_name", change.name.is_some())
            .bind("name", change.name.unwrap_or_default())
            .bind("set_collar", change.collar.is_some())
            .bind("collar", change.collar.unwrap_or_default())
            .bind("set_sort_order", change.sort_order.is_some())
            .bind("sort_order", change.sort_order.unwrap_or_default()),
    )
    .await?;
    if !wrote {
        return Err(position_stale_or_gone(handle, &change.id).await);
    }
    position(handle, &change.id).await
}

/// Put a position away, or bring it back. The row stays and stays in the
/// unfiltered list, and the cards that name it keep naming it
/// (docs/invariants.md 510).
pub async fn set_position_archived(handle: &Handle, at: At, archived: bool) -> Result<Position> {
    let wrote = touched(
        handle
            .guarded(
                "UPDATE type::record('positions', $id)
                     SET archived = $archived, version = version + 1
                     WHERE version = $version
                     RETURN VALUE record::id(id)",
            )
            .bind("id", &at.id)
            .bind("version", at.version)
            .bind("archived", archived),
    )
    .await?;
    if !wrote {
        return Err(position_stale_or_gone(handle, &at.id).await);
    }
    position(handle, &at.id).await
}

/// The positions, in the order a person reads them.
pub async fn positions(
    handle: &Handle,
    page: Page,
    include_archived: bool,
) -> Result<Listing<Position>> {
    let mut filter: Vec<&str> = Vec::new();
    if !include_archived {
        filter.push("archived = false");
    }
    // A picker over this list can be typed into (`docs/module-contract.md`):
    // by code or by name, in whatever case either was typed.
    if page.searched().is_some() {
        filter.push(
            "(fn::fold_key(code) CONTAINS fn::fold_key($query) \
              OR fn::fold_key(name) CONTAINS fn::fold_key($query))",
        );
    }
    xlarge_platform::page::read(
        handle,
        Source {
            table: "positions",
            fields: POSITION_FIELDS,
            order_by: "sort_order",
            sort_key: SortKey::Number,
            newest_first: false,
            filter: &filter,
        },
        &page,
        page.query_binds(),
        |row: &Position| Cursor::at(row.sort_order.to_string(), row.id.clone()),
    )
    .await
}

async fn position_stale_or_gone(handle: &Handle, id: &str) -> AppError {
    match position(handle, id).await {
        Ok(_) => AppError::new("employees.position_stale")
            .with("id", id)
            .on_field("version"),
        Err(err) => err,
    }
}
