//! The addresses demo visitors give (spec 011).
//!
//! A visitor who wants their demo laboratory for an hour rather than ten
//! minutes gives an e-mail address and gets a code there. The address is kept
//! here, in the platform's database: the sandbox it was given in is gone within
//! the hour. It is personal data, so it is kept for exactly what the privacy
//! page says — the code, and news about XL only when the visitor ticked that —
//! for a year, and removed at once when they ask. It is never written to a log.

use crate::db::Db;
use crate::error::{AppError, Result};

/// How long an address is kept, in days.
pub const KEPT_DAYS: i64 = 365;

/// Keep an address a visitor gave, and whether they asked for news.
pub async fn keep(db: &Db, email: &str, news: bool) -> Result<()> {
    let platform = db.platform().await?;
    platform
        .conn()
        .query("CREATE demo_lead SET email = $email, news = $news")
        .bind(("email", email.trim().to_lowercase()))
        .bind(("news", news))
        .await
        .map_err(AppError::from)?
        .check()
        .map_err(AppError::from)?;
    Ok(())
}

/// Remove every address kept for this e-mail, when its owner asks. Returns
/// how many were removed.
pub async fn forget(db: &Db, email: &str) -> Result<usize> {
    let platform = db.platform().await?;
    let mut response = platform
        .conn()
        .query("DELETE demo_lead WHERE email = $email RETURN BEFORE")
        .bind(("email", email.trim().to_lowercase()))
        .await
        .map_err(AppError::from)?;
    let gone: Vec<serde_json::Value> = response.take(0).map_err(AppError::from)?;
    Ok(gone.len())
}

/// Remove every address kept longer than a year. Returns how many.
pub async fn sweep(db: &Db, now: chrono::DateTime<chrono::Utc>) -> Result<usize> {
    let platform = db.platform().await?;
    let mut response = platform
        .conn()
        .query("DELETE demo_lead WHERE at_ns < time::nano(type::datetime($before)) RETURN BEFORE")
        .bind((
            "before",
            (now - chrono::Duration::days(KEPT_DAYS)).to_rfc3339(),
        ))
        .await
        .map_err(AppError::from)?;
    let gone: Vec<serde_json::Value> = response.take(0).map_err(AppError::from)?;
    Ok(gone.len())
}

/// How many addresses are kept, and how many of them asked for news: what an
/// operator is told, never the addresses themselves.
pub async fn counted(db: &Db) -> Result<(usize, usize)> {
    let platform = db.platform().await?;
    let mut response = platform
        .conn()
        .query(
            "RETURN [count(SELECT id FROM demo_lead), count(SELECT id FROM demo_lead WHERE news)]",
        )
        .await
        .map_err(AppError::from)?;
    let both: Vec<usize> = response.take(0).map_err(AppError::from)?;
    Ok((
        both.first().copied().unwrap_or(0),
        both.get(1).copied().unwrap_or(0),
    ))
}
