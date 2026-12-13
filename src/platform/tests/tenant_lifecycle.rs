//! A tenant's life, from registration to removal, with the illegal moves
//! attempted rather than assumed impossible.

use xlarge_platform::db::Db;
use xlarge_platform::error::Result;
use xlarge_platform::files::{self, NewAttachment, Retention, Store};
use xlarge_platform::identity::{self, NewUser, Role};
use xlarge_platform::tenant::{self, NewTenant, State};

fn acme() -> NewTenant {
    NewTenant {
        key: "acme".into(),
        name: "Acme Kimya".into(),
        timezone: None,
        base_currency: None,
        state: None,
    }
}

#[tokio::test]
async fn creating_a_tenant_twice_is_the_same_as_creating_it_once() -> Result<()> {
    let db = Db::in_memory().await?;

    let first = tenant::create(&db, acme()).await?;
    assert_eq!(first.key, "acme");
    assert_eq!(first.state, "active");
    // The defaults from ADR 0007, on the record rather than in someone's head.
    assert_eq!(first.timezone, "Europe/Istanbul");
    assert_eq!(first.base_currency, "TRY");

    // An operator should never have to check whether this has been run before.
    let again = tenant::create(&db, acme()).await?;
    assert_eq!(again.version, first.version, "a second run changes nothing");
    assert_eq!(
        tenant::list(&db).await?.len(),
        1,
        "and does not register a second tenant"
    );
    Ok(())
}

#[tokio::test]
async fn a_new_tenants_database_is_ready_to_use() -> Result<()> {
    let db = Db::in_memory().await?;
    let created = tenant::create(&db, acme()).await?;

    // The database exists and answers, which is the whole point of the call.
    let handle = db.tenant(&created.id()?).await?;
    handle
        .conn()
        .query("DEFINE TABLE partner SCHEMALESS; CREATE partner SET name = 'Someone'")
        .await?
        .check()?;
    let rows: Vec<serde_json::Value> = handle
        .conn()
        .query("SELECT * FROM partner")
        .await?
        .take(0)?;
    assert_eq!(rows.len(), 1);
    Ok(())
}

#[tokio::test]
async fn a_key_cannot_be_taken_twice_under_a_different_name() -> Result<()> {
    let db = Db::in_memory().await?;
    tenant::create(&db, acme()).await?;

    // Same key, different name: this is not a second tenant, and the registry
    // must not quietly rename the first one either.
    let other = NewTenant {
        name: "Someone Else".into(),
        ..acme()
    };
    let found = tenant::create(&db, other).await?;
    assert_eq!(
        found.name, "Acme Kimya",
        "an existing tenant is returned, not overwritten"
    );
    Ok(())
}

/// A takeout is put back under a name that is free. `create` is idempotent on
/// purpose, and a restore that leaned on it handed back the workspace that was
/// already there and replayed somebody else's rows — their owner's account
/// included — into it while it was being used.
#[tokio::test]
async fn a_takeout_is_never_replayed_into_a_workspace_that_exists() -> Result<()> {
    let db = Db::in_memory().await?;
    let store = Store::in_memory();

    // The workspace somebody is working in.
    let live = tenant::create(&db, acme()).await?;
    let theirs = db.tenant(&live.id()?).await?;
    theirs
        .conn()
        .query("DEFINE TABLE partner SCHEMALESS; CREATE partner SET name = 'Acme only'")
        .await?
        .check()?;

    // Somebody else's, taken out whole.
    let other = tenant::create(
        &db,
        NewTenant {
            key: "globex".into(),
            name: "Globex".into(),
            timezone: None,
            base_currency: None,
            state: None,
        },
    )
    .await?;
    let handle = db.tenant(&other.id()?).await?;
    handle
        .conn()
        .query("DEFINE TABLE partner SCHEMALESS; CREATE partner SET name = 'Globex secret'")
        .await?
        .check()?;
    let takeout = tenant::export(&db, &store, "globex").await?;

    // The operator means a new key and types the live one.
    let err = tenant::import(&db, &store, "acme", "Acme", &takeout)
        .await
        .expect_err("a key that is taken is refused");
    assert_eq!(err.code, "tenant.exists");
    assert_eq!(err.field.as_deref(), Some("tenant"));

    // Nothing of the one reached the other.
    let rows: Vec<serde_json::Value> = theirs
        .conn()
        .query("SELECT name FROM partner")
        .await?
        .take(0)?;
    assert_eq!(rows.len(), 1, "another workspace's rows landed in this one");
    assert_eq!(rows[0]["name"], "Acme only");

    // And the live record was not touched on the way past.
    let after = tenant::get(&db, "acme").await?;
    assert_eq!(after.name, "Acme Kimya");
    assert_eq!(after.state, "active");
    assert_eq!(after.version, live.version);
    Ok(())
}

/// A restore the operator asked for deletes the workspace and puts a takeout
/// back under the same key. The deleted record keeps the key from everybody
/// else, and from a plain import: only that restore lands on it, and never on
/// a workspace that is alive.
#[tokio::test]
async fn only_a_restore_that_says_so_lands_on_a_deleted_key() -> Result<()> {
    let db = Db::in_memory().await?;
    let store = Store::in_memory();
    let live = tenant::create(&db, acme()).await?;
    let handle = db.tenant(&live.id()?).await?;
    identity::migrate(&handle).await?;
    handle
        .conn()
        .query("DEFINE TABLE partner SCHEMALESS; CREATE partner SET name = 'Kept'")
        .await?
        .check()?;
    let takeout = tenant::export(&db, &store, "acme").await?;
    let open = || Ok(std::io::Cursor::new(takeout.as_bytes()));
    let over = tenant::Landing {
        key: "acme",
        name: "Acme Kimya",
        over_deleted: true,
    };

    let err = tenant::import_onto(&db, &store, over, open)
        .await
        .expect_err("a workspace that is alive is never landed on");
    assert_eq!(err.code, "tenant.exists");

    drop(handle);
    let gone = tenant::delete(&db, &store, "acme").await?;
    assert_eq!(gone.state()?, State::Deleted);
    let err = tenant::import(&db, &store, "acme", "Acme", &takeout)
        .await
        .expect_err("a plain import does not take a deleted key");
    assert_eq!(err.code, "tenant.exists");

    let back = tenant::import_onto(&db, &store, over, open).await?;
    assert_eq!(back.state()?, State::Suspended, "its caller activates it");
    assert!(back.version > gone.version, "the record goes on counting");
    let rows: Vec<serde_json::Value> = db
        .tenant(&back.id()?)
        .await?
        .conn()
        .query("SELECT name FROM partner")
        .await?
        .take(0)?;
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0]["name"], "Kept");
    Ok(())
}

#[tokio::test]
async fn the_lifecycle_refuses_a_move_it_does_not_allow() -> Result<()> {
    let db = Db::in_memory().await?;
    tenant::create(&db, acme()).await?;

    // Allowed: active can be suspended and brought back.
    let suspended = tenant::set_state(&db, "acme", State::Suspended).await?;
    assert_eq!(suspended.state, "suspended");
    assert!(
        !suspended.state()?.serves_requests(),
        "a suspended tenant is not served"
    );
    let back = tenant::set_state(&db, "acme", State::Active).await?;
    assert!(back.state()?.serves_requests());

    // Not allowed: nothing comes back from deleted.
    tenant::set_state(&db, "acme", State::Exported).await?;
    tenant::set_state(&db, "acme", State::Deleted).await?;
    let err = tenant::set_state(&db, "acme", State::Active)
        .await
        .expect_err("must refuse");
    assert_eq!(err.code, "tenant.illegal_transition");
    assert_eq!(err.field.as_deref(), Some("state"));
    Ok(())
}

#[tokio::test]
async fn an_exported_tenant_can_be_replayed_into_a_new_one() -> Result<()> {
    let db = Db::in_memory().await?;
    let store = Store::in_memory();
    let created = tenant::create(&db, acme()).await?;

    let handle = db.tenant(&created.id()?).await?;
    handle
        .conn()
        .query("DEFINE TABLE partner SCHEMALESS; CREATE partner SET name = 'Globex'")
        .await?
        .check()?;

    // A file, so the takeout has bytes as well as rows to carry.
    xlarge_platform::identity::migrate(&handle).await?;
    files::attach(
        &handle,
        &store,
        &created.id()?,
        "somebody",
        NewAttachment {
            name: "report.pdf",
            content_type: "application/pdf",
            bytes: b"the signed report".to_vec(),
            about: Some("partner:one".into()),
            retention: Retention::Ordinary,
        },
    )
    .await?;

    // An export nobody can read back is not a takeout.
    let dump = tenant::export(&db, &store, "acme").await?;
    assert!(dump.contains("Globex"));

    let restored = tenant::import(&db, &store, "acme_copy", "Acme Kimya (copy)", &dump).await?;
    let handle = db.tenant(&restored.id()?).await?;
    let rows: Vec<serde_json::Value> = handle
        .conn()
        .query("SELECT name FROM partner")
        .await?
        .take(0)?;
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0]["name"], "Globex");

    // And the file came with it, under the new tenant's own name rather than
    // sharing a byte with the workspace it was copied from.
    let attachments = files::list(&handle).await?;
    assert_eq!(
        attachments.len(),
        1,
        "a takeout without the files is not a takeout"
    );
    assert!(
        attachments[0].key.starts_with("tenants/acme_copy/"),
        "{}",
        attachments[0].key
    );
    let (_, bytes) = files::read(&handle, &store, &attachments[0].id).await?;
    assert_eq!(bytes, b"the signed report");
    Ok(())
}

#[tokio::test]
async fn an_invited_operator_is_still_an_operator_in_a_restored_workspace() -> Result<()> {
    let db = Db::in_memory().await?;
    let store = Store::in_memory();
    let created = tenant::create(&db, acme()).await?;
    let handle = db.tenant(&created.id()?).await?;
    identity::migrate(&handle).await?;

    // The 2026-10-31 fifty-workspace run refused seven invited people per
    // workspace `partners.write` because their role was `staff`. The role is
    // given at the invitation; the takeout must carry it into each copy.
    let invited = identity::create_user(
        &handle,
        NewUser {
            name: "Invited Operator".into(),
            email: "person4@example.com".into(),
            role: Role::Operator,
            password: None,
        },
    )
    .await?;
    assert_eq!(invited.role()?, Role::Operator);

    let dump = tenant::export(&db, &store, "acme").await?;
    let restored = tenant::import(&db, &store, "acme_copy", "Acme Kimya (copy)", &dump).await?;
    let handle = db.tenant(&restored.id()?).await?;
    let copied = identity::get_user(&handle, "person4@example.com").await?;
    assert_eq!(
        copied.role()?,
        Role::Operator,
        "a copy must keep the role the invitation gave"
    );
    Ok(())
}

#[tokio::test]
async fn deleting_a_tenant_takes_its_data_and_keeps_its_name() -> Result<()> {
    let db = Db::in_memory().await?;
    let store = Store::in_memory();
    let created = tenant::create(&db, acme()).await?;
    let handle = db.tenant(&created.id()?).await?;
    handle
        .conn()
        .query("DEFINE TABLE partner SCHEMALESS; CREATE partner SET name = 'Globex'")
        .await?
        .check()?;

    // Something of theirs in the store, so that "deleted" can be checked rather
    // than assumed.
    xlarge_platform::identity::migrate(&handle).await?;
    files::attach(
        &handle,
        &store,
        &created.id()?,
        "somebody",
        NewAttachment {
            name: "report.pdf",
            content_type: "application/pdf",
            bytes: b"theirs".to_vec(),
            about: None,
            retention: Retention::Ordinary,
        },
    )
    .await?;
    assert_eq!(
        store.keys(&files::prefix_of(&created.id()?)).await?.len(),
        1
    );

    tenant::set_state(&db, "acme", State::Exported).await?;
    let held = db.pooled().await;
    let deleted = tenant::delete(&db, &store, "acme").await?;
    assert_eq!(deleted.state, "deleted");
    // And the server lets go of its connection to it: a demo sweeping
    // sandboxes all day kept every one open (the phase-3 audit).
    assert_eq!(
        db.pooled().await,
        held - 1,
        "the removed database is still held"
    );
    assert!(
        store
            .keys(&files::prefix_of(&created.id()?))
            .await?
            .is_empty(),
        "the bytes went with the database"
    );

    // The data is gone.
    let gone = handle.conn().query("SELECT * FROM partner").await?.check();
    assert!(gone.is_err(), "nothing of the tenant's data may survive");

    // The record stays, so the key cannot be handed to someone else and the
    // date it happened has an answer.
    let record = tenant::get(&db, "acme").await?;
    assert_eq!(record.state, "deleted");

    // And creating it again does not quietly bring back an empty database under
    // a record nobody can ever reopen.
    let err = tenant::create(&db, acme())
        .await
        .expect_err("the name stays taken");
    assert_eq!(err.code, "tenant.deleted");
    let gone = handle.conn().query("SELECT * FROM partner").await?.check();
    assert!(gone.is_err(), "no database came back");
    Ok(())
}

#[tokio::test]
async fn a_tenant_key_that_could_become_a_database_name_is_refused() -> Result<()> {
    let db = Db::in_memory().await?;
    for bad in ["Acme", "acme-1", "acme kimya", "", "../etc"] {
        let input = NewTenant {
            key: bad.into(),
            ..acme()
        };
        let err = tenant::create(&db, input)
            .await
            .expect_err("must refuse {bad}");
        assert_eq!(err.code, "tenant.invalid_id", "refused for {bad}");
    }
    Ok(())
}

/// A takeout, and so the nightly backup, carries no count of callers and no
/// key of a write: they hold a digest of somebody's address or of a caller,
/// and mean nothing in a restored workspace. The tables stay defined.
#[tokio::test]
async fn a_takeout_carries_no_count_of_callers() -> Result<()> {
    let db = Db::in_memory().await?;
    tenant::create(&db, acme()).await?;
    let handle = db
        .tenant(&xlarge_platform::db::TenantId::parse("acme")?)
        .await?;
    xlarge_platform::identity::migrate(&handle).await?;
    let now = chrono::Utc::now();
    xlarge_platform::door::turned_away(&handle, "203.0.113.7", now).await?;
    xlarge_platform::door::called(&handle, "public:203.0.113.7", 600, now).await?;
    // The key the door's pseudonyms are made with, which beside the
    // pseudonyms would undo them (a security audit, 2026-10-11).
    xlarge_platform::identity::pseudonym(&handle, "stranger@example.com").await?;
    handle
        .conn()
        .query("CREATE retry_key:k SET action = 'partners.create', at = time::now(), done = true")
        .await
        .map_err(xlarge_platform::error::AppError::from)?
        .check()
        .map_err(xlarge_platform::error::AppError::from)?;

    let takeout = tenant::export(&db, &Store::in_memory(), "acme").await?;
    let platform = include_str!("../schema/tenant.surql");
    for table in xlarge_platform::door::KEPT_OUT {
        assert!(
            !takeout.contains(&format!("{table}:")),
            "{table} carries rows"
        );
        // A table the platform always defines stays defined. A module's
        // sealed row (spec 175) is defined only where that module was
        // granted, and then its definition travels and its rows do not.
        if platform.contains(&format!("DEFINE TABLE OVERWRITE {table} ")) {
            assert!(
                takeout.contains(&format!("DEFINE TABLE {table}")),
                "{table} stays defined"
            );
        }
    }
    Ok(())
}
