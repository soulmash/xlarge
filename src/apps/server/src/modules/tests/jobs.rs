#![cfg(test)]
//! A module's jobs on a workspace's boot.

use super::*;

/// A workspace, provisioned the way one really is.
#[cfg(test)]
pub(super) async fn a_workspace() -> Result<(xlarge_platform::db::Db, xlarge_platform::db::Handle)>
{
    use xlarge_platform::db::Db;
    use xlarge_platform::tenant::NewTenant;
    let db = Db::in_memory().await?;
    let (record, _) = crate::provision(
        &db,
        NewTenant {
            key: "acme".into(),
            name: "Acme".into(),
            timezone: None,
            base_currency: None,
            state: None,
        },
    )
    .await?;
    let handle = db.tenant_as_server(&record.id()?).await?;
    Ok((db, handle))
}

/// The job `equipment` declares, as this build declares it.
const THE_HOURLY_RUN: &str = "equipment.raise_due_requests";

/// A module's job is a declaration, re-applied like its schema.
///
/// It was frozen at the first grant. `equipment` declares its hourly run
/// inside `seed::once`, and a seed is sown once ever, so a workspace that
/// already had the job kept whatever the build that first granted it
/// happened to say — a retimed job, a corrected action name and a job a
/// later build adds all stopped at the workspaces that did not exist yet.
/// Nothing said so, and the only repair was editing the row by hand.
///
/// Invisible in development twice over: every database is new, and the
/// platform's own two jobs are re-declared at every boot by
/// `start_the_jobs`, so the mechanism looked as though it worked.
#[tokio::test]
async fn a_boot_brings_a_modules_job_up_to_what_this_build_declares() -> Result<()> {
    use xlarge_platform::jobs;

    let (_db, handle) = a_workspace().await?;
    let fresh = jobs::get(&handle, THE_HOURLY_RUN)
        .await?
        .expect("granting equipment declares its hourly run");
    assert_eq!(
        fresh.every_seconds,
        Some(3600),
        "this build declares the run hourly"
    );

    // The workspace as an earlier build left it: the same job, on that
    // build's interval and naming the action by that build's name, with a
    // run behind it and a time it is next due.
    handle
        .conn()
        .query(
            "UPDATE type::record('job', $key) SET
                     every_seconds = 900, action = 'equipment.raise_due', runs = 3",
        )
        .bind(("key", THE_HOURLY_RUN.to_string()))
        .await
        .map_err(AppError::from)?
        .check()
        .map_err(AppError::from)?;
    let before = jobs::get(&handle, THE_HOURLY_RUN).await?.expect("the job");

    // A boot of this build on that workspace.
    migrate_all(&handle).await?;

    let after = jobs::get(&handle, THE_HOURLY_RUN)
        .await?
        .expect("the job is still there");
    assert_eq!(
        after.every_seconds,
        Some(3600),
        "a retimed job did not reach a workspace that already had it"
    );
    assert_eq!(
        after.action, THE_HOURLY_RUN,
        "a corrected action name did not reach a workspace that already had it"
    );
    // And what the workspace owns is still the workspace's.
    assert_eq!(
        after.runs, 3,
        "the declaration reset what the workspace did"
    );
    assert_eq!(
        after.next_run_at, before.next_run_at,
        "a deploy made a job on every workspace due at once"
    );
    Ok(())
}

/// A job this build adds reaches a workspace that already has the module.
///
/// The other half of "frozen at the first grant": not only could a job not
/// be retimed, a module could not be given one it did not have when the
/// workspace was granted it. A workspace that has the module says so in its
/// own database — the note that its starting data was sown here — and a
/// boot reads that and declares the whole list.
#[tokio::test]
async fn a_job_this_build_adds_reaches_a_workspace_that_already_has_the_module() -> Result<()> {
    use xlarge_platform::jobs;

    let (_db, handle) = a_workspace().await?;
    // The workspace as a build that had no such job left it: equipment
    // granted and sown, and nothing on the schedule.
    handle
        .conn()
        .query("DELETE type::record('job', $key)")
        .bind(("key", THE_HOURLY_RUN.to_string()))
        .await
        .map_err(AppError::from)?
        .check()
        .map_err(AppError::from)?;

    migrate_all(&handle).await?;

    let job = jobs::get(&handle, THE_HOURLY_RUN)
        .await?
        .expect("a job this build declares reaches a workspace that has the module");
    assert_eq!(job.every_seconds, Some(3600));
    assert!(
        job.next_run_at.is_some(),
        "a job on a clock with no time on it never runs"
    );
    Ok(())
}

/// A boot writes no job for a module the workspace was never given.
///
/// `migrate_all` applies only the modules this workspace was given (spec 154),
/// and what a workspace may use is not in its own database to read. So the
/// pass asks what a grant left behind, and a workspace that was never granted
/// the module left neither mark: no note that its starting data was sown,
/// no job under its name.
///
/// It matters because the row is not harmless. A job naming a module the
/// workspace may not use is refused on every run, for ever, into a log
/// nobody is reading
/// (`a_job_naming_a_module_the_tenant_may_not_use_is_refused_like_anything_else`).
#[tokio::test]
async fn a_boot_writes_no_job_for_a_module_the_workspace_was_never_given() -> Result<()> {
    use xlarge_platform::jobs;

    let (_db, handle) = a_workspace().await?;
    // Take the workspace back to before equipment was granted: both marks,
    // because leaving either one behind makes this pass for the wrong
    // reason — it would be answering "the workspace has the module".
    handle
        .conn()
        .query(
            "DELETE type::record('job', $key);
                 DELETE _seeded WHERE module = 'equipment'",
        )
        .bind(("key", THE_HOURLY_RUN.to_string()))
        .await
        .map_err(AppError::from)?
        .check()
        .map_err(AppError::from)?;

    migrate_all(&handle).await?;

    assert!(
        jobs::get(&handle, THE_HOURLY_RUN).await?.is_none(),
        "a boot handed a workspace a job for a module nobody granted it; it would be \
             refused on every run, for ever"
    );
    Ok(())
}

/// A boot that cannot read which modules are on stops, instead of treating
/// the workspace as one with none and skipping their schemas.
#[tokio::test]
async fn a_failed_schema_read_is_returned_rather_than_an_empty_module_list() -> Result<()> {
    let (_db, handle) = a_workspace().await?;
    handle
        .conn()
        .query("REMOVE DATABASE t_acme")
        .await
        .map_err(AppError::from)?
        .check()
        .map_err(AppError::from)?;
    let err = super::modules_on(&handle)
        .await
        .expect_err("the schema read failed");
    assert!(!err.code.is_empty(), "{err}");
    Ok(())
}
