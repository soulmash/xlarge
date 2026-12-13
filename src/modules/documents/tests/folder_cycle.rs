//! A folder tree is checked inside the write, not by a read that finishes first.
//!
//! Two moves at once each read a tree the other has not changed yet (ADR 0014,
//! idiom 12). The schema walks the new parent and writes one lock row, so the
//! loser runs again and sees the winner's edge. Sixty-four levels is the walk's
//! bound, the same bound the reporting line and the asset tree already use: past
//! it the write is refused rather than treated as a tree nobody finished looking at.

use xlarge_platform::db::{Db, Handle, TenantId};
use xlarge_platform::error::{AppError, Result};

async fn workspace(db: &Db, name: &str) -> Result<Handle> {
    let handle = db.tenant(&TenantId::parse(name)?).await?;
    xlarge_platform::identity::migrate(&handle).await?;
    xlarge_module_documents::migrate(&handle).await?;
    xlarge_module_documents::seed(&handle).await?;
    Ok(handle)
}

async fn raw(handle: &Handle, body: &str) -> Result<()> {
    handle.guarded(body).run().await.map(|_| ())
}

fn refused(outcome: Result<()>, why: &str) -> AppError {
    match outcome {
        Ok(()) => panic!("{why}: the write went through"),
        Err(err) => err,
    }
}

async fn parent_of(handle: &Handle, key: &str) -> Result<Option<String>> {
    let mut response = handle
        .conn()
        .query(format!(
            "RETURN IF document_folder:{key}.parent = NONE THEN NONE \
             ELSE record::id(document_folder:{key}.parent) END"
        ))
        .await
        .map_err(AppError::from)?;
    response.take(0).map_err(AppError::from)
}

#[tokio::test]
async fn a_folder_cannot_sit_inside_itself_or_a_folder_under_it() -> Result<()> {
    let db = Db::in_memory().await?;
    let handle = workspace(&db, "acme").await?;
    raw(&handle, "CREATE document_folder:a SET name = 'A'").await?;
    raw(&handle, "CREATE document_folder:b SET name = 'B'").await?;
    raw(&handle, "CREATE document_folder:c SET name = 'C'").await?;

    let err = refused(
        raw(
            &handle,
            "UPDATE document_folder:a SET parent = document_folder:a, version += 1",
        )
        .await,
        "a folder inside itself",
    );
    assert_eq!(err.code, "documents.folder_in_itself");
    assert_eq!(parent_of(&handle, "a").await?, None);

    raw(
        &handle,
        "UPDATE document_folder:b SET parent = document_folder:a, version += 1",
    )
    .await?;
    raw(
        &handle,
        "UPDATE document_folder:c SET parent = document_folder:b, version += 1",
    )
    .await?;

    let err = refused(
        raw(
            &handle,
            "UPDATE document_folder:a SET parent = document_folder:c, version += 1",
        )
        .await,
        "a folder inside a folder under it",
    );
    assert_eq!(err.code, "documents.folder_in_itself");
    assert_eq!(err.field.as_deref(), Some("parent"));
    assert_eq!(parent_of(&handle, "a").await?, None, "nothing was written");
    Ok(())
}

/// Two people close a cycle at the same moment: A under B and B under A.
///
/// Each write reads the other's row only. Without the lock both commit. With
/// it they collide, the loser runs again, and the second run sees the winner.
#[tokio::test(flavor = "multi_thread", worker_threads = 8)]
async fn two_folders_moved_at_once_cannot_close_a_cycle() -> Result<()> {
    for window in [false, true] {
        for round in 0..20 {
            let db = Db::in_memory().await?;
            let t = workspace(&db, &format!("acme{round}")).await?;
            raw(&t, "CREATE document_folder:a SET name = 'A'").await?;
            raw(&t, "CREATE document_folder:b SET name = 'B'").await?;
            let pause = if window { "SLEEP 15ms;" } else { "" };
            let mut tasks = Vec::new();
            for (who, over) in [("a", "b"), ("b", "a")] {
                let own = t.own_session().await?;
                let body = format!(
                    "{pause} UPDATE document_folder:{who} SET parent = document_folder:{over}, version += 1"
                );
                tasks.push(tokio::spawn(async move {
                    own.guarded(body).run().await.map(|_| ())
                }));
            }
            let mut won = 0;
            let mut refusals = Vec::new();
            for task in tasks {
                match task.await.expect("a writer panicked") {
                    Ok(()) => won += 1,
                    Err(err) => refusals.push(err.code),
                }
            }
            assert_eq!(
                won, 1,
                "window={window} round={round}: exactly one of two cycle-closing moves may land"
            );
            assert_eq!(
                refusals,
                vec!["documents.folder_in_itself".to_string()],
                "window={window} round={round}: the loser is refused for the cycle"
            );
            let a = parent_of(&t, "a").await?;
            let b = parent_of(&t, "b").await?;
            assert!(
                a.is_none() || b.is_none(),
                "window={window} round={round}: a={a:?} b={b:?} is a cycle"
            );
        }
    }

    // Two moves that do not close a cycle both land. The lock queues them.
    let db = Db::in_memory().await?;
    let t = workspace(&db, "wide").await?;
    for key in ["root", "x", "y"] {
        raw(
            &t,
            &format!("CREATE document_folder:{key} SET name = '{key}'"),
        )
        .await?;
    }
    let mut tasks = Vec::new();
    for who in ["x", "y"] {
        let own = t.own_session().await?;
        let body =
            format!("UPDATE document_folder:{who} SET parent = document_folder:root, version += 1");
        tasks.push(tokio::spawn(async move {
            own.guarded(body).run().await.map(|_| ())
        }));
    }
    for task in tasks {
        task.await.expect("a writer panicked")?;
    }
    assert_eq!(parent_of(&t, "x").await?.as_deref(), Some("root"));
    assert_eq!(parent_of(&t, "y").await?.as_deref(), Some("root"));
    Ok(())
}

/// A later schema apply creates the lock once and leaves a clock already stored
/// (spec 198). A workspace being born does not recompute; the seed makes the row.
#[tokio::test]
async fn a_second_apply_makes_the_folder_lock_once_and_leaves_its_clock() -> Result<()> {
    let db = Db::in_memory().await?;
    let handle = db.tenant(&TenantId::parse("acme")?).await?;
    xlarge_platform::identity::migrate(&handle).await?;
    xlarge_module_documents::migrate(&handle).await?;
    assert!(
        clocks(&handle).await?.is_empty(),
        "a new workspace does not recompute"
    );
    forget(&handle).await?;
    assert!(xlarge_module_documents::migrate(&handle).await?);
    assert_eq!(clocks(&handle).await?.len(), 1);
    handle
        .conn()
        .query("UPDATE document_folder_lock:only SET at = d'2020-01-01T00:00:00Z';")
        .await
        .map_err(AppError::from)?
        .check()
        .map_err(AppError::from)?;
    forget(&handle).await?;
    assert!(xlarge_module_documents::migrate(&handle).await?);
    assert_eq!(
        clocks(&handle).await?,
        vec!["2020-01-01T00:00:00Z".to_string()]
    );
    Ok(())
}

async fn forget(handle: &Handle) -> Result<()> {
    handle
        .conn()
        .query("UPDATE _schema_version:documents SET fingerprint = NONE;")
        .await
        .map_err(AppError::from)?
        .check()
        .map_err(AppError::from)?;
    Ok(())
}

async fn clocks(handle: &Handle) -> Result<Vec<String>> {
    let mut response = handle
        .conn()
        .query("SELECT <string>at AS at FROM document_folder_lock;")
        .await
        .map_err(AppError::from)?;
    let rows: Vec<serde_json::Value> = response.take(0).map_err(AppError::from)?;
    Ok(rows
        .iter()
        .filter_map(|row| {
            row.get("at")
                .and_then(|value| value.as_str())
                .map(str::to_string)
        })
        .collect())
}

#[tokio::test]
async fn a_folder_tree_deeper_than_the_walk_is_refused() -> Result<()> {
    let db = Db::in_memory().await?;
    let handle = workspace(&db, "deep").await?;
    raw(&handle, "CREATE document_folder:n0 SET name = 'n0'").await?;
    for level in 1..=64 {
        raw(
            &handle,
            &format!(
                "CREATE document_folder:n{level} SET name = 'n{level}', \
                 parent = document_folder:n{}",
                level - 1
            ),
        )
        .await?;
    }
    let err = refused(
        raw(
            &handle,
            "CREATE document_folder:under SET name = 'under', parent = document_folder:n64",
        )
        .await,
        "a tree longer than the walk",
    );
    assert_eq!(err.code, "documents.folder_too_deep");
    raw(
        &handle,
        "CREATE document_folder:under SET name = 'under', parent = document_folder:n63",
    )
    .await?;
    Ok(())
}
