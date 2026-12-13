//! Every rule this module promises, with a test that tries to break it.
//!
//! Contract rule 2: a test that only walks the happy path proves nothing about
//! a rule. Add one case per rule in `schema.surql`, and make it attempt the
//! illegal write.

use xlarge_module___KEY__::actions;
use xlarge_module___KEY__::model::{Change, NewRecord};
use xlarge_platform::db::{Db, Handle, TenantId};
use xlarge_platform::error::Result;
use xlarge_platform::page::Page;

/// A tenant with this module's schema applied. One per test, in memory.
async fn ready() -> Result<Handle> {
    let db = Db::in_memory().await?;
    let handle = db.tenant(&TenantId::parse("acme")?).await?;
    // The platform's schema first, as the server applies it: its functions
    // (`fn::fold_key`, which a searched list uses) are not this module's.
    xlarge_platform::identity::migrate(&handle).await?;
    xlarge_module___KEY__::migrate(&handle).await?;
    Ok(handle)
}

#[tokio::test]
async fn a_record_round_trips() -> Result<()> {
    let handle = ready().await?;
    let created = actions::create(&handle, NewRecord { name: "First".into() }).await?;
    assert_eq!(created.name, "First");
    assert_eq!(created.version, 1);

    assert!(!created.archived, "a new row is not archived");

    let listing = actions::list(&handle, Page::default(), false).await?;
    assert_eq!(listing.rows.len(), 1);
    Ok(())
}

#[tokio::test]
async fn an_update_that_omits_a_field_says_so_rather_than_clearing_it() -> Result<()> {
    // The previous system wrote every column from the payload, so an update
    // that did not repeat a field erased it (docs/invariants.md 505). Keep this
    // test and add a case for every field you add: a field nobody mentioned
    // must survive, and only an explicit null may clear one.
    let handle = ready().await?;
    let made = actions::create(&handle, NewRecord { name: "First".into() }).await?;

    let quiet: Change = serde_json::from_value(serde_json::json!({
        "version": made.version,
    }))
    .expect("a change");
    let kept = actions::update(&handle, &made.id, quiet).await?;
    assert_eq!(kept.name, "First", "a field nobody mentioned must survive");
    assert_eq!(kept.version, 2, "a write moves the version on");
    Ok(())
}

#[tokio::test]
async fn an_update_that_carries_a_version_somebody_else_moved_is_refused() -> Result<()> {
    let handle = ready().await?;
    let made = actions::create(&handle, NewRecord { name: "First".into() }).await?;
    let change = |version| Change {
        version,
        name: Some("Second".into()),
    };
    actions::update(&handle, &made.id, change(made.version)).await?;

    let err = actions::update(&handle, &made.id, change(made.version))
        .await
        .expect_err("a stale write must be refused");
    assert_eq!(err.code, "__KEY__.stale");
    assert_eq!(err.field.as_deref(), Some("version"));
    Ok(())
}

#[tokio::test]
async fn a_record_is_archived_rather_than_deleted_and_can_come_back() -> Result<()> {
    // There is no delete action at all — not one that refuses, an absence.
    // Anything another module or a printed document could point at outlives the
    // day somebody stops using it.
    let handle = ready().await?;
    let made = actions::create(&handle, NewRecord { name: "First".into() }).await?;

    let away = actions::archive(&handle, &made.id, made.version).await?;
    assert!(away.archived);
    assert_eq!(
        actions::list(&handle, Page::default(), false).await?.rows.len(),
        0,
        "an archived row is out of the ordinary list"
    );
    assert_eq!(
        actions::list(&handle, Page::default(), true).await?.rows.len(),
        1,
        "and still in the list that asks for it"
    );

    let published: Vec<&str> = actions::definitions().iter().map(|def| def.name).collect();
    for forbidden in ["__KEY__.delete", "__KEY__.remove", "__KEY__.destroy"] {
        assert!(!published.contains(&forbidden), "{forbidden} is published");
    }

    let back = actions::restore(&handle, &made.id, away.version).await?;
    assert!(!back.archived, "an archive nobody can undo is a delete");
    Ok(())
}

#[tokio::test]
async fn a_blank_name_is_refused_by_the_database() -> Result<()> {
    let handle = ready().await?;
    let err = actions::create(&handle, NewRecord { name: "   ".into() }).await.expect_err("refused");
    assert_eq!(err.code, "db.invalid_value");
    assert_eq!(err.field.as_deref(), Some("name"));
    Ok(())
}

#[tokio::test]
async fn the_version_cannot_be_left_behind() -> Result<()> {
    // The schema, not the code, refuses a write that does not move the version.
    let handle = ready().await?;
    let created = actions::create(&handle, NewRecord { name: "First".into() }).await?;
    let refused = handle
        .conn()
        .query("UPDATE type::record('__KEY__', $id) SET name = 'Second'")
        .bind(("id", created.id.clone()))
        .await
        .map_err(xlarge_platform::AppError::from)?
        .check();
    assert!(refused.is_err(), "a write that skips the version must be refused");
    Ok(())
}

#[tokio::test]
async fn every_screen_this_module_ships_is_drawable() -> Result<()> {
    for (name, text) in xlarge_module___KEY__::SURFACES {
        let def = xlarge_catalog::SurfaceDef::parse(text).expect("parses");
        assert_eq!(def.surface, name);
        def.validate().unwrap_or_else(|err| panic!("{name}: {err}"));
    }
    Ok(())
}
