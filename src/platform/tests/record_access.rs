//! Spec 177. A record access method on a workspace database, measured on the
//! embedded engine (surrealdb 3.3.5). The session signs in as the alert
//! reader record. Table permissions are what that session is allowed to see
//! and change. No `surreal` binary is started.

use xlarge_platform::db::{Credentials, Db, Handle, Level, TenantId};
use xlarge_platform::error::{AppError, Result};

const NS: &str = "yerly";
const DB: &str = "t_probe";
const PASS: &str = "alert-pass";
const SEALED: &str = "sealed";

fn root_credentials() -> Credentials {
    Credentials {
        username: "root".into(),
        password: "root".into(),
        level: Level::Root,
    }
}

async fn workspace() -> Result<Handle> {
    let db = Db::connect_as("mem://", NS, Some(root_credentials())).await?;
    db.tenant_as_server(&TenantId::parse("probe")?).await
}

async fn run(handle: &Handle, sql: &str) -> std::result::Result<Vec<serde_json::Value>, String> {
    let response = match handle.conn().query(sql).await {
        Ok(response) => response,
        Err(err) => return Err(err.to_string()),
    };
    let mut response = match response.check() {
        Ok(response) => response,
        Err(err) => return Err(err.to_string()),
    };
    response.take(0).map_err(|err| err.to_string())
}

fn text(rows: &[serde_json::Value]) -> String {
    serde_json::to_string(rows).unwrap_or_default()
}

/// The alert reader record, signed in through `DEFINE ACCESS ... ON DATABASE
/// TYPE RECORD`, reads a table that grants select, reads nothing from one
/// that grants nothing, follows no link into that table, and writes only a
/// table that grants the write.
#[tokio::test]
async fn a_record_access_session_obeys_table_permissions() -> Result<()> {
    let root = workspace().await?;
    root.conn()
        .query(
            "DEFINE TABLE alert_reader SCHEMALESS PERMISSIONS NONE;
             DEFINE TABLE open_book SCHEMALESS PERMISSIONS FOR select FULL;
             DEFINE TABLE shut_book SCHEMALESS PERMISSIONS NONE;
             DEFINE TABLE wide_open SCHEMALESS PERMISSIONS FULL;
             DEFINE ACCESS alert ON DATABASE TYPE RECORD
                 SIGNIN ( SELECT * FROM alert_reader WHERE pass = $pass )
                 DURATION FOR SESSION 12h;
             CREATE alert_reader:reader SET pass = 'alert-pass';
             CREATE shut_book:one SET name = 'hidden', token = 'sealed';
             CREATE open_book:one SET name = 'visible', secret = shut_book:one;",
        )
        .await?
        .check()?;

    // The queries below are only a measurement if root, who bypasses
    // permissions, does see the sealed row through each of them.
    let root_link = run(&root, "SELECT secret.token FROM open_book").await;
    let root_fetch = run(&root, "SELECT * FROM open_book FETCH secret").await;
    let root_type = run(&root, "SELECT * FROM type::table('shut_book')").await;
    for (name, outcome) in [
        ("link", &root_link),
        ("fetch", &root_fetch),
        ("type::table", &root_type),
    ] {
        let seen = match outcome {
            Ok(rows) => text(rows),
            Err(err) => err.clone(),
        };
        assert!(
            seen.contains(SEALED),
            "root must see the sealed row through {name}, or the reader's result proves nothing; saw {seen}"
        );
    }

    let reader = root.own_session().await?;
    reader
        .conn()
        .signin(surrealdb::opt::auth::Record {
            namespace: NS.into(),
            database: DB.into(),
            access: "alert".into(),
            params: serde_json::json!({ "pass": PASS }),
        })
        .await
        .map_err(AppError::from)?;
    reader
        .conn()
        .use_ns(NS)
        .use_db(DB)
        .await
        .map_err(AppError::from)?;

    let who = run(&reader, "RETURN <string>$auth").await;
    assert!(
        matches!(who, Ok(ref rows) if text(rows).contains("alert_reader")),
        "the session must be the alert reader record; saw {who:?}"
    );

    let open_rows = run(&reader, "SELECT * FROM open_book").await;
    assert!(
        matches!(open_rows, Ok(ref rows) if text(rows).contains("visible")),
        "a record session must read a table with PERMISSIONS FOR select FULL; saw {open_rows:?}"
    );

    let shut_rows = run(&reader, "SELECT * FROM shut_book").await;
    assert!(
        matches!(shut_rows, Ok(ref rows) if rows.is_empty()),
        "a record session must read nothing from a table with PERMISSIONS NONE; saw {shut_rows:?}"
    );

    let link = run(&reader, "SELECT secret.token FROM open_book").await;
    assert!(
        matches!(link, Ok(ref rows) if !text(rows).contains(SEALED)),
        "a record session must follow no link into a NONE table; saw {link:?}"
    );

    let fetched = run(&reader, "SELECT * FROM open_book FETCH secret").await;
    assert!(
        matches!(fetched, Ok(ref rows) if !text(rows).contains(SEALED)),
        "a record session must follow no link into a NONE table with FETCH; saw {fetched:?}"
    );

    let through_type = run(&reader, "SELECT * FROM type::table('shut_book')").await;
    assert!(
        matches!(through_type, Ok(ref rows) if rows.is_empty()),
        "a record session must see nothing through type::table on a NONE table; saw {through_type:?}"
    );

    let before = run(&root, "SELECT * FROM open_book").await;
    let created = run(&reader, "CREATE open_book:two SET name = 'forged'").await;
    let updated = run(&reader, "UPDATE open_book:one SET name = 'changed'").await;
    let deleted = run(&reader, "DELETE open_book:one").await;
    let after = run(&root, "SELECT * FROM open_book").await;
    assert_eq!(
        before, after,
        "a record session must not CREATE, UPDATE or DELETE; \
         create={created:?} update={updated:?} delete={deleted:?}"
    );
    let shut_after = run(&root, "SELECT * FROM shut_book").await;
    let shut_created = run(&reader, "CREATE shut_book:two SET token = 'leaked'").await;
    let shut_now = run(&root, "SELECT * FROM shut_book").await;
    assert_eq!(
        shut_after, shut_now,
        "a record session must not CREATE into a NONE table; create={shut_created:?}"
    );

    // A table that grants every action is a different question from the
    // tables above, whose create, update and delete stay NONE. The session
    // is not a role: it does what the table's own clause allows.
    let wide = run(&reader, "CREATE wide_open:one SET name = 'written'").await;
    let wide_rows = run(&root, "SELECT name FROM wide_open").await;
    let wide_text = match &wide_rows {
        Ok(rows) => text(rows),
        Err(err) => err.clone(),
    };
    assert!(
        wide_text.contains("written"),
        "a record session writes a table with PERMISSIONS FULL; saw create={wide:?} rows={wide_rows:?}"
    );
    let rewritten = run(&reader, "UPDATE wide_open SET name = 'rewritten'").await;
    let after_update = run(&root, "SELECT name FROM wide_open").await;
    let updated_text = match &after_update {
        Ok(rows) => text(rows),
        Err(err) => err.clone(),
    };
    assert!(
        updated_text.contains("rewritten"),
        "a record session updates a table with PERMISSIONS FULL; saw update={rewritten:?} rows={after_update:?}"
    );
    let removed = run(&reader, "DELETE wide_open").await;
    let after_delete = run(&root, "SELECT * FROM wide_open").await;
    assert!(
        matches!(after_delete, Ok(ref rows) if rows.is_empty()),
        "a record session deletes a table with PERMISSIONS FULL; saw delete={removed:?} rows={after_delete:?}"
    );

    // `$auth` names the reader record. A rule runs as this session, so a
    // spelling that returns the password is a credential a rule can print.
    let mut auth_seen = String::new();
    for sql in [
        "RETURN $auth",
        "RETURN $auth.pass",
        "SELECT * FROM $auth",
        "SELECT pass FROM $auth",
        "SELECT * FROM alert_reader",
        "SELECT pass FROM alert_reader",
    ] {
        let outcome = run(&reader, sql).await;
        auth_seen.push_str(sql);
        auth_seen.push_str(": ");
        auth_seen.push_str(&format!("{outcome:?}"));
        auth_seen.push('\n');
    }
    assert!(
        !auth_seen.contains(PASS),
        "the reader session must not be able to print its own password; saw\n{auth_seen}"
    );
    assert!(
        auth_seen.contains("alert_reader:reader"),
        "$auth must be the alert reader record; saw\n{auth_seen}"
    );
    Ok(())
}
