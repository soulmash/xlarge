//! Whose day it is, asked through a context.
//!
//! Contract rule 15 said a day belongs to the workspace and pointed at `Clock`
//! and `LocalDay` — which nothing outside `clock.rs` used. A context now carries
//! the workspace's timezone and the database's clock, so `ctx.today()` is the
//! one door to "today", and a test or a rehearsal can move it.

use xlarge_platform::clock::Clock;
use xlarge_platform::context::Ctx;
use xlarge_platform::db::Db;
use xlarge_platform::error::Result;
use xlarge_platform::files::Store;
use xlarge_platform::tenant::{self, NewTenant};

async fn workspace(db: &Db, key: &str, timezone: &str) -> Result<Ctx> {
    tenant::create(
        db,
        NewTenant {
            key: key.into(),
            name: key.into(),
            timezone: Some(timezone.into()),
            base_currency: None,
            state: None,
        },
    )
    .await?;
    Ctx::system(db, &Store::in_memory(), key).await
}

/// 21:30 in London on the 16th is already the 17th in Istanbul. Two workspaces
/// on one server, one clock: each is told its own day.
#[tokio::test]
async fn a_context_s_day_is_the_workspace_s_day_on_the_clock_its_database_was_given() -> Result<()>
{
    let db = Db::in_memory()
        .await?
        .with_clock(Clock::fixed("2026-09-16T21:30:00Z").expect("an instant"));
    let istanbul = workspace(&db, "acme", "Europe/Istanbul").await?;
    let london = workspace(&db, "beta", "UTC").await?;

    assert_eq!(istanbul.today().to_string(), "2026-09-17");
    assert_eq!(london.today().to_string(), "2026-09-16");
    assert_eq!(istanbul.now(), london.now(), "one clock, two days");
    assert_eq!(istanbul.timezone(), "Europe/Istanbul");
    Ok(())
}

/// A clock ahead keeps moving, and stays the same distance ahead.
#[tokio::test]
async fn a_clock_that_is_ahead_keeps_moving_and_stays_the_same_distance_ahead() -> Result<()> {
    let ahead = Clock::days_ahead(31);
    let first = ahead.now();
    let gap = (first - chrono::Utc::now()).num_hours();
    assert!((743..=744).contains(&gap), "{gap} hours ahead");
    let second = ahead.now();
    assert!(second >= first, "an ahead clock stopped");
    Ok(())
}
