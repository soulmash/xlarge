//! A forgotten password (spec 178): the token is stored only as a hash, lasts
//! thirty minutes, works once, and asking again cancels every older one. The
//! answer never says whether the address exists. Asking is limited per address
//! and per caller. The new password meets the workspace's policy, and every
//! session of that person ends.

use chrono::{DateTime, Utc};
use xlarge_platform::db::{Db, Handle, TenantId};
use xlarge_platform::error::Result;
use xlarge_platform::identity::{self, NewUser, Role, User, UserState};
use xlarge_platform::password::{self, Setting};
use xlarge_platform::reset::{self, Asked};

async fn ready() -> Result<Handle> {
    let db = Db::in_memory().await?;
    let handle = db.tenant(&TenantId::parse("acme")?).await?;
    identity::migrate(&handle).await?;
    Ok(handle)
}

fn owner() -> NewUser {
    NewUser {
        email: "Ahmet@Example.com".into(),
        name: "Ahmet".into(),
        role: Role::Owner,
        password: Some("a long enough password".into()),
    }
}

fn staff() -> NewUser {
    NewUser {
        email: "ayse@example.com".into(),
        name: "Ayse".into(),
        role: Role::Staff,
        password: Some("another long password".into()),
    }
}

/// Mid-hour, so the window these asks share does not depend on the clock.
fn mid_hour() -> DateTime<Utc> {
    DateTime::parse_from_rfc3339("2026-06-15T12:30:00Z")
        .expect("a moment")
        .with_timezone(&Utc)
}

async fn person() -> Result<(Handle, User)> {
    let handle = ready().await?;
    let user = identity::create_user(&handle, owner()).await?;
    Ok((handle, user))
}

fn token_of(asked: &Asked) -> String {
    asked.mail.as_ref().expect("a message").token.clone()
}

async fn expire(handle: &Handle, user: &str) -> Result<()> {
    handle
        .conn()
        .query(
            "UPDATE password_reset SET expires_at = time::now() - 1m
             WHERE user = type::record('app_user', $user)",
        )
        .bind(("user", user.to_string()))
        .await
        .map_err(xlarge_platform::error::AppError::from)?
        .check()
        .map_err(xlarge_platform::error::AppError::from)?;
    Ok(())
}

#[tokio::test]
async fn a_token_is_stored_as_a_hash_and_an_older_one_is_cancelled() -> Result<()> {
    let (handle, user) = person().await?;
    let now = Utc::now();
    let first = reset::ask(&handle, "ahmet@example.com", "203.0.113.10", now).await?;
    let first_token = token_of(&first);
    let second = reset::ask(&handle, "Ahmet@Example.com", "203.0.113.10", now).await?;
    let second_token = token_of(&second);

    let rows = reset::stored(&handle, &user.id).await?;
    assert_eq!(rows.len(), 2, "{rows:?}");
    let kept = identity::digest_of(&second_token);
    assert!(
        rows.iter().any(|row| row["token_hash"] == kept),
        "the hash that was kept is the digest of the token, and not the token"
    );
    assert!(rows.iter().all(|row| {
        let text = row.to_string();
        !text.contains(&first_token) && !text.contains(&second_token)
    }));
    assert_eq!(
        rows.iter().filter(|row| row["used_at"].is_null()).count(),
        1,
        "asking again cancels the older token"
    );

    let cancelled = reset::reset(&handle, &first_token, "a brand new password")
        .await
        .expect_err("the older token was cancelled");
    assert_eq!(cancelled.code, "auth.reset_unusable");
    assert_eq!(cancelled.status, 401);
    assert_eq!(cancelled.field.as_deref(), Some("token"));

    reset::reset(&handle, &second_token, "a brand new password").await?;
    let again = reset::reset(&handle, &second_token, "yet another password")
        .await
        .expect_err("a token works once");
    assert_eq!(again.code, "auth.reset_unusable");
    identity::sign_in(&handle, "ahmet@example.com", "a brand new password").await?;
    assert!(
        identity::sign_in(&handle, "ahmet@example.com", "a long enough password")
            .await
            .is_err(),
        "the old password is done"
    );
    Ok(())
}

#[tokio::test]
async fn an_expired_token_is_the_same_refusal_as_one_nobody_sent() -> Result<()> {
    let (handle, user) = person().await?;
    let asked = reset::ask(&handle, "ahmet@example.com", "203.0.113.11", Utc::now()).await?;
    let token = token_of(&asked);
    expire(&handle, &user.id).await?;

    let expired = reset::reset(&handle, &token, "a brand new password")
        .await
        .expect_err("thirty minutes, then nothing");
    assert_eq!(expired.code, "auth.reset_unusable");
    let unknown = reset::reset(&handle, &"ab".repeat(32), "a brand new password")
        .await
        .expect_err("a token nobody sent");
    assert_eq!(unknown.code, expired.code);
    assert_eq!(unknown.field, expired.field);
    identity::sign_in(&handle, "ahmet@example.com", "a long enough password").await?;
    Ok(())
}

#[tokio::test]
async fn asking_is_answered_the_same_way_whether_or_not_the_address_exists() -> Result<()> {
    let (handle, _) = person().await?;
    let now = Utc::now();
    let known = reset::ask(&handle, "ahmet@example.com", "203.0.113.12", now).await?;
    let unknown = reset::ask(&handle, "nobody@example.com", "203.0.113.12", now).await?;
    assert!(known.mail.is_some());
    assert!(unknown.mail.is_none());
    assert_eq!(known.answer, unknown.answer);
    let told = known.answer.to_string();
    assert!(!told.contains("ahmet"));
    assert!(!told.contains("nobody"));
    assert!(!told.contains(&token_of(&known)));

    identity::create_user(&handle, staff()).await?;
    let sent = reset::ask(&handle, "ayse@example.com", "203.0.113.12", now).await?;
    identity::set_state(&handle, "ayse@example.com", UserState::Disabled).await?;
    let closed = reset::ask(&handle, "ayse@example.com", "203.0.113.12", now).await?;
    assert!(
        closed.mail.is_none(),
        "a closed account is not sent a token"
    );
    assert_eq!(closed.answer, known.answer);

    let waiting = reset::reset(&handle, &token_of(&sent), "a brand new password")
        .await
        .expect_err("a closed account cannot use a token already sent");
    assert_eq!(waiting.code, "auth.reset_unusable");
    identity::set_state(&handle, "ayse@example.com", UserState::Active).await?;
    reset::reset(&handle, &token_of(&sent), "a brand new password").await?;
    Ok(())
}

#[tokio::test]
async fn asking_is_limited_per_address_and_per_caller() -> Result<()> {
    let (handle, _) = person().await?;
    let now = mid_hour();
    let mut seen = None;
    for _ in 0..usize::try_from(reset::PER_ADDRESS).expect("a count") {
        let asked = reset::ask(&handle, "ahmet@example.com", "203.0.113.30", now).await?;
        assert!(asked.mail.is_some());
        seen = Some(asked.answer);
    }
    let capped = reset::ask(&handle, "ahmet@example.com", "203.0.113.30", now)
        .await
        .expect_err("five asks for one address in the window");
    assert_eq!(capped.code, "auth.too_many_resets");
    assert_eq!(capped.status, 429);
    assert!(capped.params.contains_key("minutes"));
    let other = reset::ask(&handle, "nobody@example.com", "203.0.113.30", now).await?;
    assert!(other.mail.is_none());
    assert_eq!(other.answer, seen.expect("an answer"));

    let handle = ready().await?;
    let caller = "203.0.113.40";
    for n in 0..usize::try_from(reset::PER_CALLER).expect("a count") {
        reset::ask(&handle, &format!("n{n}@example.com"), caller, now).await?;
    }
    let capped = reset::ask(&handle, "one-more@example.com", caller, now)
        .await
        .expect_err("the caller's own cap, whatever addresses they name");
    assert_eq!(capped.code, "auth.too_many_resets");
    let elsewhere = reset::ask(&handle, "one-more@example.com", "203.0.113.41", now).await?;
    assert!(elsewhere.mail.is_none());
    Ok(())
}

#[tokio::test]
async fn the_new_password_meets_the_policy_and_ends_every_session() -> Result<()> {
    let (handle, user) = person().await?;
    password::set(
        &handle,
        Setting {
            least: 12,
            letter: true,
            digit: true,
            symbol: true,
            idle_minutes: None,
            invite_second_step: false,
            tell_new_device: false,
            version: 0,
        },
    )
    .await?;
    let first = identity::sign_in(&handle, "ahmet@example.com", "a long enough password").await?;
    let second = identity::sign_in(&handle, "ahmet@example.com", "a long enough password").await?;
    let asked = reset::ask(&handle, "ahmet@example.com", "203.0.113.50", Utc::now()).await?;
    let token = token_of(&asked);

    let refused = reset::reset(&handle, &token, "alongenoughpassword1")
        .await
        .expect_err("the policy asks for a symbol");
    assert_eq!(refused.code, "identity.password_needs_a_symbol");
    assert_eq!(refused.field.as_deref(), Some("password"));
    assert_eq!(refused.status, 400);

    let done = reset::reset(&handle, &token, "alongenoughpassword1!").await?;
    assert_eq!(done.user, user.id);
    assert_eq!(done.answer["reset"], true);
    for old in [&first.token, &second.token] {
        let err = identity::authenticate(&handle, old)
            .await
            .expect_err("every session ended");
        assert_eq!(err.code, "identity.no_session");
    }
    assert!(identity::sessions_of(&handle, &user.id).await?.is_empty());
    identity::sign_in(&handle, "ahmet@example.com", "alongenoughpassword1!").await?;
    Ok(())
}
