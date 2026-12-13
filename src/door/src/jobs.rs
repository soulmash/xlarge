//! The work a product runs by itself (spec 166).
//!
//! A module declares its jobs in `seed()`, and the outbox is drained by a job
//! that calls `events.drain`. The server has its own loop for xlarge; a
//! product outside the workspace calls this once in `main`, so a product that
//! mounts no modules never starts one. The loop is not hidden in `install`: a
//! test that mounts a set should not leave a thread behind it.

use xlarge_platform::context::Ctx;
use xlarge_platform::db::{Db, TenantId};
use xlarge_platform::error::Result;
use xlarge_platform::files::Store;
use xlarge_platform::jobs::{self, NewJob, Schedule};
use xlarge_platform::registry::Registry;

/// How often a product looks for work that is due. The same beat as xlarge's
/// own server: a job asked for by hand runs while somebody is still watching.
pub const TICK_SECONDS: u64 = 15;

/// Start the product's job loop. Called once, by the product, after `install`
/// and its workspace is ready. The loop drains the outbox every beat and runs
/// whatever the mounted modules have declared.
pub async fn start_jobs(db: Db, store: Store, tenant: TenantId, registry: Registry) -> Result<()> {
    declare(&db, &tenant).await?;
    tokio::spawn(async move {
        let mut beat = tokio::time::interval(std::time::Duration::from_secs(TICK_SECONDS));
        loop {
            beat.tick().await;
            if let Err(err) = one_pass(&db, &store, &tenant, &registry).await {
                tracing::error!(tenant = tenant.as_str(), error = %err, "the jobs runner could not finish a pass");
            }
        }
    });
    Ok(())
}

/// One workspace's pass, as the loop runs it: a fresh system context, so a
/// suspended workspace or a module taken away takes effect at the next beat.
pub async fn one_pass(
    db: &Db,
    store: &Store,
    tenant: &TenantId,
    registry: &Registry,
) -> Result<jobs::Pass> {
    let ctx = Ctx::system(db, store, tenant.as_str()).await?;
    let timezone = ctx.timezone().to_string();
    jobs::tick(&ctx, registry, &timezone, &jobs::runner_name()).await
}

/// Declare the outbox drain. The modules' own jobs are declared by their
/// `seed()`, which the mount helper runs; this is the one the door owes.
/// `start_jobs` calls it, and a test that runs one pass directly calls it
/// rather than waiting for the beat.
pub async fn declare(db: &Db, tenant: &TenantId) -> Result<()> {
    let record = xlarge_platform::tenant::get(db, tenant.as_str()).await?;
    let timezone = record.timezone.clone();
    let handle = db.tenant(tenant).await?;
    jobs::ensure(
        &handle,
        NewJob {
            key: "events.drain".into(),
            action: "events.drain".into(),
            input: None,
            schedule: Schedule::Every,
            every_seconds: Some(TICK_SECONDS as i64),
            at_hour: None,
            at_minute: None,
        },
        &timezone,
    )
    .await?;
    Ok(())
}
