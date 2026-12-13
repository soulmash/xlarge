//! The walks of making a workspace and bringing every one up to date.
#![cfg(test)]

use super::*;

/// A workspace that is gone is not touched, and not made again. Setting a
/// deleted workspace to the state it is already in returned early and then
/// opened its database — and opening one makes it, because `DEFINE USER`
/// on a database that is not there creates it. The command then failed on
/// a chain that does not exist, leaving the workspace behind it.
#[tokio::test]
async fn nothing_is_said_to_a_workspace_that_is_gone() -> Result<()> {
    let db = Db::in_memory().await?;
    let store = Store::in_memory();
    provision(&db, acme()).await?;
    tenant::delete(&db, &store, "acme").await?;

    let why = tenant_command(
        &db,
        &store,
        TenantCommand::State {
            tenant: "acme".into(),
            to: State::Deleted,
        },
    )
    .await
    .expect_err("a workspace that is gone");
    assert_eq!(why.code, "tenant.deleted");
    assert_eq!(why.field.as_deref(), Some("tenant"));

    let looked = db
        .tenant_as_server(&TenantId::parse("acme")?)
        .await?
        .conn()
        .query("INFO FOR DB")
        .await
        .and_then(|mut answer| {
            let info: Option<serde_json::Value> = answer.take(0)?;
            Ok(info)
        });
    let raised = looked.ok().flatten().map_or(0, |info| {
        info["tables"]
            .as_object()
            .map(serde_json::Map::len)
            .unwrap_or_default()
    });
    assert_eq!(raised, 0, "a deleted workspace was made again");
    Ok(())
}

/// One pass over every workspace, which is what a release does. Before
/// this, an operator with two hundred workspaces typed two hundred
/// commands, and nothing said which of them was already up to date.
#[tokio::test]
async fn one_command_brings_every_workspace_up_to_this_build() -> Result<()> {
    let db = Db::in_memory().await?;
    provision(&db, acme()).await?;
    provision(
        &db,
        NewTenant {
            key: "globex".into(),
            name: "Globex".into(),
            ..acme()
        },
    )
    .await?;

    // Both are already at this build, so a pass applies nothing.
    assert_eq!(schema_command(&db, None, true).await?, 0);

    // One of them is put back to before the schema was ever applied. The
    // pass finds it without being told which one.
    let globex = db.tenant_as_server(&TenantId::parse("globex")?).await?;
    globex
        .conn()
        .query(format!("DELETE {}", xlarge_platform::schema::VERSION_TABLE))
        .await?
        .check()?;
    let applied = schema_command(&db, None, true).await?;
    assert!(
        applied > 0,
        "the pass applied nothing to a workspace that needed it"
    );

    // A workspace that was deleted is not brought back to life. A
    // `DEFINE TABLE` on a database that is not there makes it, so a pass
    // over every workspace used to rebuild every deleted one — and a
    // deleted record can never leave that state, so nothing would ever
    // have cleaned them up.
    let gone = tenant::delete(&db, &Store::in_memory(), "globex").await?;
    assert_eq!(gone.state()?, State::Deleted);
    assert_eq!(schema_command(&db, None, true).await?, 0);
    // Nothing there: the database is gone, and asking about it says so
    // rather than making it.
    let looked = db
        .tenant_as_server(&TenantId::parse("globex")?)
        .await?
        .conn()
        .query("INFO FOR DB")
        .await
        .and_then(|mut answer| {
            let info: Option<serde_json::Value> = answer.take(0)?;
            Ok(info)
        });
    let raised = looked.ok().flatten().map_or(0, |info| {
        info["tables"]
            .as_object()
            .map(serde_json::Map::len)
            .unwrap_or_default()
    });
    assert_eq!(raised, 0, "a deleted workspace was raised from the dead");

    // Naming one workspace does that one only, and naming none is refused
    // rather than quietly meaning all of them.
    assert_eq!(schema_command(&db, Some("acme".into()), false).await?, 0);
    assert_eq!(
        schema_command(&db, None, false)
            .await
            .expect_err("neither a workspace nor --all")
            .code,
        "tenant.not_named"
    );

    // Naming the deleted one by hand does not raise it either, which is
    // the whole of the skip above: a release applied one workspace at a
    // time, or a typo in `--tenant`, used to make the database back and
    // the pass over every workspace would then skip it for ever.
    let why = schema_command(&db, Some("globex".into()), false)
        .await
        .expect_err("a workspace that is gone");
    assert_eq!(why.code, "tenant.deleted");
    assert_eq!(why.field.as_deref(), Some("tenant"));
    assert_eq!(
        tables_in(&db, "globex").await,
        0,
        "a deleted workspace was raised from the dead by being named"
    );

    // A key nobody registered is a typo, not a new workspace.
    assert_eq!(
        schema_command(&db, Some("neverexisted".into()), false)
            .await
            .expect_err("a key no registry holds")
            .code,
        "tenant.not_found"
    );
    assert_eq!(
        tables_in(&db, "neverexisted").await,
        0,
        "a key nobody registered became a database"
    );
    Ok(())
}

/// A workspace registered in a state that cannot be served is still a
/// workspace, and turning it on later is enough.
///
/// `provision` wrote the tables and then asked for a *door* into the
/// workspace to grant its modules — and a door refuses any state that is
/// not trial or active. So `tenant create --state prospect` applied all
/// nine schemas and died with `tenant.not_served`: no entitlement row, no
/// `tenant.create` entry in the chain, no owner invited, and nothing in the
/// product that would ever run the granting again. The operator did what
/// the refusal told them — set the state to active, invite an owner — and
/// every module screen answered `entitlement.not_enabled` for ever.
///
/// Provisioning is not a request, so it does not knock.
#[tokio::test]
async fn a_workspace_provisioned_before_it_is_served_works_when_it_is_turned_on() -> Result<()> {
    let db = Db::in_memory().await?;
    let prospect = NewTenant {
        state: Some(State::Prospect),
        ..acme()
    };

    let (record, applied) = provision(&db, prospect).await?;
    assert!(applied > 0, "the schemas were applied");
    assert!(
        !entitlement::live(&db, &record.key).await?.is_empty(),
        "a workspace that has not been served yet still gets what the edition gives it"
    );

    // And once it is served, its modules answer rather than refusing.
    tenant::set_state(&db, &record.key, State::Active).await?;
    let handle = xlarge_platform::context::door(&db, &record.key).await?;
    handle
        .conn()
        .query("SELECT * FROM partner")
        .await
        .map_err(AppError::from)?
        .check()
        .map_err(AppError::from)?;
    Ok(())
}

/// Every table this build defines — the platform's and every module's,
/// read from the schema files rather than listed — holds a row in one
/// workspace that the other cannot see, count or name by its id.
///
/// Generated, so a table added next phase is covered by existing. The row
/// is written past every rule (`OPTION IMPORT`), because what is under test
/// is where it is, not whether it is valid.
// invariant 148 150 151 154
#[tokio::test]
async fn no_table_this_phase_added_can_be_read_from_another_workspace() -> Result<()> {
    let db = Db::in_memory().await?;
    let (first, _) = provision(&db, acme()).await?;
    let (second, _) = provision(
        &db,
        NewTenant {
            key: "beta".into(),
            name: "Beta".into(),
            timezone: None,
            base_currency: None,
            state: None,
        },
    )
    .await?;
    let acme = db.tenant(&first.id()?).await?;
    let beta = db.tenant(&second.id()?).await?;

    let defined: std::collections::BTreeSet<String> = defined_by_this_build()
        .into_iter()
        .filter(|(kind, _)| *kind == "table")
        .map(|(_, table)| table)
        .collect();
    let info: Option<serde_json::Value> = acme
        .conn()
        .query("INFO FOR DB")
        .await
        .map_err(AppError::from)?
        .take(0)
        .map_err(AppError::from)?;
    let tables: Vec<String> = info
        .as_ref()
        .and_then(|info| info["tables"].as_object())
        .map(|tables| {
            tables
                .keys()
                .filter(|table| defined.contains(*table))
                .cloned()
                .collect()
        })
        .unwrap_or_default();
    assert!(tables.len() >= 25, "only {} tables found", tables.len());

    let count = async |handle: &xlarge_platform::db::Handle, table: &str| -> Result<i64> {
        let mut response = handle
            .conn()
            .query(format!(
                "RETURN count(SELECT id FROM {table} WHERE id = type::record('{table}', 'probe'))"
            ))
            .await
            .map_err(AppError::from)?;
        let n: Option<i64> = response.take(0).map_err(AppError::from)?;
        Ok(n.unwrap_or(0))
    };
    let mut seen = Vec::new();
    for table in &tables {
        acme.conn()
            .query(format!(
                "OPTION IMPORT; CREATE type::record('{table}', 'probe') CONTENT {{}}"
            ))
            .await
            .map_err(AppError::from)?
            .check()
            .map_err(AppError::from)?;
        assert_eq!(
            count(&acme, table).await?,
            1,
            "{table}: the probe is not there to hide"
        );
        if count(&beta, table).await? != 0 {
            seen.push(table.clone());
        }
    }
    assert!(seen.is_empty(), "another workspace sees: {seen:?}");
    Ok(())
}

/// A workspace keeps its books in a currency ISO 4217 has; one that is
/// not is refused before anything is made, and one that is is offered for
/// documents from the start (spec 013).
#[tokio::test]
async fn a_workspace_s_own_currency_is_one_iso_4217_has() -> Result<()> {
    let db = Db::in_memory().await?;
    let refused = provision(
        &db,
        NewTenant {
            base_currency: Some("XYZ".into()),
            ..acme()
        },
    )
    .await
    .expect_err("not a currency");
    assert_eq!(refused.code, "currency.unknown");
    assert_eq!(refused.field.as_deref(), Some("baseCurrency"));
    assert!(tenant::get(&db, "acme").await.is_err(), "nothing was made");

    provision(
        &db,
        NewTenant {
            base_currency: Some("EUR".into()),
            ..acme()
        },
    )
    .await?;
    let handle = db.tenant(&TenantId::parse("acme")?).await?;
    assert!(xlarge_module_currency::published::offered(&handle, "EUR", "EUR").await?);
    assert!(xlarge_module_currency::published::offered(&handle, "TRY", "EUR").await?);
    assert!(!xlarge_module_currency::published::offered(&handle, "JPY", "EUR").await?);
    Ok(())
}

#[tokio::test]
async fn provisioning_twice_leaves_one_tenant_ready_to_use() -> Result<()> {
    let db = Db::in_memory().await?;

    let (first, applied) = provision(&db, acme()).await?;
    assert_eq!(first.key, "acme");
    assert!(applied > 0, "a new tenant gets the module schemas");

    // The operator should never have to check whether this has been run.
    let (again, _) = provision(&db, acme()).await?;
    assert_eq!(again.version, first.version);
    assert_eq!(tenant::list(&db).await?.len(), 1);

    // Ready to use means the module's own table answers, not that a command
    // printed something.
    let handle = db.tenant(&again.id()?).await?;
    handle
        .conn()
        .query("SELECT * FROM partner")
        .await
        .map_err(AppError::from)?
        .check()
        .map_err(AppError::from)?;
    Ok(())
}

/// **A workspace is created as its kind** (spec 004, spec 081): created as
/// a café it has the café's modules and what they need, and none of a
/// maker's; created as a manufacturer, the other way round. Its kind is
/// remembered once, and granting again gives nothing new. A kind nobody
/// knows is refused, and a café restored from its takeout is still a café.
// invariant 16
#[tokio::test]
async fn a_workspace_is_created_as_its_kind() -> Result<()> {
    let db = Db::in_memory().await?;
    let store = Store::in_memory();
    let (cafe, _) = provision_as(
        &db,
        NewTenant {
            key: "cafe".into(),
            name: "A café".into(),
            ..acme()
        },
        Some("cafe"),
        None,
    )
    .await?;
    provision_as(&db, acme(), Some("manufacturing"), None).await?;

    let maker = entitlement::live(&db, "acme").await?;
    let granted = entitlement::live(&db, "cafe").await?;
    assert!(granted.contains("pos"), "a café was not given its till");
    assert!(
        !granted.contains("manufacturing"),
        "a café was given manufacturing"
    );
    assert!(maker.contains("manufacturing"), "a maker cannot make");
    assert!(!maker.contains("pos"), "a maker was given a café's till");
    // Every workspace's modules are both workspaces' modules.
    assert!(maker.contains("partners") && granted.contains("partners"));

    let cafe_handle = db.tenant(&cafe.id()?).await?;
    let info: Option<serde_json::Value> = cafe_handle
        .conn()
        .query("INFO FOR DB")
        .await
        .map_err(AppError::from)?
        .take(0)
        .map_err(AppError::from)?;
    assert!(
        info.as_ref()
            .and_then(|info| info["tables"].as_object())
            .is_none_or(|tables| !tables.contains_key("mfg_order")),
        "a café had a maker's tables"
    );

    // Remembered once: granting again gives the same modules and nothing
    // more.
    grant_community(&db, &cafe_handle, "cafe", Some("cafe")).await?;
    assert_eq!(entitlement::live(&db, "cafe").await?, granted);

    // A kind this build does not know is refused before anything is made.
    let unknown = provision_as(
        &db,
        NewTenant {
            key: "shop".into(),
            ..acme()
        },
        Some("bakery"),
        None,
    )
    .await;
    assert_eq!(
        unknown.err().map(|err| err.code),
        Some("tenant.no_such_vertical".to_string())
    );
    assert!(
        tenant::get(&db, "shop").await.is_err(),
        "a refused kind left a workspace behind"
    );

    // Restored from its takeout, a café is still a café: given its own
    // modules again, not every module a workspace of no kind is given.
    let takeout = tenant::export(&db, &store, "cafe").await?;
    restore(&db, &store, "cafe_back", "A café", &takeout, "cafe.xlarge").await?;
    let restored = entitlement::live(&db, "cafe_back").await?;
    assert!(restored.contains("pos"), "the restored café lost its till");
    assert!(
        !restored.contains("manufacturing"),
        "the restored café forgot its kind"
    );
    Ok(())
}

#[tokio::test]
async fn a_workspace_owner_can_be_given_a_password_from_a_file() -> Result<()> {
    let db = Db::in_memory().await?;
    let store = Store::in_memory();
    let password = "correct horse battery staple";
    let path = std::env::temp_dir().join(format!("xlarge-owner-password-{}", std::process::id()));
    std::fs::write(&path, format!("{password}\n")).expect("password file");

    tenant_command(
        &db,
        &store,
        TenantCommand::Create {
            tenant: "acme".into(),
            name: Some("Acme".into()),
            owner: Some("owner@example.com".into()),
            owner_password_file: Some(path.clone()),
            timezone: None,
            base_currency: None,
            state: None,
            vertical: None,
            country: None,
            expires_in: None,
        },
    )
    .await?;

    let record = tenant::get(&db, "acme").await?;
    let handle = db.tenant(&record.id()?).await?;
    let users = identity::list_users(&handle).await?;
    let owner = users
        .iter()
        .find(|user| user.email == "owner@example.com")
        .expect("the owner was created");
    assert!(identity::password_matches(&handle, &owner.id, password).await?);
    assert!(!identity::password_matches(&handle, &owner.id, "wrong password").await?);

    std::fs::write(&path, "a replacement that must not be used\n").expect("password file");
    tenant_command(
        &db,
        &store,
        TenantCommand::Create {
            tenant: "acme".into(),
            name: Some("Acme".into()),
            owner: Some("owner@example.com".into()),
            owner_password_file: Some(path.clone()),
            timezone: None,
            base_currency: None,
            state: None,
            vertical: None,
            country: None,
            expires_in: None,
        },
    )
    .await?;
    assert!(identity::password_matches(&handle, &owner.id, password).await?);
    assert!(
        !identity::password_matches(&handle, &owner.id, "a replacement that must not be used")
            .await?
    );
    std::fs::remove_file(path).ok();
    Ok(())
}
