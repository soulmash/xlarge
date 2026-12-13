//! One Google or Microsoft grant per person (spec 178), beside the workspace
//! grant. It is sealed the same way and used for that person's calendar.
//! Leaving — the account closed or deleted — takes the grant with it.

use chrono::{DateTime, TimeDelta, Utc};
use serde::{Deserialize, Serialize};
use surrealdb::types::SurrealValue;

use crate::db::Handle;
use crate::egress::Egress;
use crate::error::{AppError, Result};

/// How long before an access token expires it is refreshed.
const REFRESH_BEFORE: i64 = 60;

/// What a person connects: the provider, the client, and the refresh token.
/// The secret is sealed and never shown again.
pub struct Connect {
    pub provider: String,
    pub client_id: String,
    pub client_secret: String,
    pub refresh_token: String,
    pub account: String,
}

/// The grant as a screen may show it: never the secret.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Shown {
    pub provider: String,
    pub client_id: String,
    pub account: String,
}

#[derive(Serialize, Deserialize)]
struct Secret {
    refresh: String,
    client_secret: String,
    access: String,
    expires_at: DateTime<Utc>,
}

#[derive(Debug, Deserialize, SurrealValue)]
struct Kept {
    sealed: String,
    key_id: String,
}

#[derive(Debug, Deserialize, SurrealValue)]
struct Account {
    provider: String,
    client_id: String,
    account: String,
}

struct Fresh {
    access: String,
    expires_in: i64,
    refresh: Option<String>,
}

fn provider_of(value: &str) -> Result<&'static str> {
    match value.trim() {
        "gmail" => Ok("gmail"),
        "outlook" => Ok("outlook"),
        _ => Err(AppError::new("mail.oauth_bad_provider").on_field("provider")),
    }
}

fn an_email(value: &str) -> bool {
    value.len() <= 200
        && value.contains('@')
        && !value.contains('<')
        && !value.contains(' ')
        && value.parse::<lettre::message::Mailbox>().is_ok()
}

fn still_valid(secret: &Secret, now: DateTime<Utc>) -> bool {
    !secret.access.is_empty() && secret.expires_at > now + TimeDelta::seconds(REFRESH_BEFORE)
}

fn token_url(provider: &str) -> Result<&'static str> {
    match provider {
        "gmail" => Ok(crate::mail_server::GMAIL_TOKEN),
        "outlook" => Ok(crate::mail_server::OUTLOOK_TOKEN),
        _ => Err(AppError::new("mail.oauth_bad_provider").on_field("provider")),
    }
}

fn token_form(refresh: &str, secret: &str, client_id: &str) -> Vec<u8> {
    let mut form = reqwest::Url::parse("https://form.invalid/").expect("a constant address");
    {
        form.query_pairs_mut()
            .append_pair("grant_type", "refresh_token")
            .append_pair("refresh_token", refresh)
            .append_pair("client_id", client_id)
            .append_pair("client_secret", secret);
    }
    form.as_str()
        .split_once('?')
        .map_or("", |(_, pairs)| pairs)
        .as_bytes()
        .to_vec()
}

fn read_token(answer: &crate::egress::Answer) -> Result<Fresh> {
    let body: serde_json::Value = serde_json::from_slice(&answer.body)
        .map_err(|_| AppError::new("mail.oauth_not_refreshed"))?;
    if body.get("error").and_then(serde_json::Value::as_str) == Some("invalid_grant") {
        return Err(AppError::new("mail.oauth_revoked"));
    }
    if answer.status != 200 {
        return Err(AppError::new("mail.oauth_not_refreshed"));
    }
    let access = body
        .get("access_token")
        .and_then(serde_json::Value::as_str)
        .unwrap_or("");
    if access.is_empty() {
        return Err(AppError::new("mail.oauth_not_refreshed"));
    }
    let expires_in = body
        .get("expires_in")
        .and_then(serde_json::Value::as_i64)
        .filter(|seconds| *seconds >= 0)
        .ok_or_else(|| AppError::new("mail.oauth_not_refreshed"))?;
    let refresh = body
        .get("refresh_token")
        .and_then(serde_json::Value::as_str)
        .filter(|token| !token.is_empty())
        .map(str::to_string);
    Ok(Fresh {
        access: access.to_string(),
        expires_in,
        refresh,
    })
}

async fn account(handle: &Handle, person: &str) -> Result<Option<Account>> {
    let mut found = handle
        .conn()
        .query(
            "SELECT provider, client_id, account
             FROM ONLY type::record('person_account', $id)",
        )
        .bind(("id", person.to_string()))
        .await
        .map_err(AppError::from)?;
    found.take(0).map_err(AppError::from)
}

async fn open_secret(handle: &Handle, person: &str) -> Result<Option<(Secret, String)>> {
    let mut found = handle
        .conn()
        .query("SELECT sealed, key_id FROM ONLY type::record('person_oauth', $id)")
        .bind(("id", person.to_string()))
        .await
        .map_err(AppError::from)?;
    let kept: Option<Kept> = found.take(0).map_err(AppError::from)?;
    let (Some(kept), Some(key)) = (kept, crate::second_step::key()) else {
        return Ok(None);
    };
    if kept.key_id != key.id() {
        return Ok(None);
    }
    let sealed = kept.sealed.clone();
    let opened = key.open(&kept.sealed)?;
    serde_json::from_slice(&opened)
        .map(|secret| Some((secret, sealed)))
        .map_err(|_| AppError::new("mail.oauth_unreadable"))
}

async fn save_secret(handle: &Handle, person: &str, secret: &Secret, previous: &str) -> Result<()> {
    let key = crate::second_step::key()
        .ok_or_else(|| AppError::new("mail.server_no_key").on_field("refreshToken"))?;
    let bytes = serde_json::to_vec(secret).map_err(|_| AppError::new("mail.oauth_unreadable"))?;
    let sealed = key.seal(&bytes)?;
    // Only the seal this refresh opened. Another worker that stored a grant
    // in between keeps theirs, so a slower refresh cannot put the older
    // refresh token back.
    handle
        .guarded(
            "UPDATE type::record('person_oauth', $id) SET
                 sealed = $sealed, key_id = $key_id, set_at = time::now()
             WHERE sealed = $previous",
        )
        .bind("id", person.to_string())
        .bind("sealed", sealed)
        .bind("key_id", key.id().to_string())
        .bind("previous", previous.to_string())
        .run()
        .await?;
    Ok(())
}

/// Keep this person's grant. One person, one grant: connecting again replaces it.
pub async fn connect(handle: &Handle, person: &str, asked: Connect) -> Result<Shown> {
    let provider = provider_of(&asked.provider)?;
    let client_id = asked.client_id.trim().to_string();
    let client_secret = asked.client_secret.trim().to_string();
    let refresh = asked.refresh_token.trim().to_string();
    let account = asked.account.trim().to_string();
    if client_id.is_empty()
        || client_id.chars().count() > 200
        || client_secret.is_empty()
        || client_secret.chars().count() > 500
        || refresh.is_empty()
        || refresh.chars().count() > 2000
    {
        return Err(AppError::new("mail.oauth_needs_grant").on_field("refreshToken"));
    }
    if !an_email(&account) {
        return Err(AppError::new("field.not_an_email").on_field("account"));
    }
    let key = crate::second_step::key()
        .ok_or_else(|| AppError::new("mail.server_no_key").on_field("refreshToken"))?;
    let secret = Secret {
        refresh,
        client_secret,
        access: String::new(),
        expires_at: DateTime::<Utc>::from_timestamp(0, 0).expect("the epoch"),
    };
    let bytes = serde_json::to_vec(&secret).map_err(|_| AppError::new("mail.oauth_unreadable"))?;
    let sealed = key.seal(&bytes)?;
    handle
        .guarded(
            "UPSERT type::record('person_account', $id) SET
                 person = type::record('app_user', $id),
                 provider = $provider, client_id = $client_id, account = $account,
                 set_at = time::now();
             UPSERT type::record('person_oauth', $id) SET
                 person = type::record('app_user', $id),
                 sealed = $sealed, key_id = $key_id, set_at = time::now();",
        )
        .bind("id", person.to_string())
        .bind("provider", provider)
        .bind("client_id", client_id.clone())
        .bind("account", account.clone())
        .bind("sealed", sealed)
        .bind("key_id", key.id().to_string())
        .run()
        .await?;
    Ok(Shown {
        provider: provider.to_string(),
        client_id,
        account,
    })
}

/// The person's grant, or none. Never the secret.
pub async fn shown(handle: &Handle, person: &str) -> Result<Option<Shown>> {
    let Some(row) = account(handle, person).await? else {
        return Ok(None);
    };
    if open_secret(handle, person).await?.is_none() {
        return Ok(None);
    }
    Ok(Some(Shown {
        provider: row.provider,
        client_id: row.client_id,
        account: row.account,
    }))
}

/// Take the person's grant away. Missing is nothing to do.
pub async fn revoke(handle: &Handle, person: &str) -> Result<()> {
    handle
        .guarded(
            "DELETE type::record('person_account', $id);
             DELETE type::record('person_oauth', $id);",
        )
        .bind("id", person.to_string())
        .run()
        .await?;
    Ok(())
}

/// The provider and a still-valid access token. A token missing or within a
/// minute of expiring is renewed. `now` is the clock a test moves.
pub async fn access(
    handle: &Handle,
    egress: &Egress,
    person: &str,
    now: DateTime<Utc>,
) -> Result<(String, String)> {
    let row = account(handle, person)
        .await?
        .ok_or_else(|| AppError::new("mail.oauth_needs_grant"))?;
    let Some((mut secret, opened)) = open_secret(handle, person).await? else {
        return Err(AppError::new("mail.oauth_needs_grant"));
    };
    if still_valid(&secret, now) {
        return Ok((row.provider, secret.access));
    }
    let url = token_url(&row.provider)?;
    let answer = egress
        .call(
            "POST",
            url,
            vec![
                (
                    "content-type".into(),
                    "application/x-www-form-urlencoded".into(),
                ),
                ("accept".into(), "application/json".into()),
            ],
            token_form(&secret.refresh, &secret.client_secret, &row.client_id),
        )
        .await
        .map_err(|_| AppError::new("mail.oauth_not_refreshed"))?;
    let fresh = read_token(&answer)?;
    secret.access = fresh.access;
    if let Some(refresh) = fresh.refresh {
        secret.refresh = refresh;
    }
    let seconds = fresh.expires_in.min(7 * 24 * 60 * 60);
    secret.expires_at = now + TimeDelta::seconds(seconds);
    let access = secret.access.clone();
    save_secret(handle, person, &secret, &opened).await?;
    Ok((row.provider, access))
}
