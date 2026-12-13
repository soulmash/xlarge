//! Spec 177. What a database user defined with no `ROLES` clause actually is,
//! on the embedded engine `Db` opens for `mem://` (surrealdb 3.3.5, the pin).
//! Authentication is on, the way a server starts: without it an anonymous
//! session never consults table permissions.
//!
//! One connection is the datastore. A second `connect("mem://")` would be a
//! second, empty database, so a second principal signs in on a session of the
//! connection that defined it (`Handle::own_session`).

use xlarge_platform::db::{Credentials, Db, Handle, Level, TenantId};
use xlarge_platform::error::{AppError, Result};

const NS: &str = "yerly";
const DB: &str = "t_probe";

fn root() -> Credentials {
    Credentials {
        username: "root".into(),
        password: "root".into(),
        level: Level::Root,
    }
}

async fn workspace() -> Result<Handle> {
    let db = Db::connect_as("mem://", NS, Some(root())).await?;
    db.tenant_as_server(&TenantId::parse("probe")?).await
}

async fn select(handle: &Handle, sql: &str) -> Result<Vec<serde_json::Value>> {
    let mut response = handle.conn().query(sql).await?.check()?;
    Ok(response.take(0)?)
}

fn shown(value: &impl std::fmt::Debug) -> String {
    format!("{value:?}")
}

/// A database user defined with no `ROLES` clause is stored as a viewer, and
/// a viewer bypasses table permissions, so it reads a table whose select
/// permission is `NONE`. There is no roleless database user to limit to a
/// named set of tables. Measured on surrealdb 3.3.5.
#[tokio::test]
async fn a_database_user_defined_with_no_roles_is_a_viewer_and_reads_a_none_table() -> Result<()> {
    let root = workspace().await?;
    root.conn()
        .query(
            "DEFINE TABLE shut_book SCHEMALESS PERMISSIONS FOR select NONE;
             CREATE shut_book:one SET name = 'hidden';
             DEFINE USER roleless ON DATABASE PASSWORD 'roleless-pass';",
        )
        .await?
        .check()?;

    let mut info = root.conn().query("INFO FOR DB").await?.check()?;
    let info: Option<serde_json::Value> = info.take(0)?;
    let info_text = shown(&info).to_ascii_lowercase();
    assert!(
        info_text.contains("roleless") && info_text.contains("viewer"),
        "a database user defined with no ROLES is stored as a viewer; info={info:?}"
    );

    let reader = root.own_session().await?;
    reader
        .conn()
        .signin(surrealdb::opt::auth::Database {
            namespace: NS.into(),
            database: DB.into(),
            username: "roleless".into(),
            password: "roleless-pass".into(),
        })
        .await
        .map_err(AppError::from)?;
    reader
        .conn()
        .use_ns(NS)
        .use_db(DB)
        .await
        .map_err(AppError::from)?;

    let shut_rows = select(&reader, "SELECT * FROM shut_book").await?;
    assert!(
        shown(&shut_rows).contains("hidden"),
        "a viewer reads a table with PERMISSIONS FOR select NONE; rows={shut_rows:?}"
    );
    Ok(())
}
