//! A workspace's password policy (spec 178). The owner says how long a
//! password must be and which checks it passes, a quiet person session locks,
//! a person without an authenticator app is invited once, and a sign-in from
//! a device this account has not used is mailed once.

use serde_json::{Value, json};
use xlarge_platform::clock::Clock;
use xlarge_platform::context::Ctx;
use xlarge_platform::db::{Db, Handle, TenantId};
use xlarge_platform::error::{AppError, Result};
use xlarge_platform::files::Store;
use xlarge_platform::identity::{self, NewUser, Role};
use xlarge_platform::registry::Registry;
use xlarge_platform::tenant::{self, NewTenant};

async fn registered() -> Result<(Db, Handle)> {
    let db = Db::in_memory().await?;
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
    Ok((db, handle))
}

fn actions() -> Registry {
    let mut registry = Registry::new();
    registry
        .add(xlarge_platform::actions::definitions())
        .expect("the platform's own actions, with no two names alike");
    registry
}

fn owner() -> NewUser {
    NewUser {
        email: "Ahmet@Example.com".into(),
        name: "Ahmet".into(),
        role: Role::Owner,
        password: Some("a long enough password".into()),
    }
}

fn person(email: &str, name: &str, role: Role) -> NewUser {
    NewUser {
        email: email.into(),
        name: name.into(),
        role,
        password: Some("a long enough password".into()),
    }
}

async fn owner_ctx(db: &Db, handle: &Handle) -> Result<Ctx> {
    identity::create_user(handle, owner()).await?;
    let grant = identity::sign_in(handle, "ahmet@example.com", "a long enough password").await?;
    Ctx::open(db, &Store::in_memory(), "acme", &grant.token).await
}

fn code(err: AppError) -> String {
    err.code
}

async fn mails(handle: &Handle, kind: &str) -> Result<Vec<String>> {
    let addresses: Vec<String> = handle
        .conn()
        .query("SELECT VALUE address FROM mail WHERE kind = $kind ORDER BY address")
        .bind(("kind", kind.to_string()))
        .await?
        .take(0)?;
    Ok(addresses)
}

#[tokio::test]
async fn nothing_said_still_wants_twelve_characters() -> Result<()> {
    let (db, handle) = registered().await?;
    let ctx = owner_ctx(&db, &handle).await?;
    identity::create_user(&handle, person("ayse@example.com", "Ayse", Role::Staff)).await?;

    let policy = actions()
        .call(&ctx, "identity.password_policy", json!({}))
        .await?;
    assert_eq!(policy["least"], 12);
    assert_eq!(policy["letter"], false);
    assert_eq!(policy["digit"], false);
    assert_eq!(policy["symbol"], false);
    assert_eq!(policy["idleMinutes"], Value::Null);
    assert_eq!(policy["inviteSecondStep"], false);
    assert_eq!(policy["tellNewDevice"], false);
    assert_eq!(policy["version"], 0);

    let short = actions()
        .call(
            &ctx,
            "identity.set_password",
            json!({ "email": "ayse@example.com", "password": "short-pass" }),
        )
        .await
        .expect_err("ten characters");
    assert_eq!(code(short), "identity.password_too_short");

    // The password she already has is long enough, and signing in with it
    // still opens a session: the check is on what is stored next.
    identity::sign_in(&handle, "ayse@example.com", "a long enough password").await?;
    Ok(())
}

#[tokio::test]
async fn a_manager_sets_the_length_and_the_checks() -> Result<()> {
    let (db, handle) = registered().await?;
    let ctx = owner_ctx(&db, &handle).await?;
    identity::create_user(&handle, person("ayse@example.com", "Ayse", Role::Staff)).await?;
    identity::create_user(&handle, person("can@example.com", "Can", Role::Operator)).await?;

    let written = actions()
        .call(
            &ctx,
            "identity.set_password_policy",
            json!({
                "least": 20,
                "letter": true,
                "digit": true,
                "symbol": true,
                "inviteSecondStep": false,
                "tellNewDevice": false,
                "version": 0,
            }),
        )
        .await?;
    assert_eq!(written["least"], 20);
    assert_eq!(written["version"], 1);

    let again = actions()
        .call(
            &ctx,
            "identity.set_password_policy",
            json!({
                "least": 20,
                "letter": true,
                "digit": true,
                "symbol": true,
                "inviteSecondStep": false,
                "tellNewDevice": false,
                "version": 0,
            }),
        )
        .await
        .expect_err("the first row is already written");
    assert_eq!(code(again), "identity.password_policy_stale");

    let short = refuse(&ctx, "ayse@example.com", "Short-1!").await?;
    assert_eq!(short, "identity.password_too_short");
    let no_letter = refuse(&ctx, "ayse@example.com", "12345678901234567890!").await?;
    assert_eq!(no_letter, "identity.password_needs_a_letter");
    let no_digit = refuse(&ctx, "ayse@example.com", "long-enough-password!").await?;
    assert_eq!(no_digit, "identity.password_needs_a_digit");
    let no_symbol = refuse(&ctx, "ayse@example.com", "LongEnoughPassword1234").await?;
    assert_eq!(no_symbol, "identity.password_needs_a_symbol");

    actions()
        .call(
            &ctx,
            "identity.set_password",
            json!({ "email": "ayse@example.com", "password": "Long-Enough-Password-1" }),
        )
        .await?;
    identity::sign_in(&handle, "ayse@example.com", "Long-Enough-Password-1").await?;

    let ayse = identity::sign_in(&handle, "ayse@example.com", "Long-Enough-Password-1").await?;
    let hers = Ctx::open(&db, &Store::in_memory(), "acme", &ayse.token).await?;
    let refused = actions()
        .call(&hers, "identity.set_password_policy", json!({ "least": 8, "letter": false, "digit": false, "symbol": false, "inviteSecondStep": false, "tellNewDevice": false, "version": 1 }))
        .await
        .expect_err("staff do not set the policy");
    assert_eq!(code(refused), "action.not_allowed");

    let can = identity::sign_in(&handle, "can@example.com", "a long enough password").await?;
    let his = Ctx::open(&db, &Store::in_memory(), "acme", &can.token).await?;
    let refused = actions()
        .call(&his, "identity.set_password_policy", json!({ "least": 8, "letter": false, "digit": false, "symbol": false, "inviteSecondStep": false, "tellNewDevice": false, "version": 1 }))
        .await
        .expect_err("an operator does not set the policy");
    assert_eq!(code(refused), "action.not_allowed");

    let low = actions()
        .call(
            &ctx,
            "identity.set_password_policy",
            json!({
                "least": 4,
                "letter": false,
                "digit": false,
                "symbol": false,
                "inviteSecondStep": false,
                "tellNewDevice": false,
                "version": 1,
            }),
        )
        .await
        .expect_err("shorter than eight");
    assert_eq!(code(low), "identity.password_length_out_of_range");
    let idle = actions()
        .call(
            &ctx,
            "identity.set_password_policy",
            json!({
                "least": 20,
                "letter": true,
                "digit": true,
                "symbol": true,
                "idleMinutes": 3,
                "inviteSecondStep": false,
                "tellNewDevice": false,
                "version": 1,
            }),
        )
        .await
        .expect_err("quieter than five minutes");
    assert_eq!(code(idle), "identity.idle_out_of_range");
    Ok(())
}

async fn refuse(ctx: &Ctx, email: &str, password: &str) -> Result<String> {
    let err = actions()
        .call(
            ctx,
            "identity.set_password",
            json!({ "email": email, "password": password }),
        )
        .await
        .expect_err("refused");
    Ok(code(err))
}

#[tokio::test]
async fn a_quiet_session_locks_and_a_fresh_sign_in_opens() -> Result<()> {
    let (db, handle) = registered().await?;
    let ctx = owner_ctx(&db, &handle).await?;
    let grant = identity::sign_in(&handle, "ahmet@example.com", "a long enough password").await?;
    actions()
        .call(
            &ctx,
            "identity.set_password_policy",
            json!({
                "least": 12,
                "letter": false,
                "digit": false,
                "symbol": false,
                "idleMinutes": 5,
                "inviteSecondStep": false,
                "tellNewDevice": false,
                "version": 0,
            }),
        )
        .await?;

    let session = identity::sessions_of(&handle, &grant.user.id)
        .await?
        .into_iter()
        .find(|row| row.id != ctx.principal().session.clone().unwrap_or_default())
        .expect("the second sign-in");
    handle
        .conn()
        .query(
            "UPDATE type::record('session', $id) SET last_used_at = time::now() - 1h
             WHERE revoked_at IS NONE",
        )
        .bind(("id", session.id))
        .await?
        .check()?;

    let locked = identity::authenticate(&handle, &grant.token)
        .await
        .expect_err("quiet for an hour");
    assert_eq!(code(locked), "identity.idle_locked");
    let again = identity::authenticate(&handle, &grant.token)
        .await
        .expect_err("the session was ended");
    assert_eq!(code(again), "identity.no_session");

    let fresh = identity::sign_in(&handle, "ahmet@example.com", "a long enough password").await?;
    identity::authenticate(&handle, &fresh.token).await?;
    Ok(())
}

#[tokio::test]
async fn an_invitation_to_two_step_is_mailed_once() -> Result<()> {
    let (db, handle) = registered().await?;
    let ctx = owner_ctx(&db, &handle).await?;
    identity::create_user(&handle, person("ayse@example.com", "Ayse", Role::Staff)).await?;
    actions()
        .call(
            &ctx,
            "identity.set_password_policy",
            json!({
                "least": 12,
                "letter": false,
                "digit": false,
                "symbol": false,
                "inviteSecondStep": true,
                "tellNewDevice": false,
                "version": 0,
            }),
        )
        .await?;

    identity::sign_in(&handle, "ayse@example.com", "a long enough password").await?;
    assert_eq!(
        mails(&handle, "identity.second_step").await?,
        vec!["ayse@example.com".to_string()]
    );
    identity::sign_in(&handle, "ayse@example.com", "a long enough password").await?;
    assert_eq!(
        mails(&handle, "identity.second_step").await?,
        vec!["ayse@example.com".to_string()]
    );
    Ok(())
}

#[tokio::test]
async fn a_new_device_is_mailed_once() -> Result<()> {
    let (db, handle) = registered().await?;
    let ctx = owner_ctx(&db, &handle).await?;
    identity::create_user(&handle, person("ayse@example.com", "Ayse", Role::Staff)).await?;
    actions()
        .call(
            &ctx,
            "identity.set_password_policy",
            json!({
                "least": 12,
                "letter": false,
                "digit": false,
                "symbol": false,
                "inviteSecondStep": false,
                "tellNewDevice": true,
                "version": 0,
            }),
        )
        .await?;

    let grant = identity::sign_in(&handle, "ayse@example.com", "a long enough password").await?;
    assert!(mails(&handle, "identity.new_device").await?.is_empty());

    identity::authenticate_from(&handle, &grant.token, Some("chrome/mac")).await?;
    assert_eq!(
        mails(&handle, "identity.new_device").await?,
        vec!["ayse@example.com".to_string()]
    );
    identity::authenticate_from(&handle, &grant.token, Some("chrome/mac")).await?;
    assert_eq!(mails(&handle, "identity.new_device").await?.len(), 1);

    identity::authenticate_from(&handle, &grant.token, Some("safari/iphone")).await?;
    assert_eq!(mails(&handle, "identity.new_device").await?.len(), 2);
    Ok(())
}

/// A sensitive act asks again once the person has not entered their password
/// or their app's code in ten minutes; the door names the question and a
/// right password answers it (spec 178, task 3).
#[tokio::test]
async fn a_sensitive_act_asks_again_after_ten_quiet_minutes() -> Result<()> {
    let db = Db::in_memory()
        .await?
        .with_clock(Clock::fixed("2026-10-14T09:00:00Z").expect("a clock"));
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
    identity::create_user(&handle, owner()).await?;
    identity::create_user(&handle, person("ayse@example.com", "Ayse", Role::Staff)).await?;
    let grant = identity::sign_in(&handle, "ahmet@example.com", "a long enough password").await?;
    let ctx = Ctx::open(&db, &Store::in_memory(), "acme", &grant.token).await?;
    let registry = actions();

    // The sign-in itself proved the person: a sensitive act goes through.
    registry
        .call(
            &ctx,
            "identity.set_role",
            json!({ "email": "ayse@example.com", "role": "operator" }),
        )
        .await?;

    // Ten minutes and a second later it does not.
    db.set_clock(Clock::fixed("2026-10-14T09:10:01Z").expect("a clock"));
    let refused = registry
        .call(
            &ctx,
            "identity.set_role",
            json!({ "email": "ayse@example.com", "role": "manager" }),
        )
        .await
        .expect_err("prove yourself again");
    assert_eq!(code(refused), "identity.step_up_needed");
    // A read and an ordinary write are not asked.
    registry
        .call(&ctx, "identity.list", json!({}))
        .await
        .expect("a read");
    // A wrong password proves nothing; the right one answers the question.
    let wrong = registry
        .call(
            &ctx,
            "auth.step_up",
            json!({ "password": "not my password" }),
        )
        .await
        .expect_err("wrong");
    assert_eq!(code(wrong), "identity.bad_credentials");
    assert_eq!(
        code(
            registry
                .call(&ctx, "auth.step_up", json!({}))
                .await
                .expect_err("nothing entered")
        ),
        "field.required"
    );
    let proved = registry
        .call(
            &ctx,
            "auth.step_up",
            json!({ "password": "a long enough password" }),
        )
        .await?;
    assert_eq!(proved["proven"], true);
    registry
        .call(
            &ctx,
            "identity.set_role",
            json!({ "email": "ayse@example.com", "role": "manager" }),
        )
        .await?;

    // And again after another quiet ten minutes.
    db.set_clock(Clock::fixed("2026-10-14T09:21:00Z").expect("a clock"));
    let again = registry
        .call(
            &ctx,
            "identity.set_role",
            json!({ "email": "ayse@example.com", "role": "operator" }),
        )
        .await
        .expect_err("prove yourself again");
    assert_eq!(code(again), "identity.step_up_needed");
    Ok(())
}
