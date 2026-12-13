//! Starting data a module brings when a workspace is allowed to use it.
//!
//! A seed is not a migration. A schema is the truth and is applied again
//! whenever its version moves; starting data is written once and then belongs to
//! the workspace. A person who deletes a default unit deleted it on purpose, and
//! a seed that came back on the next grant would be arguing with them.
//!
//! So this records what has been sown, in the tenant's own database, and never
//! sows it twice — not because the seed function is careful, but because it is
//! not asked again. `schema::apply` is the sibling, and the shape is deliberately
//! the same so there is one thing to learn.
//!
//! **Two things are not true yet, said plainly**, because a gap nobody measures
//! is a gap somebody stops believing in.
//!
//! *A seed that dies half way leaves its rows and no record.* `once` runs the
//! body and then writes the note, with no transaction around the pair — it
//! cannot have one, because the body is an arbitrary closure and a transaction
//! would have to wrap queries it does not own. So a process killed between the
//! two is asked again on the next grant, on top of rows it already wrote.
//!
//! *Two grants at once both run the body.* Nothing is claimed before the body
//! runs, so two callers can both pass `already` and both sow.
//!
//! Both are survivable **only because a seed is written to be idempotent**, and
//! that is now a requirement rather than an accident: every row a seed writes
//! is guarded so that writing it twice changes nothing. `uom`'s does this, and
//! `seed_is_idempotent` in `tests/seeds.rs` is what says every seed in the
//! build does. Closing the gaps properly means a claim row written before the
//! body, which is a change to this file and not to the modules.

use surrealdb::types::SurrealValue;

use crate::db::Handle;
use crate::error::{AppError, Result};

/// The table that records which module has sown its starting data here.
pub const SEEDED_TABLE: &str = "_seeded";

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, SurrealValue)]
pub struct Sown {
    pub module: String,
    pub rows: i64,
    pub sown_at: chrono::DateTime<chrono::Utc>,
}

/// Run `body` once for this module on this database, ever.
///
/// Returns the number of rows it wrote the first time, and `None` on every
/// call after that. The record is written in the same database as the rows, so
/// a workspace restored from a backup carries its own answer rather than one
/// kept somewhere else about it.
pub async fn once<F, Fut>(handle: &Handle, module: &str, body: F) -> Result<Option<usize>>
where
    F: FnOnce() -> Fut,
    Fut: std::future::Future<Output = Result<usize>>,
{
    ensure_table(handle).await?;
    if already(handle, module).await? {
        return Ok(None);
    }
    let rows = body().await?;
    handle
        .conn()
        .upsert::<Option<Sown>>((SEEDED_TABLE, module))
        .content(Sown {
            module: module.to_string(),
            rows: rows as i64,
            sown_at: chrono::Utc::now(),
        })
        .await
        .map_err(AppError::from)?;
    tracing::info!(module, rows, "seed sown");
    Ok(Some(rows))
}

/// Whether this module has already sown here.
pub async fn already(handle: &Handle, module: &str) -> Result<bool> {
    ensure_table(handle).await?;
    let row: Option<Sown> = handle
        .conn()
        .select((SEEDED_TABLE, module))
        .await
        .map_err(AppError::from)?;
    Ok(row.is_some())
}

async fn ensure_table(handle: &Handle) -> Result<()> {
    handle
        .conn()
        .query(format!(
            "DEFINE TABLE IF NOT EXISTS {SEEDED_TABLE} SCHEMAFULL PERMISSIONS FOR select FULL;
             DEFINE FIELD IF NOT EXISTS module ON {SEEDED_TABLE} TYPE string;
             DEFINE FIELD IF NOT EXISTS rows ON {SEEDED_TABLE} TYPE int;
             DEFINE FIELD IF NOT EXISTS sown_at ON {SEEDED_TABLE} TYPE datetime;"
        ))
        .await
        .map_err(AppError::from)?
        .check()
        .map_err(AppError::from)?;
    Ok(())
}
