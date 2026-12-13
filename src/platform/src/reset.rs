//! A forgotten password, reset by mail (spec 178).
//!
//! The token is random and stored only as a hash. It lasts thirty minutes,
//! works once, and asking again cancels every older token for that person.
//! Asking is answered the same way whether or not the address has an account,
//! and it is counted per address and per caller. Setting the new password
//! applies the workspace's password policy and ends every session of that
//! person.

use chrono::{DateTime, Duration, Utc};
use serde_json::json;

use crate::db::Handle;
use crate::error::{AppError, Result};
use crate::identity::{self, User};

/// How many times one address may ask in one window.
pub const PER_ADDRESS: i64 = 5;
/// How many times one caller may ask in one window, whatever addresses they name.
pub const PER_CALLER: i64 = 20;
/// The window, in minutes.
pub const WINDOW_MINUTES: i64 = 60;
/// How long a token works, in minutes.
pub const TOKEN_MINUTES: i64 = 30;

/// What asking produced. `answer` is what the door tells the person, and it
/// does not say whether the address has an account. `mail` is present only
/// when a message should go out.
#[derive(Debug)]
pub struct Asked {
    pub answer: serde_json::Value,
    pub mail: Option<ResetMail>,
}

/// The message to send. The token is shown once, here, and never stored.
#[derive(Debug)]
pub struct ResetMail {
    pub email: String,
    pub token: String,
    pub minutes: i64,
    pub user: String,
}

/// The sentence the door says, for an address that exists and for one that
/// does not.
fn told() -> serde_json::Value {
    json!({ "sent": true, "said": { "code": "auth.reset_sent" } })
}

fn window_of(now: DateTime<Utc>) -> DateTime<Utc> {
    let seconds = WINDOW_MINUTES * 60;
    let start = now.timestamp() - now.timestamp().rem_euclid(seconds);
    DateTime::from_timestamp(start, 0).unwrap_or(now)
}

fn address_of(raw: &str) -> String {
    raw.trim().to_lowercase()
}

fn limited(now: DateTime<Utc>, since: DateTime<Utc>) -> AppError {
    let left = WINDOW_MINUTES - (now - since).num_minutes();
    AppError::too_many("auth.too_many_resets").with("minutes", left.max(1))
}

fn unusable() -> AppError {
    AppError::unauthorized("auth.reset_unusable").on_field("token")
}

/// One more ask, counted before anything is looked up, so a burst is refused
/// the same way for an address that exists and for one that does not.
async fn bump(handle: &Handle, key: String, since: DateTime<Utc>) -> Result<i64> {
    let mut response = handle
        .guarded(
            "UPSERT type::record('password_reset_count', $key)
                 SET since = type::datetime($since), count = (count ?? 0) + 1
                 RETURN VALUE count",
        )
        .bind("key", key)
        .bind("since", since.to_rfc3339())
        .run()
        .await?;
    let counted: Vec<i64> = response.take(0)?;
    Ok(counted.first().copied().unwrap_or(0))
}

/// Ask for a reset. Over the limit, the refusal is the same for every address.
/// Under it, the answer is the same too: a message goes out only when the
/// address is somebody who may sign in.
pub async fn ask(handle: &Handle, email: &str, caller: &str, now: DateTime<Utc>) -> Result<Asked> {
    let address = address_of(email);
    let since = window_of(now);
    let address_key = format!(
        "a-{}-{}",
        handle.keyed_digest("password-reset-address", &address),
        since.timestamp()
    );
    let caller_key = format!(
        "c-{}-{}",
        handle.keyed_digest("password-reset-caller", caller),
        since.timestamp()
    );
    let address_count = bump(handle, address_key, since).await?;
    let caller_count = bump(handle, caller_key, since).await?;
    if address_count > PER_ADDRESS || caller_count > PER_CALLER {
        return Err(limited(now, since));
    }

    let user = match identity::get_user(handle, &address).await {
        Ok(user) => Some(user),
        Err(err) if err.code == "identity.user_not_found" => None,
        Err(err) => return Err(err),
    };
    let mail = match user {
        Some(user) if may_be_sent(&user) => Some(issue(handle, &user, now).await?),
        _ => None,
    };
    Ok(Asked {
        answer: told(),
        mail,
    })
}

fn may_be_sent(user: &User) -> bool {
    let open = user.state().is_ok_and(|state| state.may_sign_in());
    let locked = user.locked_until.is_some_and(|until| until > Utc::now());
    open && !locked
}

async fn issue(handle: &Handle, user: &User, now: DateTime<Utc>) -> Result<ResetMail> {
    let (token, hash) = identity::new_link_secret();
    let expires = now + Duration::minutes(TOKEN_MINUTES);
    handle
        .guarded(
            "UPDATE password_reset SET used_at = time::now()
                 WHERE user = type::record('app_user', $user) AND used_at IS NONE;
             CREATE type::record('password_reset', $id) SET
                 token_hash = $hash,
                 user = type::record('app_user', $user),
                 expires_at = type::datetime($expires);",
        )
        .bind("user", user.id.clone())
        .bind("id", crate::ids::new_id())
        .bind("hash", hash)
        .bind("expires", expires.to_rfc3339())
        .run()
        .await?;
    Ok(ResetMail {
        email: user.email.clone(),
        token,
        minutes: TOKEN_MINUTES,
        user: user.id.clone(),
    })
}

/// What setting the password produced. `answer` is what the door tells the
/// person. `user` is the account, for the chain, and it is not in `answer`.
#[derive(Debug)]
pub struct Done {
    pub answer: serde_json::Value,
    pub user: String,
}

/// Set the password the token names. A token that is unknown, expired, already
/// used or cancelled is the same refusal. A password the policy refuses leaves
/// the token unused, so the person can choose another.
pub async fn reset(handle: &Handle, token: &str, password: &str) -> Result<Done> {
    let now = handle.now();
    let hash = identity::digest_of(token);
    let found = find_live(handle, &hash, now).await?;
    let Some(user_id) = found else {
        return Err(unusable());
    };
    let user = identity::get_by_id(handle, &user_id).await?;
    if !user.state().is_ok_and(|state| state.may_sign_in()) {
        return Err(unusable());
    }
    crate::password::check(handle, password).await?;
    if !spend(handle, &hash, now).await? {
        return Err(unusable());
    }
    identity::set_password(handle, &user.email, password).await?;
    Ok(Done {
        user: user.id,
        answer: json!({
            "reset": true,
            "said": { "code": "auth.reset_done" }
        }),
    })
}

async fn find_live(handle: &Handle, hash: &str, now: DateTime<Utc>) -> Result<Option<String>> {
    let mut response = handle
        .conn()
        .query(
            "SELECT VALUE record::id(user) FROM password_reset
             WHERE token_hash = $hash AND used_at IS NONE
               AND expires_at > type::datetime($now)
             LIMIT 1",
        )
        .bind(("hash", hash.to_string()))
        .bind(("now", now.to_rfc3339()))
        .await
        .map_err(AppError::from)?;
    let found: Vec<String> = response.take(0).map_err(AppError::from)?;
    Ok(found.into_iter().next())
}

/// Spend the live token. False when another request spent it first.
async fn spend(handle: &Handle, hash: &str, now: DateTime<Utc>) -> Result<bool> {
    let mut spent = handle
        .guarded(
            "RETURN array::len(UPDATE password_reset SET used_at = time::now()
                 WHERE token_hash = $hash AND used_at IS NONE
                   AND expires_at > type::datetime($now))",
        )
        .bind("hash", hash.to_string())
        .bind("now", now.to_rfc3339())
        .run()
        .await?;
    let counted: Vec<i64> = spent.take(0)?;
    Ok(counted.first().copied().unwrap_or(0) > 0)
}

/// The hashes stored for one person, for the tests that prove the token itself
/// is not among them. The raw token is not a column, so a row cannot hold it.
pub async fn stored(handle: &Handle, user: &str) -> Result<Vec<serde_json::Value>> {
    let mut response = handle
        .conn()
        .query(
            "SELECT token_hash, used_at FROM password_reset
             WHERE user = type::record('app_user', $user)",
        )
        .bind(("user", user.to_string()))
        .await
        .map_err(AppError::from)?;
    response.take(0).map_err(AppError::from)
}
