//! Every rule this module promises, with a test that tries to break it.
//!
//! Contract rule 2: a test that only walks the happy path proves nothing about
//! a rule, so each of these does the forbidden thing and expects the refusal.

use serde_json::json;
use xlarge_module_departments::actions;
use xlarge_module_departments::model::{Change, NewRecord};
use xlarge_platform::db::{Db, Handle, TenantId};
use xlarge_platform::error::{AppError, Result};
use xlarge_platform::page::Page;

/// A tenant with this module's schema applied. One per test, in memory.
async fn ready() -> Result<Handle> {
    let db = Db::in_memory().await?;
    workspace(&db, "acme").await
}

/// One named workspace of a database that may hold several, for the rules that
/// are about what one workspace can see of another's.
async fn workspace(db: &Db, name: &str) -> Result<Handle> {
    let handle = db.tenant(&TenantId::parse(name)?).await?;
    xlarge_module_departments::migrate(&handle).await?;
    Ok(handle)
}

fn department(code: &str, name: &str, description: Option<&str>) -> NewRecord {
    NewRecord {
        code: code.into(),
        name: name.into(),
        description: description.map(str::to_string),
    }
}

/// A change built the way a caller builds one — out of JSON — because the whole
/// of the rule about omitted fields lives in what the payload did and did not
/// mention, and a struct written by hand in Rust cannot say "absent".
fn change(payload: serde_json::Value) -> Change {
    serde_json::from_value(payload).expect("a change a client could have sent")
}

#[tokio::test]
async fn a_department_round_trips_and_its_code_is_upper_case_whatever_was_typed() -> Result<()> {
    let handle = ready().await?;
    let made = actions::create(
        &handle,
        department("qa", "Quality", Some("Release testing")),
    )
    .await?;
    assert_eq!(made.code, "QA");
    assert_eq!(made.name, "Quality");
    assert_eq!(made.description.as_deref(), Some("Release testing"));
    assert!(!made.archived, "a new department is not archived");
    assert_eq!(made.version, 1);

    let listed = actions::list(&handle, Page::default(), false).await?;
    assert_eq!(listed.rows.len(), 1);
    Ok(())
}

#[tokio::test]
async fn a_blank_name_or_a_blank_code_is_refused_by_the_database() -> Result<()> {
    let handle = ready().await?;
    let err = actions::create(&handle, department("QA", "   ", None))
        .await
        .expect_err("a department with no name is not a department");
    assert_eq!(err.code, "db.invalid_value");
    assert_eq!(err.field.as_deref(), Some("name"));

    let err = actions::create(&handle, department("  ", "Quality", None))
        .await
        .expect_err("a department with no code is not a department");
    assert_eq!(err.code, "db.invalid_value");
    assert_eq!(err.field.as_deref(), Some("code"));
    Ok(())
}

#[tokio::test]
async fn the_database_trims_names_and_bounds_names_and_descriptions() -> Result<()> {
    let handle = ready().await?;
    handle
        .conn()
        .query(
            "CREATE departments:qa SET code = 'QA', name = '  Quality  ', description = 'Release testing'",
        )
        .await
        .map_err(AppError::from)?
        .check()
        .map_err(AppError::from)?;
    assert_eq!(actions::get(&handle, "qa").await?.name, "Quality");

    let err = actions::create(&handle, department("LONG", &"N".repeat(201), None))
        .await
        .expect_err("a name past 200 characters must be refused");
    assert_eq!(err.code, "db.invalid_value");
    assert_eq!(err.field.as_deref(), Some("name"));

    let err = actions::create(
        &handle,
        department("LONG", "Quality", Some(&"D".repeat(2001))),
    )
    .await
    .expect_err("a description past 2000 characters must be refused");
    assert_eq!(err.code, "db.invalid_value");
    assert_eq!(err.field.as_deref(), Some("description"));
    Ok(())
}

#[tokio::test]
async fn the_length_limits_keep_a_department_written_before_version_three() -> Result<()> {
    let db = Db::in_memory().await?;
    let handle = db.tenant(&TenantId::parse("acme")?).await?;
    xlarge_module_departments::migrate(&handle).await?;
    handle
        .conn()
        .query(
            "DEFINE FIELD OVERWRITE name ON departments TYPE string
                 ASSERT string::len(string::trim($value)) > 0;
             DEFINE FIELD OVERWRITE description ON departments TYPE option<string>;",
        )
        .await
        .map_err(AppError::from)?
        .check()
        .map_err(AppError::from)?;
    handle
        .conn()
        .query(
            "CREATE departments:legacy SET code = 'LEGACY', name = $name, description = $description",
        )
        .bind(("name", format!("  {}  ", "N".repeat(205))))
        .bind(("description", "D".repeat(2005)))
        .await
        .map_err(AppError::from)?
        .check()
        .map_err(AppError::from)?;

    xlarge_platform::schema::carried_before(&handle, &["departments".to_string()]).await?;
    assert!(xlarge_module_departments::migrate(&handle).await?);
    let kept = actions::get(&handle, "legacy").await?;
    assert_eq!(kept.code, "LEGACY");
    assert_eq!(kept.name, "N".repeat(200));
    assert_eq!(kept.description, Some("D".repeat(2000)));
    assert_eq!(kept.version, 2);

    assert!(!xlarge_module_departments::migrate(&handle).await?);
    assert_eq!(actions::get(&handle, "legacy").await?.version, 2);
    Ok(())
}

#[tokio::test]
async fn a_department_code_is_unique_within_the_workspace() -> Result<()> {
    let db = Db::in_memory().await?;
    let acme = workspace(&db, "acme").await?;
    let made = actions::create(&acme, department("QA", "Quality", None)).await?;

    // The same code typed in another case is the same department to everybody
    // who types either, which is why the code is stored upper case rather than
    // matched case-insensitively at every call site.
    let err = actions::create(&acme, department("qa", "Quality assurance", None))
        .await
        .expect_err("a second QA must be refused");
    assert_eq!(err.code, "db.duplicate");
    assert_eq!(
        err.field.as_deref(),
        Some("code"),
        "a duplicate code is the code box, {err:?}"
    );

    // An archived code stays taken. Reissuing QA to a different department
    // would make two different things read the same on every document that
    // already names it.
    actions::archive(&acme, &made.id, made.version).await?;
    let err = actions::create(&acme, department("QA", "Quality, again", None))
        .await
        .expect_err("an archived code is still that code");
    assert_eq!(err.code, "db.duplicate");
    assert_eq!(err.field.as_deref(), Some("code"), "{err:?}");

    // "Within the workspace" is the whole of the rule: a tenant is a database,
    // so the next workspace along has its own QA and neither knows about the
    // other (ADR 0007).
    let beta = workspace(&db, "beta").await?;
    let theirs = actions::create(&beta, department("QA", "Kalite", None)).await?;
    assert_eq!(theirs.code, "QA");
    assert_eq!(
        actions::list(&beta, Page::default(), false)
            .await?
            .rows
            .len(),
        1
    );
    Ok(())
}

// invariant 557
#[tokio::test]
async fn a_department_is_archived_rather_than_deleted_and_stays_in_the_unfiltered_list()
-> Result<()> {
    let handle = ready().await?;
    let qa = actions::create(
        &handle,
        department("QA", "Quality", Some("Release testing")),
    )
    .await?;
    actions::create(&handle, department("PROD", "Production", None)).await?;

    let archived = actions::archive(&handle, &qa.id, qa.version).await?;
    assert!(archived.archived);
    assert_eq!(
        archived.version,
        qa.version + 1,
        "an archive is a write like any other"
    );

    // The row is still there, with everything it had. Last year's employee
    // records point at it and a delete would leave them pointing at nothing.
    let everything = actions::list(&handle, Page::default(), true).await?;
    assert_eq!(
        everything.rows.len(),
        2,
        "an archived department must still be in the list that asks for it"
    );
    let kept = everything
        .rows
        .iter()
        .find(|row| row.code == "QA")
        .expect("an archived department is still there");
    assert!(kept.archived);
    assert_eq!(kept.name, "Quality");
    assert_eq!(kept.description.as_deref(), Some("Release testing"));

    // And out of the ordinary list, which is the other half of the rule.
    let open = actions::list(&handle, Page::default(), false).await?;
    assert_eq!(
        open.rows.len(),
        1,
        "the ordinary list still shows the archived one"
    );
    assert_eq!(open.rows[0].code, "PROD");

    // There is no delete to reach for in the first place: not a delete that
    // refuses, an absence.
    let published: Vec<&str> = actions::definitions().iter().map(|def| def.name).collect();
    for forbidden in [
        "departments.delete",
        "departments.remove",
        "departments.destroy",
    ] {
        assert!(!published.contains(&forbidden), "{forbidden} is published");
    }

    // A department that reopens comes back, because an archive nobody can undo
    // is a delete with extra steps.
    let back = actions::restore(&handle, &qa.id, archived.version).await?;
    assert!(!back.archived);
    assert_eq!(
        actions::list(&handle, Page::default(), false)
            .await?
            .rows
            .len(),
        2
    );
    Ok(())
}

#[tokio::test]
async fn an_update_that_omits_a_field_says_so_rather_than_clearing_it() -> Result<()> {
    // The previous system wrote every column from the payload, so an update
    // that did not repeat the description erased it, and the person who lost
    // the text had no way to know (docs/invariants.md 505, refuted here).
    let handle = ready().await?;
    let made = actions::create(
        &handle,
        department("LAB", "Laboratory", Some("Water and soil")),
    )
    .await?;

    // Exactly the payload that erased a description in the old system.
    let renamed = actions::update(
        &handle,
        &made.id,
        change(json!({"version": made.version, "name": "Analysis laboratory"})),
    )
    .await?;
    assert_eq!(renamed.name, "Analysis laboratory");
    assert_eq!(
        renamed.description.as_deref(),
        Some("Water and soil"),
        "a description nobody mentioned was cleared"
    );
    assert_eq!(renamed.version, made.version + 1);

    // Naming nothing at all changes nothing at all.
    let untouched = actions::update(
        &handle,
        &made.id,
        change(json!({"version": renamed.version})),
    )
    .await?;
    assert_eq!(untouched.name, "Analysis laboratory");
    assert_eq!(untouched.description.as_deref(), Some("Water and soil"));

    // Clearing is still possible. It simply has to be said out loud, and `null`
    // is how a caller says it — the one thing a full-replace payload could not
    // tell apart from silence.
    let cleared = actions::update(
        &handle,
        &made.id,
        change(json!({"version": untouched.version, "description": null})),
    )
    .await?;
    assert_eq!(
        cleared.description, None,
        "an explicit null must clear the field"
    );
    assert_eq!(
        cleared.name, "Analysis laboratory",
        "clearing one field reached another"
    );

    // And the difference is in the payload, not in the handler: the two shapes
    // deserialize to different things before any query is built.
    let silent = change(json!({"version": 1}));
    let spoken = change(json!({"version": 1, "description": null}));
    assert!(
        silent.description.is_none(),
        "an absent field must read as absent"
    );
    assert_eq!(
        spoken.description,
        Some(None),
        "a null field must read as cleared"
    );
    Ok(())
}

#[tokio::test]
async fn an_update_that_carries_a_version_somebody_else_moved_is_refused() -> Result<()> {
    // Contract rule 5: updates carry the version they read, and there is no
    // silent overwrite.
    let handle = ready().await?;
    let made = actions::create(&handle, department("QA", "Quality", None)).await?;
    actions::update(
        &handle,
        &made.id,
        change(json!({"version": made.version, "name": "Quality assurance"})),
    )
    .await?;

    let err = actions::update(
        &handle,
        &made.id,
        change(json!({"version": made.version, "name": "Quality control"})),
    )
    .await
    .expect_err("the second writer read the row before the first one wrote");
    assert_eq!(err.code, "departments.stale");
    assert_eq!(err.field.as_deref(), Some("version"));

    let now = actions::list(&handle, Page::default(), false).await?;
    assert_eq!(
        now.rows[0].name, "Quality assurance",
        "the losing write landed anyway"
    );
    assert_eq!(now.rows[0].version, 2);
    Ok(())
}

#[tokio::test]
async fn the_version_cannot_be_left_behind() -> Result<()> {
    // The schema, not the code, refuses a write that does not move the version.
    // A future action of this module that forgot would be refused too.
    let handle = ready().await?;
    let made = actions::create(&handle, department("QA", "Quality", None)).await?;
    let refused = handle
        .conn()
        .query("UPDATE type::record('departments', $id) SET name = 'Quality assurance'")
        .bind(("id", made.id.clone()))
        .await
        .map_err(AppError::from)?
        .check();
    assert!(
        refused.is_err(),
        "a write that skips the version must be refused"
    );
    Ok(())
}

#[tokio::test]
async fn a_code_cannot_be_changed_once_it_has_been_issued() -> Result<()> {
    // A code is what documents and other modules point at, so moving it would
    // silently change what they mean. The database holds this, not the update
    // action, so a second write path cannot arrive later and miss it.
    let handle = ready().await?;
    let made = actions::create(&handle, department("QA", "Quality", None)).await?;
    let refused = handle
        .conn()
        .query("UPDATE type::record('departments', $id) SET code = 'QC', version = version + 1")
        .bind(("id", made.id.clone()))
        .await
        .map_err(AppError::from)?
        .check();
    assert!(
        refused.is_err(),
        "a code must not move once it has been issued"
    );
    Ok(())
}

// invariant 539
#[tokio::test]
async fn a_department_is_visible_only_inside_the_workspace_that_owns_it() -> Result<()> {
    // The previous system did this with row-level security over an org_id
    // column, and lost it in twenty-six places where a query forgot the filter.
    // Here a tenant is a database (ADR 0007), so there is no filter to forget —
    // and this is the test that says so for these rows.
    let db = Db::in_memory().await?;
    let acme = workspace(&db, "acme").await?;
    let beta = workspace(&db, "beta").await?;

    actions::create(&acme, department("QA", "Quality", None)).await?;
    actions::create(&acme, department("PROD", "Production", None)).await?;

    assert_eq!(
        actions::list(&acme, Page::default(), false)
            .await?
            .rows
            .len(),
        2
    );
    assert_eq!(
        actions::list(&beta, Page::default(), false)
            .await?
            .rows
            .len(),
        0,
        "another workspace can see these departments"
    );
    Ok(())
}

// invariant 540
#[tokio::test]
async fn another_workspace_cannot_change_a_department_whose_id_it_knows() -> Result<()> {
    // The read half is 539. This is the write half, which is where the previous
    // system's version leaked: knowing an id was enough to update the row.
    let db = Db::in_memory().await?;
    let acme = workspace(&db, "acme").await?;
    let beta = workspace(&db, "beta").await?;
    let qa = actions::create(&acme, department("QA", "Quality", None)).await?;

    let err = actions::update(
        &beta,
        &qa.id,
        change(json!({"version": qa.version, "name": "Not theirs to name"})),
    )
    .await
    .expect_err("another workspace must not be able to write this row");
    assert_eq!(err.code, "departments.stale");

    let err = actions::archive(&beta, &qa.id, qa.version)
        .await
        .expect_err("another workspace must not be able to archive this row");
    assert_eq!(err.code, "departments.stale");

    // Untouched where it lives, and not conjured into existence where it does
    // not: an upsert by the back door would be the same leak wearing a hat.
    let theirs = actions::list(&acme, Page::default(), false).await?;
    assert_eq!(theirs.rows.len(), 1);
    assert_eq!(theirs.rows[0].name, "Quality");
    assert_eq!(theirs.rows[0].version, 1);
    assert!(!theirs.rows[0].archived);
    assert_eq!(
        actions::list(&beta, Page::default(), false)
            .await?
            .rows
            .len(),
        0
    );
    Ok(())
}

#[tokio::test]
async fn every_screen_this_module_ships_is_drawable() -> Result<()> {
    for (name, text) in xlarge_module_departments::SURFACES {
        let def = xlarge_catalog::SurfaceDef::parse(text).expect("parses");
        assert_eq!(def.surface, name);
        def.validate().unwrap_or_else(|err| panic!("{name}: {err}"));
    }
    Ok(())
}

/// A closed department leaves the ordinary list. Reopen lives on its own
/// screen, so that list has to open another one whose query asks for closed
/// rows. Pickers keep calling `departments.list` with the flag off.
#[tokio::test]
async fn the_ordinary_list_opens_a_screen_that_asks_for_closed_departments() -> Result<()> {
    let mut screens = Vec::new();
    for (name, text) in xlarge_module_departments::SURFACES {
        let def = xlarge_catalog::SurfaceDef::parse(text).expect(name);
        def.validate().unwrap_or_else(|err| panic!("{name}: {err}"));
        screens.push(def);
    }
    let asks = screens.iter().find(|def| {
        def.query.as_ref().is_some_and(|query| {
            query.action == "departments.list"
                && query
                    .with
                    .as_ref()
                    .and_then(|with| with.get("includeArchived"))
                    .and_then(|value| value.as_bool())
                    == Some(true)
        })
    });
    let Some(closed) = asks else {
        panic!("no screen asks departments.list with includeArchived");
    };
    assert_ne!(
        closed.surface, "departments.list",
        "the ordinary list still hides a closed department"
    );
    let ordinary = screens
        .iter()
        .find(|def| def.surface == "departments.list")
        .expect("the ordinary list");
    let opens = format!("screen:{}", closed.surface);
    assert!(
        ordinary.components.iter().any(|component| {
            component
                .properties
                .get("action")
                .and_then(|value| value.as_str())
                == Some(opens.as_str())
        }),
        "the ordinary list does not open {opens}"
    );
    Ok(())
}

/// `departments.get` looks a department up by id. The sentence must say that,
/// and the module is a list of departments, not a tree.
#[test]
fn not_found_names_the_id_and_the_module_is_not_a_tree() {
    for (language, text) in [
        ("en", xlarge_module_departments::EN),
        ("tr", xlarge_module_departments::TR),
        ("de", xlarge_module_departments::DE),
    ] {
        let missing = dictionary_line(text, "departments.not_found");
        let about = dictionary_line(text, "departments.module_about");
        let missing_folded = missing.to_lowercase();
        assert!(
            !missing_folded.contains("code") && !missing_folded.contains("kod"),
            "{language} still talks about a code: {missing}"
        );
        let about_folded = about.to_lowercase();
        assert!(
            !about_folded.contains("tree")
                && !about_folded.contains("ağaç")
                && !about_folded.contains("baum"),
            "{language} still calls it a tree: {about}"
        );
    }
}

fn dictionary_line(text: &str, key: &str) -> String {
    let prefix = format!("\"{key}\"");
    text.lines()
        .find(|line| line.starts_with(&prefix))
        .unwrap_or_else(|| panic!("missing {key}"))
        .to_string()
}

#[tokio::test]
async fn a_lookup_says_whether_the_department_is_closed() -> Result<()> {
    // The comment on the lookup already leaves the closed-or-not decision to
    // the caller. The caller can make it only if the answer carries the flag,
    // and only if the module publishes that field.
    let manifest = xlarge_module_departments::manifest()?;
    assert!(
        manifest
            .publishes
            .fields
            .iter()
            .any(|field| field == "departments.archived"),
        "departments.archived is not published: {:?}",
        manifest.publishes.fields
    );
    let handle = ready().await?;
    let made = actions::create(&handle, department("QA", "Quality", None)).await?;
    let open = xlarge_module_departments::published::by_code(&handle, "QA")
        .await?
        .expect("open");
    assert!(!open.archived);
    let by_id = xlarge_module_departments::published::by_id(&handle, &made.id)
        .await?
        .expect("by id");
    assert_eq!(by_id.id, made.id);
    assert!(!by_id.archived);
    assert!(
        xlarge_module_departments::published::by_id(&handle, "missing")
            .await?
            .is_none()
    );
    actions::archive(&handle, &made.id, made.version).await?;
    let closed = xlarge_module_departments::published::by_code(&handle, "qa")
        .await?
        .expect("a closed department is still found");
    assert!(closed.archived);
    let prefixed =
        xlarge_module_departments::published::by_id(&handle, &format!("departments:{}", made.id))
            .await?
            .expect("a departments: prefix is the same id");
    assert!(prefixed.archived);
    Ok(())
}

#[tokio::test]
async fn a_department_is_found_by_its_code_whatever_case_it_was_typed_in() -> Result<()> {
    // What another module reads instead of this table (contract rule 10).
    let handle = ready().await?;
    actions::create(&handle, department("QA", "Quality", None)).await?;
    let found = xlarge_module_departments::published::by_code(&handle, " qa ")
        .await?
        .expect("found whatever case it was typed in");
    assert_eq!(found.code, "QA");
    assert_eq!(found.name, "Quality");
    assert_eq!(
        xlarge_module_departments::published::by_code(&handle, "NOPE").await?,
        None
    );
    Ok(())
}

#[tokio::test]
async fn nobody_deletes_a_department() -> Result<()> {
    // An employee's card links here with `record::exists`; a department that
    // vanished between that check and the card's commit would leave the card
    // pointing at nothing (ADR 0014, idiom 11).
    let handle = ready().await?;
    let made = actions::create(&handle, department("QA", "Quality", None)).await?;
    let err = handle
        .guarded("DELETE type::record('departments', $id)")
        .bind("id", &made.id)
        .run()
        .await
        .map(|_| ())
        .expect_err("a department deleted");
    assert_eq!(err.code, "departments.never_deleted");
    assert_eq!(
        actions::list(&handle, Page::default(), true)
            .await?
            .rows
            .len(),
        1
    );
    Ok(())
}
