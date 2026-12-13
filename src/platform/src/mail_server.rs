//! A mail server of the workspace's own (spec 076): on a server of one's own,
//! where the operator named none, the owner enters the mail server the
//! workspace's mail goes through — where it is, how the connection is
//! encrypted, the account, and the address mail comes from — and tries it with
//! a test mail to themselves.
//!
//! The operator's word comes first: with `XLARGE_SMTP_URL` set, that server
//! carries every mail and this one is not used, and the screen says so. A
//! server that serves many workspaces under one domain is the hosted service,
//! whose mail server is its operator's alone: nobody there enters one, since a
//! server a workspace names would be reached from inside the operator's
//! network.
//!
//! The account's password is sealed under the server's key, as a single
//! sign-on secret is, in a row no takeout carries (`door::KEPT_OUT`), and is
//! never shown again: the screen says one is kept, and a new one replaces it.
//!
//! Gmail and Outlook sign in with XOAUTH2 instead (spec 178, B45). The
//! refresh token and the client secret are sealed the same way. The access
//! token is refreshed before it expires. A grant the provider has revoked
//! is a clear error, not a mail that waits.

use chrono::{DateTime, TimeDelta, Utc};
use serde::{Deserialize, Serialize};
use surrealdb::types::SurrealValue;

use crate::context::Ctx;
use crate::db::Handle;
use crate::error::{AppError, Result};
use crate::mail::{Answer, Entered, Letter, Mailer, Security};

/// The owner's: a server for the whole workspace's mail.
pub const ADMIN: &str = "tenant.admin";

const FIELDS: &str = "host, port, security, account, from_address, \
     auth ?? 'password' AS auth, provider, client_id, set_at, version";

/// How long before an access token expires it is refreshed.
const REFRESH_BEFORE: i64 = 60;

/// Where Gmail exchanges a refresh token (spec 178, B45).
pub const GMAIL_TOKEN: &str = "https://oauth2.googleapis.com/token";
/// Where Outlook exchanges a refresh token.
pub const OUTLOOK_TOKEN: &str = "https://login.microsoftonline.com/common/oauth2/v2.0/token";

/// The mail server, as the screen shows it: never its password.
#[derive(Debug, Clone, Serialize, Deserialize, SurrealValue)]
#[serde(rename_all = "camelCase")]
pub struct Server {
    pub host: String,
    pub port: i64,
    pub security: String,
    pub account: Option<String>,
    #[serde(rename = "from")]
    pub from_address: String,
    /// `password` or `xoauth2`. A row from before the grant is a password.
    pub auth: String,
    pub provider: Option<String>,
    pub client_id: Option<String>,
    pub set_at: DateTime<Utc>,
    pub version: i64,
}

impl Server {
    fn auth_kind(&self) -> &str {
        if self.auth == "xoauth2" {
            "xoauth2"
        } else {
            "password"
        }
    }
}

/// What `mail.server` answers.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Shown {
    pub server: Option<Server>,
    /// A password is kept, and this server can open it.
    pub password_kept: bool,
    /// An OAuth grant is kept, and this server can open it.
    pub grant_kept: bool,
    /// The server has a sealing key, so a password can be kept at all.
    pub can_keep_a_password: bool,
    /// The operator named a mail server, which carries every mail.
    pub set_by_the_operator: bool,
    /// The owner may enter one here.
    pub offered: bool,
    /// The hosted service, whose mail server is its operator's alone, with
    /// none named yet.
    pub operators_alone: bool,
    /// There is a mail server to try: the operator's, or one entered here.
    pub can_try: bool,
}

/// What the form sends.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Setting {
    pub host: String,
    pub port: serde_json::Value,
    pub security: String,
    #[serde(default)]
    pub account: Option<String>,
    /// Empty keeps the one kept, for the same account.
    #[serde(default)]
    pub password: Option<String>,
    /// `password`, or `xoauth2` for Gmail and Outlook. Left out keeps what
    /// the server already is, and a new server is a password.
    #[serde(default)]
    pub auth: Option<String>,
    #[serde(default)]
    pub provider: Option<String>,
    #[serde(default)]
    pub client_id: Option<String>,
    /// Empty keeps the one kept, with the refresh token, for the same account.
    #[serde(default)]
    pub client_secret: Option<String>,
    #[serde(default)]
    pub refresh_token: Option<String>,
    pub from: String,
    #[serde(default)]
    pub version: Option<i64>,
}

fn security_of(text: &str) -> Option<Security> {
    match text {
        "tls" => Some(Security::Tls),
        "starttls" => Some(Security::StartTls),
        "none" => Some(Security::None),
        _ => None,
    }
}

async fn row(handle: &Handle) -> Result<Option<Server>> {
    let mut found = handle
        .conn()
        .query(format!(
            "SELECT {FIELDS} FROM ONLY type::record('mail_server', 'the')"
        ))
        .await
        .map_err(AppError::from)?;
    found.take(0).map_err(AppError::from)
}

#[derive(Debug, Clone, Deserialize, SurrealValue)]
struct KeptPassword {
    sealed: String,
    key_id: String,
}

/// The password, opened, for the one connection that needs it. `None` when
/// there is none, or when it was sealed under another server's key (a
/// restore): the owner enters it again.
async fn password(handle: &Handle) -> Result<Option<String>> {
    let mut found = handle
        .conn()
        .query("SELECT sealed, key_id FROM ONLY type::record('mail_secret', 'the')")
        .await
        .map_err(AppError::from)?;
    let kept: Option<KeptPassword> = found.take(0).map_err(AppError::from)?;
    let (Some(kept), Some(key)) = (kept, crate::second_step::key()) else {
        return Ok(None);
    };
    if kept.key_id != key.id() {
        return Ok(None);
    }
    String::from_utf8(key.open(&kept.sealed)?)
        .map(Some)
        .map_err(|_| AppError::internal("mail.server_password_unreadable"))
}

/// Where a provider exchanges a refresh token. Anything else is not a grant
/// this server knows how to renew.
fn token_url(provider: Option<&str>) -> Option<&'static str> {
    match provider {
        Some("gmail") => Some(GMAIL_TOKEN),
        Some("outlook") => Some(OUTLOOK_TOKEN),
        _ => None,
    }
}

/// The sealed grant: the refresh token and the client secret, and the access
/// token they last bought, with when it stops working. Not `Debug`: a log
/// line must not be able to print it.
#[derive(Serialize, Deserialize)]
struct Grant {
    refresh: String,
    client_secret: String,
    access: String,
    expires_at: DateTime<Utc>,
}

fn still_valid(grant: &Grant, now: DateTime<Utc>) -> bool {
    !grant.access.is_empty() && grant.expires_at > now + TimeDelta::seconds(REFRESH_BEFORE)
}

/// The grant, opened. `None` when there is none, or when it was sealed under
/// another server's key. A blob that does not open is a clear error, so the
/// owner enters it again rather than a mail that waits.
async fn open_grant(handle: &Handle) -> Result<Option<(Grant, String)>> {
    let mut found = handle
        .conn()
        .query("SELECT sealed, key_id FROM ONLY type::record('mail_oauth', 'the')")
        .await
        .map_err(AppError::from)?;
    let kept: Option<KeptPassword> = found.take(0).map_err(AppError::from)?;
    let (Some(kept), Some(key)) = (kept, crate::second_step::key()) else {
        return Ok(None);
    };
    if kept.key_id != key.id() {
        return Ok(None);
    }
    let sealed = kept.sealed.clone();
    let opened = key.open(&kept.sealed)?;
    serde_json::from_slice(&opened)
        .map(|grant| Some((grant, sealed)))
        .map_err(|_| AppError::new("mail.oauth_unreadable"))
}

async fn save_grant(handle: &Handle, grant: &Grant, previous: &str) -> Result<()> {
    let key = crate::second_step::key()
        .ok_or_else(|| AppError::new("mail.server_no_key").on_field("refreshToken"))?;
    let bytes = serde_json::to_vec(grant).map_err(|_| AppError::new("mail.oauth_unreadable"))?;
    let sealed = key.seal(&bytes)?;
    // Only the seal this refresh opened. Another worker that stored a grant
    // in between keeps theirs, so a slower refresh cannot put the older
    // refresh token back.
    handle
        .guarded(
            "UPDATE type::record('mail_oauth', 'the') SET
                 sealed = $sealed, key_id = $key_id, set_at = time::now()
             WHERE sealed = $previous",
        )
        .bind("sealed", sealed)
        .bind("key_id", key.id().to_string())
        .bind("previous", previous.to_string())
        .run()
        .await?;
    Ok(())
}

/// What a token endpoint answered with, once it was a token.
struct Fresh {
    access: String,
    expires_in: i64,
    refresh: Option<String>,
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
    // A whole number of seconds. A fraction is not a time this server stores.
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

/// The access token, renewed when it is missing or within a minute of
/// expiring. A still-valid token does not call out. A grant the provider
/// answers `invalid_grant` for is `mail.oauth_revoked`, and the sealed
/// refresh token stays so the owner can replace it. `now` is the clock a
/// test moves.
pub async fn refresh_grant(
    handle: &Handle,
    egress: &crate::egress::Egress,
    now: DateTime<Utc>,
) -> Result<String> {
    let Some((mut grant, opened)) = open_grant(handle).await? else {
        return Err(AppError::new("mail.oauth_needs_grant"));
    };
    if still_valid(&grant, now) {
        return Ok(grant.access);
    }
    let server = row(handle)
        .await?
        .ok_or_else(|| AppError::new("mail.server_none"))?;
    let url = token_url(server.provider.as_deref())
        .ok_or_else(|| AppError::new("mail.oauth_bad_provider").on_field("provider"))?;
    let client_id = server
        .client_id
        .as_deref()
        .filter(|id| !id.is_empty())
        .ok_or_else(|| AppError::new("mail.oauth_needs_grant").on_field("clientId"))?;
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
            token_form(&grant.refresh, &grant.client_secret, client_id),
        )
        .await
        .map_err(|_| AppError::new("mail.oauth_not_refreshed"))?;
    let fresh = read_token(&answer)?;
    grant.access = fresh.access;
    if let Some(refresh) = fresh.refresh {
        grant.refresh = refresh;
    }
    // A week is as far ahead as a stored token reaches. Longer, and a clock
    // step would keep a dead token looking fresh.
    let seconds = fresh.expires_in.min(7 * 24 * 60 * 60);
    grant.expires_at = now + TimeDelta::seconds(seconds);
    let access = grant.access.clone();
    save_grant(handle, &grant, &opened).await?;
    Ok(access)
}

/// What was typed, or what was already kept, once trimmed. Empty is neither.
fn filled<'a>(asked: Option<&'a str>, kept: Option<&'a str>) -> Option<&'a str> {
    let asked = asked.map(str::trim).filter(|text| !text.is_empty());
    let kept = kept.map(str::trim).filter(|text| !text.is_empty());
    asked.or(kept)
}

fn offered() -> bool {
    offered_when(crate::mail::configured(), crate::mail::serves_many())
}

/// Whether an owner may enter a mail server: only where the operator named
/// none, on a server that serves one workspace.
fn offered_when(by_the_operator: bool, serves_many: bool) -> bool {
    !by_the_operator && !serves_many
}

pub async fn shown(handle: &Handle) -> Result<Shown> {
    let server = row(handle).await?;
    let oauth = server
        .as_ref()
        .is_some_and(|row| row.auth_kind() == "xoauth2");
    let by_the_operator = crate::mail::configured();
    Ok(Shown {
        can_try: by_the_operator || (offered() && server.is_some()),
        server,
        password_kept: !oauth && password(handle).await?.is_some(),
        grant_kept: oauth && open_grant(handle).await?.is_some(),
        can_keep_a_password: crate::second_step::key().is_some(),
        set_by_the_operator: by_the_operator,
        offered: offered(),
        operators_alone: !by_the_operator && crate::mail::serves_many(),
    })
}

/// The mailer the workspace's own server makes, when it is the one in use:
/// the operator named none, the server serves this workspace alone, and an
/// account's password or a still-valid access token can be opened here. A
/// grant that cannot be renewed is logged and is no mailer, so an invitation
/// and the outbox are not failed by it; the test mail says the code itself.
pub(crate) async fn in_use(handle: &Handle) -> Result<Option<Mailer>> {
    if !offered() {
        return Ok(None);
    }
    let Some(server) = row(handle).await? else {
        return Ok(None);
    };
    let Some(security) = security_of(&server.security) else {
        return Ok(None);
    };
    let port =
        u16::try_from(server.port).map_err(|_| AppError::internal("mail.server_bad_port"))?;
    let mailer = if server.auth_kind() == "xoauth2" {
        let Some(account) = server.account.as_deref() else {
            return Ok(None);
        };
        let token = match refresh_grant(handle, &crate::egress::current(), Utc::now()).await {
            Ok(token) => token,
            Err(err) => {
                tracing::error!(code = err.code, "the workspace's mail grant cannot be used");
                return Ok(None);
            }
        };
        Mailer::xoauth2(&Entered {
            host: &server.host,
            port,
            security,
            account: Some((account, token.as_str())),
            from: &server.from_address,
        })
    } else {
        let kept = match &server.account {
            Some(_) => match password(handle).await? {
                Some(kept) => Some(kept),
                None => return Ok(None),
            },
            None => None,
        };
        Mailer::entered(&Entered {
            host: &server.host,
            port,
            security,
            account: server.account.as_deref().zip(kept.as_deref()),
            from: &server.from_address,
        })
    };
    match mailer {
        Ok(mailer) => Ok(Some(mailer)),
        Err(err) => {
            tracing::error!(
                code = err.code,
                "the workspace's mail server cannot be used"
            );
            Ok(None)
        }
    }
}

/// The mail server a workspace's mail goes through now.
pub enum Through {
    /// The one the operator names (`XLARGE_SMTP_URL`).
    Operator,
    /// The one its owner entered.
    Own(Box<Mailer>),
}

/// Which mail server this workspace's mail goes through, if any: the
/// operator's first, else the one its owner entered.
pub async fn through(handle: &Handle) -> Result<Option<Through>> {
    if crate::mail::configured() {
        return Ok(Some(Through::Operator));
    }
    Ok(in_use(handle)
        .await?
        .map(|mailer| Through::Own(Box::new(mailer))))
}

/// A person's own mail — a sign-in code, an invitation — sent at once and in
/// the background, through the mail server the workspace's mail goes through,
/// so the answer at the door takes as long for an address that exists as for
/// one that does not. Outside the outbox: a queue behind a limit would keep
/// somebody at the door.
pub fn send_later(through: Through, to: String, subject: String, body: String) {
    tokio::spawn(async move {
        let own = match &through {
            Through::Operator => None,
            Through::Own(mailer) => Some(mailer.as_ref()),
        };
        if let Err(err) = crate::mail::send_through(own, &to, &subject, body).await {
            tracing::error!(code = err.code, "a message was not sent");
        }
    });
}

/// A host name or an address, as a person types one: no scheme, no path, no
/// port, nothing else.
fn a_host(host: &str) -> bool {
    !host.is_empty()
        && host.len() <= 253
        && !host.starts_with(['.', '-'])
        && host
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-')
}

/// Enter the workspace's mail server, or change it. Answers it as the screen
/// is shown it.
pub async fn set(handle: &Handle, asked: Setting) -> Result<Shown> {
    if crate::mail::configured() {
        return Err(AppError::new("mail.server_by_the_operator"));
    }
    if crate::mail::serves_many() {
        return Err(AppError::new("mail.server_not_here"));
    }
    let host = asked.host.trim().to_ascii_lowercase();
    if !a_host(&host) {
        return Err(AppError::new("mail.server_bad_host").on_field("host"));
    }
    let port = match &asked.port {
        serde_json::Value::Number(number) => number.as_i64(),
        serde_json::Value::String(text) => text.trim().parse::<i64>().ok(),
        _ => None,
    }
    .and_then(|port| u16::try_from(port).ok())
    .filter(|port| *port > 0)
    .ok_or_else(|| AppError::new("mail.server_bad_port").on_field("port"))?;
    let security = security_of(asked.security.trim())
        .ok_or_else(|| AppError::new("mail.server_bad_security").on_field("security"))?;
    let account = asked
        .account
        .as_deref()
        .map(str::trim)
        .filter(|account| !account.is_empty())
        .map(str::to_string);
    if account
        .as_deref()
        .is_some_and(|account| account.chars().count() > 200)
    {
        return Err(AppError::new("mail.server_bad_account").on_field("account"));
    }
    let from = asked.from.trim().to_string();
    if from.parse::<lettre::message::Mailbox>().is_err()
        || !from.contains('@')
        || from.contains('<')
    {
        return Err(AppError::new("field.not_an_email").on_field("from"));
    }

    let previous = row(handle).await?;
    let auth = match asked
        .auth
        .as_deref()
        .map(str::trim)
        .filter(|auth| !auth.is_empty())
    {
        Some("xoauth2") => "xoauth2",
        Some("password") => "password",
        Some(_) => return Err(AppError::new("mail.server_bad_auth").on_field("auth")),
        None => previous
            .as_ref()
            .map(Server::auth_kind)
            .unwrap_or("password"),
    };

    // A password and a grant are not kept together. Entering one deletes the
    // other. Leaving both secret boxes empty keeps the one already sealed,
    // for the same account.
    let (provider, client_id, sealed, keeps, grant, keeps_grant) = if auth == "xoauth2" {
        seal_grant(
            handle,
            &asked,
            previous.as_ref(),
            &host,
            security,
            account.as_deref(),
        )
        .await?
    } else if security == Security::None && (account.is_some() || !crate::mail::this_machine(&host))
    {
        // A password in the clear is refused everywhere. With no account,
        // cleartext is refused unless the host is this machine, as a mailbox is.
        return Err(AppError::new("mail.server_in_the_clear").on_field("security"));
    } else {
        let sealed = seal_password(handle, &asked, previous.as_ref(), account.as_deref()).await?;
        (None, None, sealed, account.is_some(), None, false)
    };

    // One row, read and written in one statement at the version the screen
    // was shown: two owners saving at once write the same record, and the
    // second finds the version moved.
    let (sealed, key_id) = sealed.unzip();
    let (grant, grant_key) = grant.unzip();
    handle
        .guarded(
            "LET $was = type::record('mail_server', 'the').*;
             IF $was.version != ($version ?? NONE) {
                 THROW '{\"code\":\"mail.server_stale\",\"field\":\"version\"}'
             };
             UPSERT type::record('mail_server', 'the') SET
                 host = $host, port = $port, security = $security, account = $account ?? NONE,
                 from_address = $from, auth = $how, provider = $provider ?? NONE,
                 client_id = $client_id ?? NONE,
                 set_at = time::now(), version = ($was.version ?? 0) + 1;
             IF $sealed != NONE AND $sealed != NULL {
                 UPSERT type::record('mail_secret', 'the') SET
                     sealed = $sealed, key_id = $key_id, set_at = time::now()
             };
             IF $keeps = false { DELETE type::record('mail_secret', 'the') };
             IF $grant != NONE AND $grant != NULL {
                 UPSERT type::record('mail_oauth', 'the') SET
                     sealed = $grant, key_id = $grant_key, set_at = time::now()
             };
             IF $keeps_grant = false { DELETE type::record('mail_oauth', 'the') };",
        )
        .bind("version", asked.version)
        .bind("host", &host)
        .bind("port", i64::from(port))
        .bind(
            "security",
            match security {
                Security::Tls => "tls",
                Security::StartTls => "starttls",
                Security::None => "none",
            },
        )
        .bind("account", account.clone())
        .bind("from", &from)
        .bind("how", auth)
        .bind("provider", provider)
        .bind("client_id", client_id)
        .bind("sealed", sealed)
        .bind("key_id", key_id)
        .bind("keeps", keeps)
        .bind("grant", grant)
        .bind("grant_key", grant_key)
        .bind("keeps_grant", keeps_grant)
        .run()
        .await?;
    shown(handle).await
}

/// A new password, or none when the kept one still belongs to this account.
async fn seal_password(
    handle: &Handle,
    asked: &Setting,
    previous: Option<&Server>,
    account: Option<&str>,
) -> Result<Option<(String, String)>> {
    let typed = asked
        .password
        .as_deref()
        .filter(|password| !password.is_empty());
    match (account, typed) {
        (None, _) => Ok(None),
        (Some(_), Some(typed)) => {
            if typed.chars().count() > 500 {
                return Err(AppError::new("mail.server_bad_password").on_field("password"));
            }
            let key = crate::second_step::key()
                .ok_or_else(|| AppError::new("mail.server_no_key").on_field("password"))?;
            Ok(Some((key.seal(typed.as_bytes())?, key.id().to_string())))
        }
        (Some(account), None) => {
            let same = previous.is_some_and(|was| was.account.as_deref() == Some(account));
            if !same || password(handle).await?.is_none() {
                return Err(AppError::new("mail.server_needs_password").on_field("password"));
            }
            Ok(None)
        }
    }
}

/// A new grant, sealed, or none when the kept one still belongs to this
/// account, provider and client id. The password row is not kept.
async fn seal_grant(
    handle: &Handle,
    asked: &Setting,
    previous: Option<&Server>,
    host: &str,
    security: Security,
    account: Option<&str>,
) -> Result<(
    Option<String>,
    Option<String>,
    Option<(String, String)>,
    bool,
    Option<(String, String)>,
    bool,
)> {
    let Some(account) = account else {
        return Err(AppError::new("mail.oauth_needs_grant").on_field("account"));
    };
    if security == Security::None && !crate::mail::this_machine(host) {
        return Err(AppError::new("mail.server_in_the_clear").on_field("security"));
    }
    let provider = filled(
        asked.provider.as_deref(),
        previous.and_then(|was| was.provider.as_deref()),
    )
    .map(str::to_ascii_lowercase);
    let provider = provider
        .filter(|provider| token_url(Some(provider.as_str())).is_some())
        .ok_or_else(|| AppError::new("mail.oauth_bad_provider").on_field("provider"))?;
    let client_id = filled(
        asked.client_id.as_deref(),
        previous.and_then(|was| was.client_id.as_deref()),
    )
    .map(str::to_string)
    .ok_or_else(|| AppError::new("mail.oauth_needs_grant").on_field("clientId"))?;
    if client_id.chars().count() > 4000 {
        return Err(AppError::new("mail.oauth_too_long").on_field("clientId"));
    }
    let refresh = filled(asked.refresh_token.as_deref(), None);
    let secret = filled(asked.client_secret.as_deref(), None);
    let grant = match (refresh, secret) {
        (Some(refresh), Some(secret)) => {
            if refresh.chars().count() > 4000 || secret.chars().count() > 4000 {
                return Err(AppError::new("mail.oauth_too_long").on_field("refreshToken"));
            }
            let key = crate::second_step::key()
                .ok_or_else(|| AppError::new("mail.server_no_key").on_field("refreshToken"))?;
            let body = Grant {
                refresh: refresh.to_string(),
                client_secret: secret.to_string(),
                access: String::new(),
                expires_at: DateTime::<Utc>::UNIX_EPOCH,
            };
            let bytes =
                serde_json::to_vec(&body).map_err(|_| AppError::new("mail.oauth_unreadable"))?;
            Some((key.seal(&bytes)?, key.id().to_string()))
        }
        (None, None) => {
            let same = previous.is_some_and(|was| {
                was.auth_kind() == "xoauth2"
                    && was.account.as_deref() == Some(account)
                    && was.provider.as_deref() == Some(provider.as_str())
                    && was.client_id.as_deref() == Some(client_id.as_str())
            });
            if !same || open_grant(handle).await?.is_none() {
                return Err(AppError::new("mail.oauth_needs_grant").on_field("refreshToken"));
            }
            None
        }
        _ => return Err(AppError::new("mail.oauth_needs_grant").on_field("refreshToken")),
    };
    Ok((Some(provider), Some(client_id), None, false, grant, true))
}

/// Take the workspace's mail server away, with its password or its grant.
/// Mail waits until there is a server again.
pub async fn remove(handle: &Handle) -> Result<Shown> {
    handle
        .guarded(
            "DELETE type::record('mail_server', 'the');
             DELETE type::record('mail_secret', 'the');
             DELETE type::record('mail_oauth', 'the');",
        )
        .run()
        .await?;
    shown(handle).await
}

/// What a test mail found.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Tried {
    pub code: String,
    pub params: serde_json::Value,
}

/// Send the person asking a test mail, through the server the workspace's
/// mail goes through: the operator's, else the one entered here. At once and
/// outside the outbox, since a person waits for the answer; what the mail
/// server said is the answer, its code and never its words.
pub async fn try_it(ctx: &Ctx) -> Result<Tried> {
    try_with(ctx, &crate::egress::current(), Utc::now()).await
}

/// The test mail, through `egress` at `now`. The action uses the real client
/// and the real clock. A test passes its own, so a token about to expire is
/// renewed without waiting and without the network. A revoked grant is the
/// error, and no mail is sent.
pub async fn try_with(
    ctx: &Ctx,
    egress: &crate::egress::Egress,
    now: DateTime<Utc>,
) -> Result<Tried> {
    // The person asking, by their account: the address is read where it is
    // kept, not carried with whoever holds the session.
    let mut found = ctx
        .handle()
        .conn()
        .query("SELECT VALUE email FROM ONLY type::record('app_user', $id)")
        .bind(("id", ctx.actor().to_string()))
        .await
        .map_err(AppError::from)?;
    let to: Option<String> = found.take(0).map_err(AppError::from)?;
    let Some(to) = to.filter(|to| !to.is_empty()) else {
        return Err(AppError::new("mail.server_no_address"));
    };
    // Renew first, so a revoked grant is this error and not a mail that
    // waits. A still-valid token does not call out. The send below then
    // finds the token still valid and does not call out again.
    if offered() && !crate::mail::configured() {
        let oauth = row(ctx.handle())
            .await?
            .is_some_and(|server| server.auth_kind() == "xoauth2");
        if oauth {
            refresh_grant(ctx.handle(), egress, now).await?;
        }
    }
    let Some(through) = through(ctx.handle()).await? else {
        return Err(AppError::new("mail.server_none"));
    };
    let workspace = crate::outgoing::sender(ctx).await?.0;
    let letter = Letter {
        from_name: workspace.clone(),
        reply_to: None,
        to: to.clone(),
        subject: crate::i18n::in_every_language("mail.try.subject", &[]),
        body: crate::i18n::in_every_language("mail.try.body", &[("workspace", &workspace)]),
        files: Vec::new(),
    };
    let own = match &through {
        Through::Operator => None,
        Through::Own(mailer) => Some(mailer.as_ref()),
    };
    match crate::mail::deliver(own, &letter).await {
        Answer::Taken => Ok(Tried {
            code: "mail.server_tried".into(),
            params: serde_json::json!({ "address": to }),
        }),
        // An account the server would not sign in is the owner's to correct,
        // not a server that is down.
        Answer::Later(why) if why.starts_with(crate::mail::NOT_SIGNED_IN) => {
            Err(AppError::new("mail.server_refused").with("why", why))
        }
        Answer::Later(why) => Err(AppError::new("mail.server_not_reached").with("why", why)),
        Answer::Never { why, .. } => Err(AppError::new("mail.server_refused").with("why", why)),
    }
}

/// The mail server's screen's actions (spec 076).
pub fn definitions() -> Vec<crate::registry::ActionDef> {
    use crate::registry::{ActionDef, ActionKind};
    vec![
        ActionDef {
            name: "mail.server",
            permission: ADMIN,
            kind: ActionKind::Read,
            confirm: false,
            script_safe: false,
            summary: "The mail server the workspace's mail goes through, entered by its owner on a server of their own, and whether the operator named one; never its password",
            personal: &[],
            handler: |ctx, _input| {
                Box::pin(async move {
                    serde_json::to_value(shown(ctx.handle()).await?)
                        .map_err(|_| AppError::internal("action.bad_output"))
                })
            },
        },
        ActionDef {
            name: "mail.set_server",
            permission: ADMIN,
            kind: ActionKind::Write,
            confirm: false,
            script_safe: false,
            summary: "Enter the workspace's mail server, or change it: where it is, how it is encrypted, the account and its password, and the address mail comes from",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    if let Some(server) = row(ctx.handle()).await? {
                        ctx.remember(&server);
                    }
                    let asked: Setting = crate::wire::read(input)?;
                    serde_json::to_value(set(ctx.handle(), asked).await?)
                        .map_err(|_| AppError::internal("action.bad_output"))
                })
            },
        },
        ActionDef {
            name: "mail.remove_server",
            permission: ADMIN,
            kind: ActionKind::Write,
            confirm: true,
            script_safe: false,
            summary: "Take the workspace's mail server away, with its password; mail waits until there is one again",
            personal: &[],
            handler: |ctx, _input| {
                Box::pin(async move {
                    if let Some(server) = row(ctx.handle()).await? {
                        ctx.remember(&server);
                    }
                    serde_json::to_value(remove(ctx.handle()).await?)
                        .map_err(|_| AppError::internal("action.bad_output"))
                })
            },
        },
        ActionDef {
            name: "mail.try_server",
            permission: ADMIN,
            kind: ActionKind::Write,
            confirm: false,
            script_safe: false,
            summary: "Send yourself a test mail through the mail server the workspace's mail goes through, and say what it answered",
            personal: &["address"],
            handler: |ctx, _input| {
                Box::pin(async move {
                    let tried = try_it(&ctx).await?;
                    Ok(serde_json::json!({ "code": tried.code, "params": tried.params }))
                })
            },
        },
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The hosted service's mail server is its operator's alone: a server a
    /// workspace named would be reached from inside the operator's network.
    #[test]
    fn a_mail_server_is_entered_only_on_a_server_of_one_s_own() {
        assert!(offered_when(false, false));
        assert!(!offered_when(true, false), "the operator's comes first");
        assert!(!offered_when(false, true), "never on the hosted service");
        assert!(!offered_when(true, true));
    }

    #[test]
    fn the_token_address_is_the_providers() {
        assert_eq!(token_url(Some("gmail")), Some(GMAIL_TOKEN));
        assert_eq!(token_url(Some("outlook")), Some(OUTLOOK_TOKEN));
        assert_eq!(token_url(Some("other")), None);
        assert_eq!(token_url(None), None);
    }

    #[test]
    fn a_host_is_a_name_and_nothing_else() {
        assert!(a_host("smtp.example.com"));
        assert!(a_host("192.168.1.20"));
        assert!(!a_host("smtp://smtp.example.com"));
        assert!(!a_host("smtp.example.com:587"));
        assert!(!a_host("smtp.example.com/x"));
        assert!(!a_host("-smtp"));
        assert!(!a_host(""));
        assert!(!a_host("mail server"));
    }
}
