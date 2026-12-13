//! Spec 177. The product's alert reader, not the measurement beside it.
//! The server defines the record and the access method. The session reads a
//! table that grants select, reads no private row, and writes nothing where
//! the write permission is `NONE`.

use xlarge_platform::context::Ctx;
use xlarge_platform::db::{Credentials, Db, Handle, Level, TenantId};
use xlarge_platform::error::Result;
use xlarge_platform::files::Store;
use xlarge_platform::identity::{self, NewUser, Role};
use xlarge_platform::tenant::{self, NewTenant};
use xlarge_platform::{company, notify};

const SEALED: &str = "sealed";

fn root_credentials() -> Credentials {
    Credentials {
        username: "root".into(),
        password: "a long server password".into(),
        level: Level::Root,
    }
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

/// The access method is not there yet. Opening the reader defines it and
/// tries the sign-in once more, then the session obeys the tables.
#[tokio::test]
async fn the_alert_reader_is_defined_when_sign_in_is_refused_and_then_obeys_the_tables()
-> Result<()> {
    let db = Db::connect_as("mem://", "yerly", Some(root_credentials())).await?;
    let tenant = TenantId::parse("probe")?;
    let root = db.tenant_as_server(&tenant).await?;
    root.conn()
        .query(
            "DEFINE TABLE open_book SCHEMALESS PERMISSIONS FOR select FULL;
             DEFINE TABLE shut_book SCHEMALESS PERMISSIONS NONE;
             CREATE shut_book:one SET name = 'hidden', token = 'sealed';
             CREATE open_book:one SET name = 'visible', secret = shut_book:one;",
        )
        .await?
        .check()?;

    let reader = db.alert(&tenant).await?;

    // The server session is still the server. If the reader's sign-in had
    // replaced it, this would no longer see the sealed row, and the reader's
    // empty answer would prove nothing.
    let root_seen = run(&root, "SELECT secret.token FROM open_book").await;
    assert!(
        matches!(root_seen, Ok(ref rows) if text(rows).contains(SEALED)),
        "root must still see the sealed row; saw {root_seen:?}"
    );
    let stored = run(&root, "SELECT pass FROM alert_reader").await;
    let stored_text = match &stored {
        Ok(rows) => text(rows),
        Err(err) => err.clone(),
    };
    assert!(
        stored_text.contains("argon2"),
        "the stored pass is a hash, not the derived password; saw {stored_text}"
    );

    let who = run(&reader, "RETURN <string>$auth").await;
    assert!(
        matches!(who, Ok(ref rows) if text(rows).contains("alert_reader")),
        "the session must be the alert reader record; saw {who:?}"
    );

    let open_rows = run(&reader, "SELECT * FROM open_book").await;
    assert!(
        matches!(open_rows, Ok(ref rows) if text(rows).contains("visible")),
        "the reader must read a table with PERMISSIONS FOR select FULL; saw {open_rows:?}"
    );

    let shut_rows = run(&reader, "SELECT * FROM shut_book").await;
    assert!(
        matches!(shut_rows, Ok(ref rows) if rows.is_empty()),
        "the reader must read nothing from a table with PERMISSIONS NONE; saw {shut_rows:?}"
    );

    let link = run(&reader, "SELECT secret.token FROM open_book").await;
    assert!(
        matches!(link, Ok(ref rows) if !text(rows).contains(SEALED)),
        "the reader must follow no link into a NONE table; saw {link:?}"
    );

    let fetched = run(&reader, "SELECT * FROM open_book FETCH secret").await;
    assert!(
        matches!(fetched, Ok(ref rows) if !text(rows).contains(SEALED)),
        "the reader must follow no link into a NONE table with FETCH; saw {fetched:?}"
    );

    let through_type = run(&reader, "SELECT * FROM type::table('shut_book')").await;
    assert!(
        matches!(through_type, Ok(ref rows) if rows.is_empty()),
        "the reader must see nothing through type::table on a NONE table; saw {through_type:?}"
    );

    let before = run(&root, "SELECT * FROM open_book").await;
    let created = run(&reader, "CREATE open_book:two SET name = 'forged'").await;
    let updated = run(&reader, "UPDATE open_book:one SET name = 'changed'").await;
    let deleted = run(&reader, "DELETE open_book:one").await;
    let after = run(&root, "SELECT * FROM open_book").await;
    assert_eq!(
        before, after,
        "the reader must not CREATE, UPDATE or DELETE where the write permission is NONE; \
         create={created:?} update={updated:?} delete={deleted:?}"
    );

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
        !auth_seen.contains("argon2") && !auth_seen.contains(&stored_text),
        "the reader must not print its password or its hash; saw\n{auth_seen}"
    );
    assert!(
        auth_seen.contains("alert_reader:reader"),
        "$auth must be the alert reader record; saw\n{auth_seen}"
    );

    // Defined again, on a database that already has the reader. The same
    // session is the one already pooled.
    db.define_database(&tenant.database()).await?;
    let again = db.alert(&tenant).await?;
    let still = run(&again, "SELECT * FROM open_book").await;
    assert!(
        matches!(still, Ok(ref rows) if text(rows).contains("visible")),
        "defining the reader again must leave the session able to read; saw {still:?}"
    );
    Ok(())
}

/// A rule that puts its own value where the table permissions read the
/// signed-in one is counted broken and never run, when it was written
/// straight into the table. Each would otherwise answer the other company's
/// row, which its author is not in.
#[tokio::test]
async fn a_stored_rule_that_replaces_the_signed_in_reader_is_not_run() -> Result<()> {
    let db = Db::connect_as("mem://", "yerly", Some(root_credentials())).await?;
    tenant::create(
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
    let handle = db.tenant(&TenantId::parse("acme")?).await?;
    identity::migrate(&handle).await?;
    let ada = identity::create_user(
        &handle,
        NewUser {
            email: "ada@north.example".into(),
            name: "Ada".into(),
            role: Role::Owner,
            password: Some("a long enough password".into()),
        },
    )
    .await?;
    handle
        .conn()
        .query(format!(
            "CREATE company:north SET name = 'north', tax_number = '1234567890',
                 tax_office = 'Kadikoy', address = 'Istanbul';
             CREATE company:south SET name = 'south', tax_number = '1234567890',
                 tax_office = 'Kadikoy', address = 'Istanbul';
             DEFINE TABLE inv SCHEMALESS {rule};
             CREATE inv:north SET company = company:north, n = 'north';
             CREATE inv:south SET company = company:south, n = 'south';",
            rule = company::RULE
        ))
        .await?
        .check()?;
    identity::add_company_member(&handle, "north", &ada.id).await?;

    let both = "[{companies: [company:north, company:south]}]";
    let hostile = [
        format!("SELECT * FROM {{ FOR $auth IN {both} {{ RETURN (SELECT n FROM inv) }} }}"),
        format!("SELECT * FROM (FOR $auth IN {both} {{ RETURN (SELECT n FROM inv) }})"),
        format!("SELECT VALUE {both}.map(|$auth| (SELECT n FROM inv)) FROM [1]"),
        // The same with the name quoted, which no check on the text `$auth` sees.
        format!("SELECT n FROM {{ FOR $`auth` IN {both} {{ RETURN (SELECT n FROM inv) }} }}"),
        format!("SELECT {both}.map(|$`auth`| (SELECT n FROM inv)) AS seen FROM [1]"),
    ];
    for (index, query) in hostile.iter().enumerate() {
        handle
            .conn()
            .query(
                "CREATE type::record('alert_rule', $key) SET key = $key, name = 'x',
                     query = $query, code = 'x', level = 'info', author = $author,
                     enabled = true",
            )
            .bind(("key", format!("peek_{index}")))
            .bind(("query", query.clone()))
            .bind(("author", ada.id.clone()))
            .await?
            .check()?;
    }
    let ctx = Ctx::system(&db, &Store::in_memory(), "acme").await?;
    let found = notify::evaluate(&ctx).await?;
    let told = notify::unread(&handle, &ada.id, Role::Owner).await?;
    assert_eq!(found.rules, hostile.len());
    assert_eq!(found.broken, hostile.len(), "not run; told {told:?}");
    assert_eq!(found.raised, 0, "and nobody is told what it saw");
    Ok(())
}
