//! An account carries permissions added on top of the role, and one delegation
//! on a manager (spec 149). A session and an API key read both with the role
//! at the next request. The table refuses a spelling the decision does not
//! allow. A role change off manager clears the delegation and writes the lapse.

use xlarge_platform::actions;
use xlarge_platform::apikeys::{self, NewKey};
use xlarge_platform::approval;
use xlarge_platform::clock::Clock;
use xlarge_platform::context::Ctx;
use xlarge_platform::db::{Db, Handle, TenantId};
use xlarge_platform::error::{AppError, Result};
use xlarge_platform::files::Store;
use xlarge_platform::identity::{self, NewUser, Role};
use xlarge_platform::permission;
use xlarge_platform::registry::Registry;
use xlarge_platform::tenant::{self, NewTenant};

const PASSWORD: &str = "a long enough password";

async fn ready() -> Result<(Db, Handle)> {
    let db = Db::in_memory().await?;
    tenant::create(
        &db,
        NewTenant {
            key: "workspace".into(),
            name: "Workspace".into(),
            timezone: None,
            base_currency: None,
            state: None,
        },
    )
    .await?;
    let handle = db.tenant(&TenantId::parse("workspace")?).await?;
    identity::migrate(&handle).await?;
    for (email, role) in [
        ("owner@example.com", Role::Owner),
        ("manager@example.com", Role::Manager),
        ("staff@example.com", Role::Staff),
        ("second@example.com", Role::Manager),
    ] {
        identity::create_user(
            &handle,
            NewUser {
                email: email.into(),
                name: email.into(),
                role,
                password: Some(PASSWORD.into()),
            },
        )
        .await?;
    }
    Ok((db, handle))
}

async fn user_id(handle: &Handle, email: &str) -> Result<String> {
    Ok(identity::get_user(handle, email).await?.id)
}

async fn session(db: &Db, handle: &Handle, email: &str) -> Result<String> {
    let grant = identity::sign_in(handle, email, PASSWORD).await?;
    let _ = Ctx::open(db, &Store::in_memory(), "workspace", &grant.token).await?;
    Ok(grant.token)
}

/// A write straight to the account, the way a caller who skips the action would.
async fn write(handle: &Handle, sql: &str, id: &str) -> Result<()> {
    handle
        .conn()
        .query(sql)
        .bind(("id", id.to_string()))
        .await
        .map_err(AppError::from)?
        .check()
        .map_err(AppError::from)?;
    Ok(())
}

fn refused(result: Result<()>) -> AppError {
    match result {
        Ok(()) => panic!("the table kept a value the decision does not allow"),
        Err(err) => err,
    }
}

#[tokio::test]
async fn an_added_permission_is_read_with_the_role_at_the_next_request() -> Result<()> {
    let (db, handle) = ready().await?;
    let manager = user_id(&handle, "manager@example.com").await?;
    let token = session(&db, &handle, "manager@example.com").await?;

    write(
        &handle,
        "UPDATE type::record('app_user', $id) SET added = ['partners.publish']",
        &manager,
    )
    .await?;

    let again = identity::authenticate(&handle, &token).await?;
    assert_eq!(again.role, Role::Manager);
    assert_eq!(
        again.added.as_deref(),
        Some(["partners.publish".to_string()].as_slice())
    );
    assert!(again.delegation.is_none());

    let ctx = Ctx::system(&db, &Store::in_memory(), "workspace").await?;
    let made = apikeys::add(
        &ctx,
        NewKey {
            name: "export".into(),
            person: "manager@example.com".into(),
            expires_on: None,
        },
    )
    .await?;
    let by_key = identity::authenticate(&handle, &made.secret).await?;
    assert_eq!(by_key.added, again.added);
    assert!(by_key.delegation.is_none());

    // A machine, a guest, a portal session, a script and a scheduled read
    // carry none, even when the account they are drawn for holds a list.
    assert!(ctx.principal().added.is_none());
    assert!(identity::Principal::system().added.is_none());
    assert!(identity::Principal::stranger().added.is_none());
    assert!(identity::Principal::script("one", vec![]).added.is_none());
    assert!(identity::Principal::guest("pass", "record").added.is_none());
    let scheduled = ctx.as_scheduled_by(&manager).await?;
    assert!(scheduled.principal().added.is_none());
    assert_eq!(scheduled.principal().role, Role::Manager);
    let (portal, _) = identity::open_portal_session(&handle, "one-subject").await?;
    let portal = identity::authenticate(&handle, &portal).await?;
    assert!(portal.added.is_none());
    assert!(portal.portal.is_some());

    let before = identity::get_user(&handle, "manager@example.com").await?;
    for spelling in [
        "platform.admin",
        "partners.guest",
        "partners.portal",
        "partners.public",
        "identity.admin",
        "tenant.admin",
        "entitlement.admin",
    ] {
        let err = refused(
            write(
                &handle,
                &format!("UPDATE type::record('app_user', $id) SET added = ['{spelling}']"),
                &manager,
            )
            .await,
        );
        let wanted = if spelling.starts_with("platform.") {
            "identity.grant_not_platform"
        } else {
            "identity.grant_above_owner"
        };
        assert_eq!(err.code, wanted, "{spelling}");
    }
    let still = identity::get_user(&handle, "manager@example.com").await?;
    assert_eq!(still.added, before.added);

    // A role change does not rewrite the list.
    identity::set_role(&handle, "manager@example.com", Role::Operator).await?;
    let after = identity::get_user(&handle, "manager@example.com").await?;
    assert_eq!(after.added, before.added);
    Ok(())
}

#[tokio::test]
async fn a_delegation_is_read_with_the_role_at_the_next_request() -> Result<()> {
    let (db, handle) = ready().await?;
    let owner = user_id(&handle, "owner@example.com").await?;
    let manager = user_id(&handle, "manager@example.com").await?;
    let staff = user_id(&handle, "staff@example.com").await?;
    let token = session(&db, &handle, "manager@example.com").await?;

    handle
        .conn()
        .query(
            "UPDATE type::record('app_user', $id) SET added = ['partners.publish'],
                 delegation = { owner: $owner, until: time::now() + 2d }",
        )
        .bind(("id", manager.clone()))
        .bind(("owner", owner.clone()))
        .await
        .map_err(AppError::from)?
        .check()
        .map_err(AppError::from)?;

    let again = identity::authenticate(&handle, &token).await?;
    let held = again
        .delegation
        .as_ref()
        .expect("the delegation is on the next request");
    assert_eq!(held.owner, owner);
    assert!(held.until.is_some());
    assert_eq!(
        again.added.as_deref(),
        Some(["partners.publish".to_string()].as_slice())
    );

    let ctx = Ctx::system(&db, &Store::in_memory(), "workspace").await?;
    let made = apikeys::add(
        &ctx,
        NewKey {
            name: "export".into(),
            person: "manager@example.com".into(),
            expires_on: None,
        },
    )
    .await?;
    let by_key = identity::authenticate(&handle, &made.secret).await?;
    assert_eq!(by_key.delegation, again.delegation);

    assert!(ctx.principal().delegation.is_none());
    assert!(identity::Principal::system().delegation.is_none());
    assert!(identity::Principal::stranger().delegation.is_none());
    assert!(
        identity::Principal::script("one", vec![])
            .delegation
            .is_none()
    );
    assert!(
        identity::Principal::guest("pass", "record")
            .delegation
            .is_none()
    );
    assert!(
        ctx.as_scheduled_by(&manager)
            .await?
            .principal()
            .delegation
            .is_none()
    );
    let (portal, _) = identity::open_portal_session(&handle, "one-subject").await?;
    assert!(
        identity::authenticate(&handle, &portal)
            .await?
            .delegation
            .is_none()
    );

    // With no end it still holds, and that is what the next request reads.
    handle
        .conn()
        .query(
            "UPDATE type::record('app_user', $id) SET delegation = { owner: $owner, until: NONE }",
        )
        .bind(("id", manager.clone()))
        .bind(("owner", owner.clone()))
        .await
        .map_err(AppError::from)?
        .check()
        .map_err(AppError::from)?;
    let open = identity::authenticate(&handle, &token).await?;
    let held = open.delegation.expect("a delegation with no end");
    assert_eq!(held.owner, owner);
    assert!(held.until.is_none());

    let err = refused(
        write(
            &handle,
            "UPDATE type::record('app_user', $id) SET delegation = { owner: 'nobody', until: NONE }",
            &staff,
        )
        .await,
    );
    assert_eq!(err.code, "identity.delegation_not_a_manager");
    assert!(
        identity::get_user(&handle, "staff@example.com")
            .await?
            .delegation
            .is_none()
    );

    let err = refused(
        handle
            .conn()
            .query(
                "UPDATE type::record('app_user', $id) SET
                     delegation = { owner: $id, until: NONE }",
            )
            .bind(("id", manager.clone()))
            .await
            .map_err(AppError::from)?
            .check()
            .map_err(AppError::from)
            .map(|_| ()),
    );
    assert_eq!(err.code, "identity.grant_not_your_own");

    let err = refused(
        handle
            .conn()
            .query(
                "UPDATE type::record('app_user', $id) SET
                     delegation = { owner: $owner, until: NONE }",
            )
            .bind(("id", manager.clone()))
            .bind(("owner", staff.clone()))
            .await
            .map_err(AppError::from)?
            .check()
            .map_err(AppError::from)
            .map(|_| ()),
    );
    assert_eq!(err.code, "identity.delegation_not_an_owner");

    let err = refused(
        handle
            .conn()
            .query(
                "UPDATE type::record('app_user', $id) SET
                     delegation = { owner: $owner, until: 'tomorrow' }",
            )
            .bind(("id", manager.clone()))
            .bind(("owner", owner.clone()))
            .await
            .map_err(AppError::from)?
            .check()
            .map_err(AppError::from)
            .map(|_| ()),
    );
    assert!(
        err.code == "db.invalid_value" || err.code == "db.unexpected",
        "an end that is not a moment: {err:?}"
    );

    let still = identity::get_user(&handle, "manager@example.com").await?;
    assert_eq!(
        still.delegation.as_ref().map(|held| held.owner.as_str()),
        Some(owner.as_str())
    );
    assert!(
        still
            .delegation
            .as_ref()
            .is_some_and(|held| held.until.is_none())
    );
    assert_eq!(
        still.added.as_deref(),
        Some(["partners.publish".to_string()].as_slice())
    );

    let mut registry = Registry::new();
    registry.add(actions::definitions())?;
    let owner_ctx = Ctx::open(
        &db,
        &Store::in_memory(),
        "workspace",
        &session(&db, &handle, "owner@example.com").await?,
    )
    .await?;
    registry
        .call(
            &owner_ctx,
            "identity.set_role",
            serde_json::json!({ "email": "manager@example.com", "role": "operator" }),
        )
        .await?;

    let changed = identity::get_user(&handle, "manager@example.com").await?;
    assert_eq!(changed.role, "operator");
    assert!(changed.delegation.is_none());
    assert_eq!(changed.added, still.added);

    let mut response = handle
        .conn()
        .query(
            "SELECT actor, actor_email, subject_kind, subject_id, before, after
             FROM audit WHERE action = 'identity.delegation_lapsed'",
        )
        .await
        .map_err(AppError::from)?;
    let lapses: Vec<serde_json::Value> = response.take(0).map_err(AppError::from)?;
    assert_eq!(lapses.len(), 1, "{lapses:?}");
    assert_eq!(lapses[0]["actor"], owner);
    assert_eq!(lapses[0]["actor_email"], "");
    assert_eq!(lapses[0]["subject_kind"], "app_user");
    assert_eq!(lapses[0]["subject_id"], manager);
    assert_eq!(lapses[0]["before"]["owner"], owner);
    assert!(lapses[0]["after"].is_null());
    assert!(xlarge_platform::audit::verify(&handle).await?.is_whole());

    // The same clear, when a second person approves the role change.
    let second = user_id(&handle, "second@example.com").await?;
    handle
        .conn()
        .query(
            "UPDATE type::record('app_user', $id) SET delegation = { owner: $owner, until: NONE }",
        )
        .bind(("id", second.clone()))
        .bind(("owner", owner.clone()))
        .await
        .map_err(AppError::from)?
        .check()
        .map_err(AppError::from)?;
    let mut response = handle
        .conn()
        .query(
            "CREATE approval_request SET
                 subject = 'identity.role_change',
                 about = $about,
                 requested_by = type::record('app_user', $asker),
                 action = 'identity.set_role',
                 input = { email: 'second@example.com', role: 'operator' }
             RETURN record::id(id) AS id",
        )
        .bind(("about", second.clone()))
        .bind(("asker", staff.clone()))
        .await
        .map_err(AppError::from)?;
    let requests: Vec<serde_json::Value> = response.take(0).map_err(AppError::from)?;
    let request = requests[0]["id"].as_str().expect("a request").to_string();
    let mut response = handle
        .conn()
        .query(
            "CREATE approval_step SET
                 request = type::record('approval_request', $request),
                 position = 0,
                 needs_role = 'owner'
             RETURN record::id(id) AS id",
        )
        .bind(("request", request))
        .await
        .map_err(AppError::from)?;
    let steps: Vec<serde_json::Value> = response.take(0).map_err(AppError::from)?;
    let step = steps[0]["id"].as_str().expect("a step").to_string();
    approval::decide(&owner_ctx, &actions::sensitive_effects(), &step, "approved").await?;
    let second = identity::get_user(&handle, "second@example.com").await?;
    assert_eq!(second.role, "operator");
    assert!(second.delegation.is_none());
    let mut response = handle
        .conn()
        .query("SELECT actor, subject_id FROM audit WHERE action = 'identity.delegation_lapsed'")
        .await
        .map_err(AppError::from)?;
    let lapses: Vec<serde_json::Value> = response.take(0).map_err(AppError::from)?;
    assert_eq!(lapses.len(), 2, "{lapses:?}");
    assert!(
        lapses
            .iter()
            .any(|row| row["subject_id"] == second.id && row["actor"] == owner)
    );
    assert!(xlarge_platform::audit::verify(&handle).await?.is_whole());
    Ok(())
}

/// A delegation reaches what an owner reaches, so it cannot outlive the
/// owner who gave it. Demoting that owner ends the delegation and says so.
#[tokio::test]
async fn a_delegation_ends_when_the_owner_who_gave_it_is_demoted() -> Result<()> {
    let (db, handle) = ready().await?;
    identity::create_user(
        &handle,
        NewUser {
            email: "second-owner@example.com".into(),
            name: "Second owner".into(),
            role: Role::Owner,
            password: Some(PASSWORD.into()),
        },
    )
    .await?;
    let registry = registry()?;
    let owner = open_as(&db, &handle, "owner@example.com").await?;
    let second = open_as(&db, &handle, "second-owner@example.com").await?;
    let owner_id = user_id(&handle, "owner@example.com").await?;
    let manager = user_id(&handle, "manager@example.com").await?;

    registry
        .call(
            &owner,
            "identity.delegate",
            serde_json::json!({ "id": manager }),
        )
        .await?;
    let held = open_as(&db, &handle, "manager@example.com").await?;
    assert!(held.principal().delegation.is_some());
    assert!(permission::allows_for(held.principal(), "platform.admin"));

    registry
        .call(
            &second,
            "identity.set_role",
            serde_json::json!({ "email": "owner@example.com", "role": "operator" }),
        )
        .await?;

    let after = identity::get_user(&handle, "manager@example.com").await?;
    assert!(after.delegation.is_none(), "{after:?}");
    let again = open_as(&db, &handle, "manager@example.com").await?;
    assert!(again.principal().delegation.is_none());
    assert!(!permission::allows_for(again.principal(), "platform.admin"));
    let lapses = chain(&handle, "identity.delegation_lapsed").await?;
    assert_eq!(lapses.len(), 1, "{lapses:?}");
    no_address(&lapses[0]);
    assert_eq!(lapses[0]["actor"], second.principal().user);
    assert_eq!(lapses[0]["subject_id"], manager);
    assert_eq!(lapses[0]["before"]["owner"], owner_id);
    assert!(lapses[0]["after"].is_null());
    assert!(xlarge_platform::audit::verify(&handle).await?.is_whole());
    Ok(())
}

/// Closing the owner's account ends the delegations that named them too.
#[tokio::test]
async fn a_delegation_ends_when_the_owner_who_gave_it_is_disabled() -> Result<()> {
    let (db, handle) = ready().await?;
    identity::create_user(
        &handle,
        NewUser {
            email: "second-owner@example.com".into(),
            name: "Second owner".into(),
            role: Role::Owner,
            password: Some(PASSWORD.into()),
        },
    )
    .await?;
    let registry = registry()?;
    let owner = open_as(&db, &handle, "owner@example.com").await?;
    let second = open_as(&db, &handle, "second-owner@example.com").await?;
    let owner_id = user_id(&handle, "owner@example.com").await?;
    let manager = user_id(&handle, "manager@example.com").await?;

    registry
        .call(
            &owner,
            "identity.delegate",
            serde_json::json!({ "id": manager }),
        )
        .await?;
    registry
        .call(
            &second,
            "identity.disable",
            serde_json::json!({ "email": "owner@example.com" }),
        )
        .await?;

    let after = identity::get_user(&handle, "manager@example.com").await?;
    assert!(after.delegation.is_none(), "{after:?}");
    let lapses = chain(&handle, "identity.delegation_lapsed").await?;
    assert_eq!(lapses.len(), 1, "{lapses:?}");
    no_address(&lapses[0]);
    assert_eq!(lapses[0]["subject_id"], manager);
    assert_eq!(lapses[0]["before"]["owner"], owner_id);
    assert!(lapses[0]["after"].is_null());
    assert!(xlarge_platform::audit::verify(&handle).await?.is_whole());
    Ok(())
}

/// Deleting one's own account ends the delegations one gave, as closing it and
/// demoting it do: a manager kept a deleted owner's
/// authority.
#[tokio::test]
async fn a_delegation_ends_when_the_owner_who_gave_it_deletes_their_account() -> Result<()> {
    let (db, handle) = ready().await?;
    // A second owner, so the first one is not the last and may leave.
    identity::create_user(
        &handle,
        NewUser {
            email: "second-owner@example.com".into(),
            name: "Second owner".into(),
            role: Role::Owner,
            password: Some(PASSWORD.into()),
        },
    )
    .await?;
    let registry = registry()?;
    let owner = open_as(&db, &handle, "owner@example.com").await?;
    let owner_id = user_id(&handle, "owner@example.com").await?;
    let manager = user_id(&handle, "manager@example.com").await?;

    registry
        .call(
            &owner,
            "identity.delegate",
            serde_json::json!({ "id": manager }),
        )
        .await?;
    let held = open_as(&db, &handle, "manager@example.com").await?;
    assert!(held.principal().delegation.is_some());

    registry
        .call(&owner, "auth.delete_account", serde_json::json!({}))
        .await?;

    let after = identity::get_user(&handle, "manager@example.com").await?;
    assert!(after.delegation.is_none(), "{after:?}");
    let again = open_as(&db, &handle, "manager@example.com").await?;
    assert!(again.principal().delegation.is_none());
    assert!(!permission::allows_for(again.principal(), "platform.admin"));
    let lapses = chain(&handle, "identity.delegation_lapsed").await?;
    assert_eq!(lapses.len(), 1, "{lapses:?}");
    no_address(&lapses[0]);
    assert_eq!(lapses[0]["subject_id"], manager);
    assert_eq!(lapses[0]["before"]["owner"], owner_id);
    assert!(lapses[0]["after"].is_null());
    assert!(xlarge_platform::audit::verify(&handle).await?.is_whole());

    Ok(())
}

fn registry() -> Result<Registry> {
    let mut registry = Registry::new();
    registry.add(actions::definitions())?;
    registry.about(actions::SUBJECTS)?;
    Ok(registry)
}

fn a_page(name: &'static str) -> xlarge_platform::registry::ActionDef {
    xlarge_platform::registry::ActionDef {
        name,
        permission: name,
        kind: xlarge_platform::registry::ActionKind::Read,
        confirm: false,
        script_safe: false,
        summary: "A page the role matrix gives only to the owner",
        personal: &[],
        handler: |_ctx, _input| Box::pin(async { Ok(serde_json::json!({ "ok": true })) }),
    }
}

async fn open_as(db: &Db, handle: &Handle, email: &str) -> Result<Ctx> {
    let token = session(db, handle, email).await?;
    Ctx::open(db, &Store::in_memory(), "workspace", &token).await
}

fn refusal(result: Result<serde_json::Value>) -> AppError {
    match result {
        Ok(value) => panic!("expected a refusal, got {value}"),
        Err(err) => err,
    }
}

async fn chain(handle: &Handle, action: &str) -> Result<Vec<serde_json::Value>> {
    let mut response = handle
        .conn()
        .query(
            "SELECT actor, actor_email, acting_for, subject_kind, subject_id, before, after, input
             FROM audit WHERE action = $action ORDER BY seq",
        )
        .bind(("action", action.to_string()))
        .await
        .map_err(AppError::from)?;
    response.take(0).map_err(AppError::from)
}

fn no_address(row: &serde_json::Value) {
    assert_eq!(row["actor_email"], "");
    assert!(
        !row.to_string().contains('@'),
        "an address is in the entry: {row}"
    );
}

/// A lapse at the end: the actor is the machine, the subject is the manager,
/// and `acting_for` is the owner. Before is the delegation and after is none.
fn lapse_names(row: &serde_json::Value, owner: &str, manager: &str) {
    no_address(row);
    assert_eq!(row["actor"], "system", "{row}");
    assert_eq!(row["acting_for"], owner, "{row}");
    assert_eq!(row["subject_kind"], "app_user");
    assert_eq!(row["subject_id"], manager);
    assert_eq!(row["before"]["owner"], owner);
    assert!(row["before"]["until"].is_string(), "{row}");
    assert!(row["after"].is_null(), "{row}");
    assert!(row["input"].is_null(), "{row}");
}

async fn owner_step(handle: &Handle) -> Result<String> {
    let staff = user_id(handle, "staff@example.com").await?;
    let mut response = handle
        .conn()
        .query(
            "CREATE approval_request SET
                 subject = 'identity.role_change',
                 about = $about,
                 requested_by = type::record('app_user', $asker),
                 action = 'identity.set_role',
                 input = { email: 'staff@example.com', role: 'operator' }
             RETURN record::id(id) AS id",
        )
        .bind(("about", staff.clone()))
        .bind(("asker", staff))
        .await
        .map_err(AppError::from)?;
    let requests: Vec<serde_json::Value> = response.take(0).map_err(AppError::from)?;
    let request = requests[0]["id"].as_str().expect("a request").to_string();
    let mut response = handle
        .conn()
        .query(
            "CREATE approval_step SET
                 request = type::record('approval_request', $request),
                 position = 0,
                 needs_role = 'owner'
             RETURN record::id(id) AS id",
        )
        .bind(("request", request))
        .await
        .map_err(AppError::from)?;
    let steps: Vec<serde_json::Value> = response.take(0).map_err(AppError::from)?;
    Ok(steps[0]["id"].as_str().expect("a step").to_string())
}

async fn delegated(db: &Db, handle: &Handle) -> Result<Ctx> {
    let registry = registry()?;
    let owner = open_as(db, handle, "owner@example.com").await?;
    let manager = user_id(handle, "manager@example.com").await?;
    registry
        .call(
            &owner,
            "identity.delegate",
            serde_json::json!({ "id": manager }),
        )
        .await?;
    let manager = open_as(db, handle, "manager@example.com").await?;
    assert!(manager.principal().delegation.is_some());
    Ok(manager)
}

#[tokio::test]
async fn only_the_owner_gives_and_takes_and_not_their_own() -> Result<()> {
    let (db, handle) = ready().await?;
    let registry = registry()?;
    let owner = open_as(&db, &handle, "owner@example.com").await?;
    let manager = open_as(&db, &handle, "manager@example.com").await?;
    let staff = open_as(&db, &handle, "staff@example.com").await?;
    let staff_id = user_id(&handle, "staff@example.com").await?;
    let owner_id = user_id(&handle, "owner@example.com").await?;
    let body = serde_json::json!({ "id": staff_id, "permission": "identity.read" });

    for (ctx, action) in [
        (&manager, "identity.give"),
        (&manager, "identity.take"),
        (&staff, "identity.give"),
        (&staff, "identity.take"),
    ] {
        let err = refusal(registry.call(ctx, action, body.clone()).await);
        assert_eq!(err.code, "action.not_allowed", "{action}");
    }

    // The registry did not stop them: the handler's own refusal.
    let err = refusal(actions::give(staff.clone(), body.clone()).await);
    assert_eq!(err.code, "identity.only_the_owner_grants");
    let err = refusal(actions::take(staff, body).await);
    assert_eq!(err.code, "identity.only_the_owner_grants");

    let own = serde_json::json!({ "id": owner_id, "permission": "identity.read" });
    let err = refusal(registry.call(&owner, "identity.give", own.clone()).await);
    assert_eq!(err.code, "identity.grant_not_your_own");
    let err = refusal(registry.call(&owner, "identity.take", own).await);
    assert_eq!(err.code, "identity.grant_not_your_own");

    identity::create_user(
        &handle,
        NewUser {
            email: "other@example.com".into(),
            name: "other@example.com".into(),
            role: Role::Owner,
            password: Some(PASSWORD.into()),
        },
    )
    .await?;
    let other = user_id(&handle, "other@example.com").await?;
    let err = refusal(
        registry
            .call(
                &owner,
                "identity.give",
                serde_json::json!({ "id": other, "permission": "identity.read" }),
            )
            .await,
    );
    assert_eq!(err.code, "identity.grant_above_owner");

    let still = identity::get_user(&handle, "staff@example.com").await?;
    assert!(still.added.is_none());
    let rows = chain(&handle, "identity.give").await?;
    assert!(rows.is_empty(), "a refusal writes nothing");
    Ok(())
}

#[tokio::test]
async fn only_an_owner_gives_and_takes_a_delegation() -> Result<()> {
    let (db, handle) = ready().await?;
    let registry = registry()?;
    let owner = open_as(&db, &handle, "owner@example.com").await?;
    let manager_ctx = open_as(&db, &handle, "manager@example.com").await?;
    let staff_ctx = open_as(&db, &handle, "staff@example.com").await?;
    let manager = user_id(&handle, "manager@example.com").await?;
    let staff = user_id(&handle, "staff@example.com").await?;
    let owner_id = user_id(&handle, "owner@example.com").await?;

    for action in ["identity.delegate", "identity.recall"] {
        let err = refusal(
            registry
                .call(&manager_ctx, action, serde_json::json!({ "id": manager }))
                .await,
        );
        assert_eq!(err.code, "action.not_allowed", "{action}");
    }
    let err =
        refusal(actions::delegate(staff_ctx.clone(), serde_json::json!({ "id": manager })).await);
    assert_eq!(err.code, "identity.only_the_owner_grants");
    let err = refusal(actions::recall(staff_ctx, serde_json::json!({ "id": manager })).await);
    assert_eq!(err.code, "identity.only_the_owner_grants");

    let err = refusal(
        registry
            .call(
                &owner,
                "identity.delegate",
                serde_json::json!({ "id": owner_id }),
            )
            .await,
    );
    assert_eq!(err.code, "identity.grant_not_your_own");

    let err = refusal(
        registry
            .call(
                &owner,
                "identity.delegate",
                serde_json::json!({ "id": staff }),
            )
            .await,
    );
    assert_eq!(err.code, "identity.delegation_not_a_manager");

    let past = owner.now() - chrono::Duration::hours(1);
    let err = refusal(
        registry
            .call(
                &owner,
                "identity.delegate",
                serde_json::json!({ "id": manager, "until": past }),
            )
            .await,
    );
    assert_eq!(err.code, "identity.delegation_not_ahead");
    let yesterday = owner
        .today()
        .date
        .pred_opt()
        .expect("yesterday")
        .format("%Y-%m-%d")
        .to_string();
    let err = refusal(
        registry
            .call(
                &owner,
                "identity.delegate",
                serde_json::json!({ "id": manager, "date": yesterday }),
            )
            .await,
    );
    assert_eq!(err.code, "identity.delegation_not_ahead");
    let err = refusal(
        registry
            .call(
                &owner,
                "identity.delegate",
                serde_json::json!({
                    "id": manager,
                    "date": "2026-12-01",
                    "until": "2026-12-01T12:00:00Z"
                }),
            )
            .await,
    );
    assert_eq!(err.code, "action.bad_input");
    let err = refusal(
        registry
            .call(
                &owner,
                "identity.recall",
                serde_json::json!({ "id": manager }),
            )
            .await,
    );
    assert_eq!(err.code, "identity.delegation_absent");

    let today = owner.today().date.format("%Y-%m-%d").to_string();
    let end = xlarge_platform::LocalDay {
        date: owner.today().date,
        timezone: owner.timezone().to_string(),
    }
    .ends_at();
    registry
        .call(
            &owner,
            "identity.delegate",
            serde_json::json!({ "id": manager, "date": today }),
        )
        .await?;
    let held = identity::get_user(&handle, "manager@example.com").await?;
    let delegation = held.delegation.expect("a delegation until the day's end");
    assert_eq!(delegation.owner, owner_id);
    assert_eq!(delegation.until, Some(end));
    let staff = identity::get_user(&handle, "staff@example.com").await?;
    assert!(staff.delegation.is_none());
    Ok(())
}

#[tokio::test]
async fn a_grant_above_the_owner_or_of_the_platform_is_refused() -> Result<()> {
    let (db, handle) = ready().await?;
    let registry = registry()?;
    let owner = open_as(&db, &handle, "owner@example.com").await?;
    let staff = user_id(&handle, "staff@example.com").await?;
    let manager = user_id(&handle, "manager@example.com").await?;

    for (permission, code) in [
        ("work.guest", "identity.grant_above_owner"),
        ("work.portal", "identity.grant_above_owner"),
        ("work.public", "identity.grant_above_owner"),
        ("identity.admin", "identity.grant_above_owner"),
        ("tenant.admin", "identity.grant_above_owner"),
        ("entitlement.admin", "identity.grant_above_owner"),
        ("platform.admin", "identity.grant_not_platform"),
        ("not.a.thing", "identity.no_such_permission"),
        ("auth.own", "identity.grant_already_the_role"),
    ] {
        let err = refusal(
            registry
                .call(
                    &owner,
                    "identity.give",
                    serde_json::json!({ "id": staff, "permission": permission }),
                )
                .await,
        );
        assert_eq!(err.code, code, "{permission}");
    }
    let err = refusal(
        registry
            .call(
                &owner,
                "identity.give",
                serde_json::json!({ "id": manager, "permission": "identity.read" }),
            )
            .await,
    );
    assert_eq!(err.code, "identity.grant_already_the_role");

    registry
        .call(
            &owner,
            "identity.give",
            serde_json::json!({ "id": staff, "permission": "identity.read" }),
        )
        .await?;
    let err = refusal(
        registry
            .call(
                &owner,
                "identity.give",
                serde_json::json!({ "id": staff, "permission": "identity.read" }),
            )
            .await,
    );
    assert_eq!(err.code, "identity.grant_already");
    let err = refusal(
        registry
            .call(
                &owner,
                "identity.take",
                serde_json::json!({ "id": staff, "permission": "branding.write" }),
            )
            .await,
    );
    assert_eq!(err.code, "identity.grant_absent");

    let held = identity::get_user(&handle, "staff@example.com").await?;
    assert_eq!(
        held.added.as_deref(),
        Some(["identity.read".to_string()].as_slice())
    );
    let rows = chain(&handle, "identity.give").await?;
    assert_eq!(rows.len(), 1, "a repeat writes nothing: {rows:?}");
    Ok(())
}

#[tokio::test]
async fn giving_and_taking_name_the_account_by_id_on_the_chain() -> Result<()> {
    let (db, handle) = ready().await?;
    let registry = registry()?;
    let owner = open_as(&db, &handle, "owner@example.com").await?;
    let owner_id = user_id(&handle, "owner@example.com").await?;
    let staff = user_id(&handle, "staff@example.com").await?;

    registry
        .call(
            &owner,
            "identity.give",
            serde_json::json!({ "id": staff, "permission": "identity.read" }),
        )
        .await?;
    registry
        .call(
            &owner,
            "identity.take",
            serde_json::json!({ "id": staff, "permission": "identity.read" }),
        )
        .await?;

    let gives = chain(&handle, "identity.give").await?;
    assert_eq!(gives.len(), 1, "{gives:?}");
    no_address(&gives[0]);
    assert_eq!(gives[0]["actor"], owner_id);
    assert!(gives[0]["acting_for"].is_null());
    assert_eq!(gives[0]["subject_kind"], "app_user");
    assert_eq!(gives[0]["subject_id"], staff);
    assert_eq!(gives[0]["before"]["added"], serde_json::json!([]));
    assert_eq!(
        gives[0]["after"]["added"],
        serde_json::json!(["identity.read"])
    );

    let takes = chain(&handle, "identity.take").await?;
    assert_eq!(takes.len(), 1, "{takes:?}");
    no_address(&takes[0]);
    assert_eq!(takes[0]["actor"], owner_id);
    assert!(takes[0]["acting_for"].is_null());
    assert_eq!(takes[0]["subject_kind"], "app_user");
    assert_eq!(takes[0]["subject_id"], staff);
    assert_eq!(
        takes[0]["before"]["added"],
        serde_json::json!(["identity.read"])
    );
    assert_eq!(takes[0]["after"]["added"], serde_json::json!([]));
    assert!(xlarge_platform::audit::verify(&handle).await?.is_whole());
    Ok(())
}

#[tokio::test]
async fn giving_taking_and_lapsing_a_delegation_name_both_accounts() -> Result<()> {
    let (db, handle) = ready().await?;
    let registry = registry()?;
    let owner = open_as(&db, &handle, "owner@example.com").await?;
    let owner_id = user_id(&handle, "owner@example.com").await?;
    let manager = user_id(&handle, "manager@example.com").await?;
    let ahead = owner.now() + chrono::Duration::days(2);

    registry
        .call(
            &owner,
            "identity.delegate",
            serde_json::json!({ "id": manager }),
        )
        .await?;
    registry
        .call(
            &owner,
            "identity.delegate",
            serde_json::json!({ "id": manager, "until": ahead }),
        )
        .await?;
    registry
        .call(
            &owner,
            "identity.recall",
            serde_json::json!({ "id": manager }),
        )
        .await?;
    registry
        .call(
            &owner,
            "identity.delegate",
            serde_json::json!({ "id": manager }),
        )
        .await?;
    registry
        .call(
            &owner,
            "identity.set_role",
            serde_json::json!({ "email": "manager@example.com", "role": "operator" }),
        )
        .await?;

    let gives = chain(&handle, "identity.delegate").await?;
    assert_eq!(gives.len(), 3, "{gives:?}");
    for row in &gives {
        no_address(row);
        assert_eq!(row["actor"], owner_id);
        assert!(row["acting_for"].is_null());
        assert_eq!(row["subject_kind"], "app_user");
        assert_eq!(row["subject_id"], manager);
        assert_eq!(row["after"]["owner"], owner_id);
    }
    assert!(gives[0]["before"].is_null());
    assert!(gives[0]["after"]["until"].is_null());
    assert_eq!(gives[1]["before"]["owner"], owner_id);
    assert!(gives[1]["after"]["until"].is_string());
    assert!(gives[2]["before"].is_null(), "{:?}", gives[2]["before"]);

    let recalls = chain(&handle, "identity.recall").await?;
    assert_eq!(recalls.len(), 1, "{recalls:?}");
    no_address(&recalls[0]);
    assert_eq!(recalls[0]["actor"], owner_id);
    assert_eq!(recalls[0]["subject_id"], manager);
    assert_eq!(recalls[0]["before"]["owner"], owner_id);
    assert!(recalls[0]["after"].is_null());
    assert!(recalls[0]["acting_for"].is_null());

    let lapses = chain(&handle, "identity.delegation_lapsed").await?;
    assert_eq!(lapses.len(), 1, "{lapses:?}");
    no_address(&lapses[0]);
    assert_eq!(lapses[0]["actor"], owner_id);
    assert!(lapses[0]["acting_for"].is_null());
    assert_eq!(lapses[0]["subject_kind"], "app_user");
    assert_eq!(lapses[0]["subject_id"], manager);
    assert_eq!(lapses[0]["before"]["owner"], owner_id);
    assert!(lapses[0]["after"].is_null());
    assert!(xlarge_platform::audit::verify(&handle).await?.is_whole());
    Ok(())
}

#[tokio::test]
async fn an_act_under_a_delegation_names_the_manager_and_the_owner() -> Result<()> {
    let (db, handle) = ready().await?;
    let registry = registry()?;
    let owner_id = user_id(&handle, "owner@example.com").await?;
    let manager_id = user_id(&handle, "manager@example.com").await?;
    let manager = delegated(&db, &handle).await?;

    registry
        .call(
            &manager,
            "identity.revoke",
            serde_json::json!({ "email": "staff@example.com" }),
        )
        .await?;

    let rows = chain(&handle, "identity.revoke").await?;
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert_eq!(rows[0]["actor"], manager_id);
    assert_eq!(rows[0]["actor_email"], "");
    assert_eq!(rows[0]["acting_for"], owner_id);
    assert!(xlarge_platform::audit::verify(&handle).await?.is_whole());
    Ok(())
}

#[tokio::test]
async fn two_gives_at_once_both_remain() -> Result<()> {
    let (db, handle) = ready().await?;
    let mut registry = Registry::new();
    registry.add(actions::definitions())?;
    registry.add([a_page("work.archive"), a_page("work.publish")])?;
    registry.about(actions::SUBJECTS)?;
    let owner = open_as(&db, &handle, "owner@example.com").await?;
    let manager = user_id(&handle, "manager@example.com").await?;

    registry
        .call(
            &owner,
            "identity.give",
            serde_json::json!({ "id": manager, "permission": "work.publish" }),
        )
        .await?;
    registry
        .call(
            &owner,
            "identity.give",
            serde_json::json!({ "id": manager, "permission": "work.archive" }),
        )
        .await?;
    registry
        .call(
            &owner,
            "identity.delegate",
            serde_json::json!({ "id": manager }),
        )
        .await?;

    let held = identity::get_user(&handle, "manager@example.com").await?;
    assert_eq!(
        held.added.as_deref(),
        Some(["work.archive".to_string(), "work.publish".to_string()].as_slice())
    );
    assert!(held.delegation.is_some());
    let same = refusal(
        registry
            .call(
                &owner,
                "identity.give",
                serde_json::json!({ "id": manager, "permission": "work.publish" }),
            )
            .await,
    );
    assert_eq!(same.code, "identity.grant_already");
    let rows = chain(&handle, "identity.give").await?;
    assert_eq!(
        rows.len(),
        2,
        "two gives of the same permission leave one: {rows:?}"
    );
    Ok(())
}

#[tokio::test]
async fn an_added_permission_does_not_raise_the_role_a_step_asks_for() -> Result<()> {
    let (db, handle) = ready().await?;
    let manager = user_id(&handle, "manager@example.com").await?;
    write(
        &handle,
        "UPDATE type::record('app_user', $id) SET added = ['identity.read']",
        &manager,
    )
    .await?;
    let step = owner_step(&handle).await?;
    let manager = open_as(&db, &handle, "manager@example.com").await?;
    assert_eq!(
        manager.principal().added.as_deref(),
        Some(["identity.read".to_string()].as_slice())
    );
    let err = approval::decide(&manager, &actions::sensitive_effects(), &step, "approved")
        .await
        .expect_err("an added permission does not meet an owner's step");
    assert_eq!(err.code, "approvals.not_senior_enough");
    Ok(())
}

#[tokio::test]
async fn a_delegation_does_not_raise_the_role_a_step_asks_for() -> Result<()> {
    let (db, handle) = ready().await?;
    let step = owner_step(&handle).await?;
    let manager = delegated(&db, &handle).await?;
    let err = approval::decide(&manager, &actions::sensitive_effects(), &step, "approved")
        .await
        .expect_err("a delegation does not meet an owner's step");
    assert_eq!(err.code, "approvals.not_senior_enough");
    Ok(())
}

#[tokio::test]
async fn a_delegation_cannot_close_the_owners_account() -> Result<()> {
    let (db, handle) = ready().await?;
    let registry = registry()?;
    let manager = delegated(&db, &handle).await?;
    identity::create_user(
        &handle,
        NewUser {
            email: "other@example.com".into(),
            name: "other@example.com".into(),
            role: Role::Owner,
            password: Some(PASSWORD.into()),
        },
    )
    .await?;
    let err = refusal(
        registry
            .call(
                &manager,
                "identity.disable",
                serde_json::json!({ "email": "owner@example.com" }),
            )
            .await,
    );
    assert_eq!(err.code, "identity.delegation_spares_the_owner");
    let err = refusal(
        registry
            .call(
                &manager,
                "identity.disable",
                serde_json::json!({ "email": "other@example.com" }),
            )
            .await,
    );
    assert_eq!(err.code, "action.not_allowed");
    assert_eq!(
        identity::get_user(&handle, "owner@example.com")
            .await?
            .state,
        "active"
    );
    assert_eq!(
        identity::get_user(&handle, "other@example.com")
            .await?
            .state,
        "active"
    );
    Ok(())
}

#[tokio::test]
async fn a_delegation_cannot_change_the_owners_role() -> Result<()> {
    let (db, handle) = ready().await?;
    let registry = registry()?;
    let manager = delegated(&db, &handle).await?;
    let err = refusal(
        registry
            .call(
                &manager,
                "identity.set_role",
                serde_json::json!({ "email": "owner@example.com", "role": "operator" }),
            )
            .await,
    );
    assert_eq!(err.code, "identity.delegation_spares_the_owner");
    assert_eq!(
        identity::get_user(&handle, "owner@example.com").await?.role,
        "owner"
    );
    Ok(())
}

#[tokio::test]
async fn a_delegation_cannot_reset_the_owners_password() -> Result<()> {
    let (db, handle) = ready().await?;
    let registry = registry()?;
    let manager = delegated(&db, &handle).await?;
    let err = refusal(
        registry
            .call(
                &manager,
                "identity.set_password",
                serde_json::json!({
                    "email": "owner@example.com",
                    "password": "another long password"
                }),
            )
            .await,
    );
    assert_eq!(err.code, "identity.delegation_spares_the_owner");
    identity::sign_in(&handle, "owner@example.com", PASSWORD).await?;
    Ok(())
}

#[tokio::test]
async fn a_delegation_cannot_reset_the_owners_authenticator() -> Result<()> {
    let (db, handle) = ready().await?;
    let registry = registry()?;
    let manager = delegated(&db, &handle).await?;
    let owner = user_id(&handle, "owner@example.com").await?;
    let err = refusal(
        registry
            .call(
                &manager,
                "identity.second_step_reset",
                serde_json::json!({ "id": owner }),
            )
            .await,
    );
    assert_eq!(err.code, "identity.delegation_spares_the_owner");
    assert_eq!(
        identity::get_user(&handle, "owner@example.com").await?.role,
        "owner"
    );
    Ok(())
}

#[tokio::test]
async fn a_delegation_cannot_grant_to_anyone_including_itself() -> Result<()> {
    let (db, handle) = ready().await?;
    let registry = registry()?;
    let manager = delegated(&db, &handle).await?;
    let manager_id = user_id(&handle, "manager@example.com").await?;
    let staff = user_id(&handle, "staff@example.com").await?;
    let second = user_id(&handle, "second@example.com").await?;
    let before = identity::get_user(&handle, "manager@example.com").await?;

    for (action, body) in [
        (
            "identity.give",
            serde_json::json!({ "id": staff, "permission": "identity.read" }),
        ),
        (
            "identity.take",
            serde_json::json!({ "id": staff, "permission": "identity.read" }),
        ),
        (
            "identity.give",
            serde_json::json!({ "id": manager_id, "permission": "work.publish" }),
        ),
        ("identity.delegate", serde_json::json!({ "id": second })),
        ("identity.recall", serde_json::json!({ "id": manager_id })),
        ("identity.delegate", serde_json::json!({ "id": manager_id })),
    ] {
        let err = refusal(registry.call(&manager, action, body).await);
        assert_eq!(err.code, "identity.delegation_cannot_grant", "{action}");
    }

    let held = identity::get_user(&handle, "manager@example.com").await?;
    assert_eq!(held.delegation, before.delegation);
    assert_eq!(held.added, before.added);
    let staff = identity::get_user(&handle, "staff@example.com").await?;
    assert!(staff.added.is_none());
    let second = identity::get_user(&handle, "second@example.com").await?;
    assert!(second.delegation.is_none());
    Ok(())
}

#[tokio::test]
async fn a_delegation_cannot_be_extended_or_changed_by_its_holder() -> Result<()> {
    let (db, handle) = ready().await?;
    let registry = registry()?;
    let manager = delegated(&db, &handle).await?;
    let manager_id = user_id(&handle, "manager@example.com").await?;
    let owner_id = user_id(&handle, "owner@example.com").await?;
    let ahead = manager.now() + chrono::Duration::days(3);
    let err = refusal(
        registry
            .call(
                &manager,
                "identity.delegate",
                serde_json::json!({ "id": manager_id, "until": ahead }),
            )
            .await,
    );
    assert_eq!(err.code, "identity.delegation_cannot_grant");
    let held = identity::get_user(&handle, "manager@example.com").await?;
    let delegation = held.delegation.expect("the delegation is unchanged");
    assert_eq!(delegation.owner, owner_id);
    assert!(delegation.until.is_none());
    Ok(())
}

/// A delegation with an end lapses when that end is reached, with no recall.
/// The next read refuses what the delegation had allowed, and the lapse is the
/// one audit entry. The same clear happens on an API key and on a takeout.
#[tokio::test]
async fn a_delegation_lapses_when_its_end_is_reached() -> Result<()> {
    let (db, handle) = ready().await?;
    db.set_clock(Clock::fixed("2026-10-26T09:00:00Z").expect("an instant"));
    let registry = registry()?;
    let owner = open_as(&db, &handle, "owner@example.com").await?;
    let owner_id = user_id(&handle, "owner@example.com").await?;
    let manager_id = user_id(&handle, "manager@example.com").await?;
    let second_id = user_id(&handle, "second@example.com").await?;
    assert!(
        !permission::allows(Role::Manager, "platform.admin"),
        "the role alone does not allow what the delegation will"
    );

    let end = owner.now() + chrono::Duration::hours(1);
    registry
        .call(
            &owner,
            "identity.delegate",
            serde_json::json!({ "id": manager_id, "until": end }),
        )
        .await?;
    registry
        .call(
            &owner,
            "identity.delegate",
            serde_json::json!({ "id": second_id }),
        )
        .await?;
    let manager_token = session(&db, &handle, "manager@example.com").await?;
    let second_token = session(&db, &handle, "second@example.com").await?;

    let holding = identity::authenticate(&handle, &manager_token).await?;
    assert_eq!(
        holding.delegation.as_ref().map(|held| held.owner.as_str()),
        Some(owner_id.as_str())
    );
    assert!(permission::allows_for(&holding, "platform.admin"));
    // A takeout before the end leaves the delegation where it is.
    tenant::export(&db, &Store::in_memory(), "workspace").await?;
    let still_there = identity::get_user(&handle, "manager@example.com").await?;
    let end = still_there
        .delegation
        .expect("a takeout before the end leaves it")
        .until
        .expect("this one has an end");
    assert!(
        chain(&handle, "identity.delegation_lapsed")
            .await?
            .is_empty()
    );

    db.set_clock(Clock::Fixed(end - chrono::Duration::seconds(1)));
    let almost = identity::authenticate(&handle, &manager_token).await?;
    assert!(almost.delegation.is_some());
    assert!(permission::allows_for(&almost, "platform.admin"));
    assert!(
        chain(&handle, "identity.delegation_lapsed")
            .await?
            .is_empty()
    );

    db.set_clock(Clock::Fixed(end));
    let lapsed = identity::authenticate(&handle, &manager_token).await?;
    assert!(lapsed.delegation.is_none());
    assert_eq!(lapsed.role, Role::Manager);
    assert!(!permission::allows_for(&lapsed, "platform.admin"));
    let stored = identity::get_user(&handle, "manager@example.com").await?;
    assert!(stored.delegation.is_none());
    assert!(stored.added.is_none());
    let lapses = chain(&handle, "identity.delegation_lapsed").await?;
    assert_eq!(lapses.len(), 1, "{lapses:?}");
    lapse_names(&lapses[0], &owner_id, &manager_id);

    let again = identity::authenticate(&handle, &manager_token).await?;
    assert!(again.delegation.is_none());
    assert_eq!(chain(&handle, "identity.delegation_lapsed").await?.len(), 1);

    // No end holds through the same jump. Nobody took it back.
    let open = identity::authenticate(&handle, &second_token).await?;
    assert!(open.delegation.is_some());
    assert!(permission::allows_for(&open, "platform.admin"));
    assert_eq!(chain(&handle, "identity.delegation_lapsed").await?.len(), 1);

    // An API key is the other read that builds a principal.
    let until = owner.now() + chrono::Duration::hours(1);
    registry
        .call(
            &owner,
            "identity.delegate",
            serde_json::json!({ "id": second_id, "until": until }),
        )
        .await?;
    let system = Ctx::system(&db, &Store::in_memory(), "workspace").await?;
    let key = apikeys::add(
        &system,
        NewKey {
            name: "export".into(),
            person: "second@example.com".into(),
            expires_on: None,
        },
    )
    .await?;
    let by_key = identity::authenticate(&handle, &key.secret).await?;
    assert!(by_key.delegation.is_some());
    assert!(permission::allows_for(&by_key, "platform.admin"));
    let key_end = identity::get_user(&handle, "second@example.com")
        .await?
        .delegation
        .expect("replaced with an end")
        .until
        .expect("an end");
    db.set_clock(Clock::Fixed(key_end));
    let by_key = identity::authenticate(&handle, &key.secret).await?;
    assert!(by_key.delegation.is_none());
    assert!(!permission::allows_for(&by_key, "platform.admin"));
    let lapses = chain(&handle, "identity.delegation_lapsed").await?;
    assert_eq!(lapses.len(), 2, "{lapses:?}");
    lapse_names(&lapses[1], &owner_id, &second_id);
    let _ = identity::authenticate(&handle, &key.secret).await?;
    assert_eq!(chain(&handle, "identity.delegation_lapsed").await?.len(), 2);

    // A takeout once the end is due clears it, and a second one finds none.
    let until = owner.now() + chrono::Duration::hours(1);
    registry
        .call(
            &owner,
            "identity.delegate",
            serde_json::json!({ "id": manager_id, "until": until }),
        )
        .await?;
    let takeout_end = identity::get_user(&handle, "manager@example.com")
        .await?
        .delegation
        .expect("given again")
        .until
        .expect("an end");
    db.set_clock(Clock::Fixed(takeout_end));
    tenant::export(&db, &Store::in_memory(), "workspace").await?;
    let stored = identity::get_user(&handle, "manager@example.com").await?;
    assert!(stored.delegation.is_none());
    let lapses = chain(&handle, "identity.delegation_lapsed").await?;
    assert_eq!(lapses.len(), 3, "{lapses:?}");
    lapse_names(&lapses[2], &owner_id, &manager_id);
    tenant::export(&db, &Store::in_memory(), "workspace").await?;
    assert_eq!(chain(&handle, "identity.delegation_lapsed").await?.len(), 3);

    assert!(chain(&handle, "identity.recall").await?.is_empty());
    assert!(xlarge_platform::audit::verify(&handle).await?.is_whole());
    Ok(())
}
