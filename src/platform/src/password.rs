//! A workspace's password policy (spec 178).
//!
//! The owner or a manager says how long a password must be and which checks
//! it must pass, how long a quiet session stays open, whether a person
//! without an authenticator app is invited to turn one on, and whether a
//! sign-in from a device this account has not used is mailed. Argon2id is
//! unchanged: this only decides what may be stored and when a session stops.

use chrono::{DateTime, Duration, Utc};
use serde::{Deserialize, Serialize};
use surrealdb::types::SurrealValue;

use crate::db::Handle;
use crate::error::{AppError, Result};
use crate::identity::{self, User};
use crate::registry::{ActionDef, ActionKind};

/// The shortest password a workspace may allow. Twelve is what a workspace
/// that has said nothing gets, which is the rule this product already kept.
pub const LEAST: i64 = 8;
pub const DEFAULT_LEAST: i64 = 12;
pub const MOST: i64 = 128;
/// A quiet session may lock after five minutes, and not after more than a day.
pub const LEAST_IDLE: i64 = 5;
pub const MOST_IDLE: i64 = 24 * 60;

const ROW: &str = "password_policy:workspace";

const FIELDS: &str = "least, letter, digit, symbol, idle_minutes, invite_second_step, \
     tell_new_device, version";

/// What the workspace asks of a password, and of a session.
#[derive(Debug, Clone, Serialize, Deserialize, SurrealValue)]
#[serde(rename_all = "camelCase")]
pub struct Policy {
    pub least: i64,
    pub letter: bool,
    pub digit: bool,
    pub symbol: bool,
    pub idle_minutes: Option<i64>,
    pub invite_second_step: bool,
    pub tell_new_device: bool,
    pub version: i64,
}

impl Default for Policy {
    fn default() -> Self {
        Self {
            least: DEFAULT_LEAST,
            letter: false,
            digit: false,
            symbol: false,
            idle_minutes: None,
            invite_second_step: false,
            tell_new_device: false,
            version: 0,
        }
    }
}

/// The policy, or the defaults when the workspace has not written one.
/// Version 0 means there is no row yet.
pub async fn get(handle: &Handle) -> Result<Policy> {
    let mut response = handle
        .conn()
        .query(format!("SELECT {FIELDS} FROM {ROW}"))
        .await
        .map_err(AppError::from)?;
    let rows: Vec<Policy> = response.take(0).map_err(AppError::from)?;
    Ok(rows.into_iter().next().unwrap_or_default())
}

/// What a manager sent. Version 0 writes the first row.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Setting {
    pub least: i64,
    pub letter: bool,
    pub digit: bool,
    pub symbol: bool,
    #[serde(default)]
    pub idle_minutes: Option<i64>,
    pub invite_second_step: bool,
    pub tell_new_device: bool,
    #[serde(default)]
    pub version: i64,
}

fn in_range(value: i64, least: i64, most: i64) -> bool {
    (least..=most).contains(&value)
}

/// Creating the one policy row when it is already there is the same fact as
/// a version that has moved: the caller read "there is no row" and that is
/// no longer true. SurrealDB says so as a record, not as an index.
fn row_was_already_there(err: surrealdb::Error) -> AppError {
    let text = err.to_string();
    if text.contains("Database record `") && text.contains("already exists") {
        return AppError::conflict("identity.password_policy_stale").on_field("version");
    }
    AppError::from(err)
}

/// Write the policy at the version that was read. A manager's act: the
/// action that calls this is `identity.write`.
pub async fn set(handle: &Handle, setting: Setting) -> Result<Policy> {
    if !in_range(setting.least, LEAST, MOST) {
        return Err(AppError::new("identity.password_length_out_of_range")
            .with("least", LEAST)
            .with("most", MOST)
            .on_field("least"));
    }
    if let Some(minutes) = setting.idle_minutes
        && !in_range(minutes, LEAST_IDLE, MOST_IDLE)
    {
        return Err(AppError::new("identity.idle_out_of_range")
            .with("least", LEAST_IDLE)
            .with("most", MOST_IDLE)
            .on_field("idleMinutes"));
    }
    let written = if setting.version == 0 {
        let response = handle
            .conn()
            .query(format!(
                "CREATE {ROW} SET
                     least = $least, letter = $letter, digit = $digit, symbol = $symbol,
                     idle_minutes = $idle, invite_second_step = $invite, tell_new_device = $tell,
                     version = 1
                 RETURN {FIELDS}"
            ))
            .bind(("least", setting.least))
            .bind(("letter", setting.letter))
            .bind(("digit", setting.digit))
            .bind(("symbol", setting.symbol))
            .bind(("idle", setting.idle_minutes))
            .bind(("invite", setting.invite_second_step))
            .bind(("tell", setting.tell_new_device))
            .await;
        match response {
            Ok(mut response) => response.take(0).map_err(row_was_already_there),
            Err(err) => Err(row_was_already_there(err)),
        }
    } else {
        let mut response = handle
            .conn()
            .query(format!(
                "UPDATE {ROW} SET
                     least = $least, letter = $letter, digit = $digit, symbol = $symbol,
                     idle_minutes = $idle, invite_second_step = $invite, tell_new_device = $tell,
                     version += 1
                 WHERE version = $version
                 RETURN {FIELDS}"
            ))
            .bind(("least", setting.least))
            .bind(("letter", setting.letter))
            .bind(("digit", setting.digit))
            .bind(("symbol", setting.symbol))
            .bind(("idle", setting.idle_minutes))
            .bind(("invite", setting.invite_second_step))
            .bind(("tell", setting.tell_new_device))
            .bind(("version", setting.version))
            .await
            .map_err(AppError::from)?;
        response.take(0).map_err(AppError::from)
    };
    match written {
        Ok(Some(policy)) => Ok(policy),
        Ok(None) => Err(AppError::conflict("identity.password_policy_stale").on_field("version")),
        Err(err) if err.code == "db.duplicate" => {
            Err(AppError::conflict("identity.password_policy_stale").on_field("version"))
        }
        Err(err) => Err(err),
    }
}

/// Whether `password` meets the workspace's policy.
pub async fn check(handle: &Handle, password: &str) -> Result<()> {
    let policy = get(handle).await?;
    let count = i64::try_from(password.chars().count()).unwrap_or(i64::MAX);
    if count < policy.least {
        return Err(AppError::new("identity.password_too_short")
            .with("least", policy.least)
            .on_field("password"));
    }
    if policy.letter && !password.chars().any(char::is_alphabetic) {
        return Err(AppError::new("identity.password_needs_a_letter").on_field("password"));
    }
    if policy.digit && !password.chars().any(|c| c.is_ascii_digit()) {
        return Err(AppError::new("identity.password_needs_a_digit").on_field("password"));
    }
    if policy.symbol && !password.chars().any(|c| !c.is_alphanumeric()) {
        return Err(AppError::new("identity.password_needs_a_symbol").on_field("password"));
    }
    Ok(())
}

/// How long a person session may sit unused, or none when the workspace
/// does not lock for quiet.
pub async fn idle_minutes(handle: &Handle) -> Result<Option<i64>> {
    Ok(get(handle).await?.idle_minutes)
}

#[derive(Debug, Deserialize, SurrealValue)]
struct Seen {
    created_at: DateTime<Utc>,
    last_used_at: Option<DateTime<Utc>>,
}

/// A person session that has sat quiet longer than the workspace allows is
/// ended, and the caller is told to sign in again. None when the workspace
/// does not lock for quiet, or the session was used inside the window.
pub async fn lock_if_idle(handle: &Handle, session: &str) -> Result<bool> {
    let Some(minutes) = idle_minutes(handle).await? else {
        return Ok(false);
    };
    let mut response = handle
        .conn()
        .query(
            "SELECT created_at, last_used_at FROM ONLY type::record('session', $id)
             WHERE kind = 'person'",
        )
        .bind(("id", session.to_string()))
        .await
        .map_err(AppError::from)?;
    let seen: Option<Seen> = response.take(0).map_err(AppError::from)?;
    let Some(seen) = seen else {
        return Ok(false);
    };
    let last = seen.last_used_at.unwrap_or(seen.created_at);
    if Utc::now().signed_duration_since(last) < Duration::minutes(minutes) {
        return Ok(false);
    }
    handle
        .conn()
        .query(
            "UPDATE type::record('session', $id) SET revoked_at = time::now()
             WHERE revoked_at IS NONE",
        )
        .bind(("id", session.to_string()))
        .await
        .and_then(|response| response.check())
        .map_err(AppError::from)?;
    Ok(true)
}

/// After a person signs in: if the workspace invites people who have no
/// authenticator app, mail that invitation once.
pub async fn invite_if_asked(handle: &Handle, user: &User) -> Result<()> {
    let policy = get(handle).await?;
    if !policy.invite_second_step || crate::second_step::has_app(handle, &user.id).await? {
        return Ok(());
    }
    let fresh = handle
        .conn()
        .query(
            "CREATE second_step_invite SET
                 user = type::record('app_user', $user), sent_at = time::now()",
        )
        .bind(("user", user.id.clone()))
        .await
        .map_err(AppError::from)?;
    match fresh.check().map_err(AppError::from) {
        Ok(_) => {}
        Err(err) if err.code == "db.duplicate" => return Ok(()),
        Err(err) => return Err(err),
    }
    leave_mail(
        handle,
        "identity.second_step",
        &format!("second-step:{}", user.id),
        &user.email,
        &crate::i18n::in_every_language("identity.second_step_subject", &[]),
        &crate::i18n::in_every_language("identity.second_step_body", &[]),
    )
    .await?;
    Ok(())
}

/// A device this account has not signed in from before is remembered, and
/// mailed once, when the workspace asked to be told.
pub async fn note_new_device(handle: &Handle, user: &User, device: &str) -> Result<()> {
    let policy = get(handle).await?;
    if !policy.tell_new_device || !known_shape(device) {
        return Ok(());
    }
    let mut found = handle
        .conn()
        .query(
            "RETURN count(SELECT id FROM known_device
                 WHERE user = type::record('app_user', $user) AND device = $device)",
        )
        .bind(("user", user.id.clone()))
        .bind(("device", device.to_string()))
        .await
        .map_err(AppError::from)?;
    let already: Option<i64> = found.take(0).map_err(AppError::from)?;
    if already.unwrap_or(0) > 0 {
        return Ok(());
    }
    let created = handle
        .conn()
        .query(
            "CREATE known_device SET
                 user = type::record('app_user', $user), device = $device, seen_at = time::now()",
        )
        .bind(("user", user.id.clone()))
        .bind(("device", device.to_string()))
        .await
        .map_err(AppError::from)?;
    match created.check().map_err(AppError::from) {
        Ok(_) => {}
        Err(err) if err.code == "db.duplicate" => return Ok(()),
        Err(err) => return Err(err),
    }
    leave_mail(
        handle,
        "identity.new_device",
        &format!("device:{}:{device}", user.id),
        &user.email,
        &crate::i18n::in_every_language("identity.new_device_subject", &[("device", device)]),
        &crate::i18n::in_every_language("identity.new_device_body", &[("device", device)]),
    )
    .await?;
    Ok(())
}

fn known_shape(device: &str) -> bool {
    let Some((browser, system)) = device.split_once('/') else {
        return false;
    };
    !browser.is_empty()
        && !system.is_empty()
        && browser.chars().all(|c| c.is_ascii_lowercase())
        && system.chars().all(|c| c.is_ascii_lowercase())
}

async fn leave_mail(
    handle: &Handle,
    kind: &str,
    about: &str,
    address: &str,
    subject: &str,
    body: &str,
) -> Result<()> {
    let once = identity::digest_of(&format!("{kind}|{about}|{}", address.trim().to_lowercase()));
    let written = handle
        .conn()
        .query(
            "CREATE type::record('mail', $id) SET
                 kind = $kind, about = $about, address = $address, once = $once,
                 subject = $subject, body = $body, state = 'waiting'",
        )
        .bind(("id", crate::ids::new_id()))
        .bind(("kind", kind.to_string()))
        .bind(("about", about.to_string()))
        .bind(("address", address.to_string()))
        .bind(("once", once))
        .bind(("subject", subject.to_string()))
        .bind(("body", body.to_string()))
        .await
        .map_err(AppError::from)?;
    match written.check().map_err(AppError::from) {
        Ok(_) => {}
        Err(err) if err.code == "db.duplicate" => return Ok(()),
        Err(err) => return Err(err),
    }
    Ok(())
}

fn out<T: Serialize>(value: &T) -> Result<serde_json::Value> {
    serde_json::to_value(value).map_err(|_| AppError::internal("action.bad_output"))
}

pub fn definitions() -> Vec<ActionDef> {
    vec![
        ActionDef {
            name: "identity.password_policy",
            permission: "identity.read",
            kind: ActionKind::Read,
            confirm: false,
            script_safe: false,
            summary: "The workspace's password policy: length, checks, quiet sessions, two-step invitations and new-device mail",
            personal: &[],
            handler: |ctx, _input| Box::pin(async move { out(&get(ctx.handle()).await?) }),
        },
        ActionDef {
            name: "identity.set_password_policy",
            permission: "identity.write",
            kind: ActionKind::Write,
            confirm: false,
            script_safe: false,
            summary: "Set how long a password must be, which checks it passes, when a quiet session locks, and whether to invite two-step sign-in or mail a new device",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let setting: Setting = crate::wire::read(input)?;
                    out(&set(ctx.handle(), setting).await?)
                })
            },
        },
    ]
}
