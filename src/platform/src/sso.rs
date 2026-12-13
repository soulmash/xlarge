//! Single sign-on for a workspace (spec 074): its people sign in with their
//! company's own account, at any OpenID Connect provider — Google Workspace,
//! Microsoft Entra ID, a Keycloak of their own.
//!
//! The owner connects one provider: its issuer, the client id and secret the
//! provider gave them, a name for the button and the e-mail domains it may
//! sign in. The provider's published configuration is read once, then, and
//! kept. The secret is sealed under the server's sealing key (spec 035) in a
//! table no takeout carries, and nothing ever answers it back.
//!
//! A sign-in is the authorization code flow with PKCE (S256), a `state` spent
//! once within ten minutes and a `nonce`. Until it comes back, it is kept by
//! the tab that started it, sealed under the server's key, and nowhere else:
//! starting one writes nothing, and only that tab can finish it. The ID token is checked against the
//! provider's published keys, the algorithm taken from the key and never from
//! the token; its issuer, audience, times, nonce and `email_verified`; and the
//! address must be an allowed domain's and an account this workspace already
//! has. Nobody is made by signing in. The first sign-in binds the account to
//! the provider's subject, and from then on that subject, and no address,
//! opens it (the company's condition 2).
//!
//! Every call to the provider goes through the egress check (`egress.rs`):
//! `https` only, the name resolved once and every address it gives refused
//! when it points inside, the connection made to the address checked, no
//! redirect followed, a time limit and a size limit (condition 1). The browser
//! only ever returns to the workspace's own address, which the product says
//! and no request does.
//!
//! The secret, the code, the tokens and the provider's answer are never
//! logged, written to the chain, answered to a client or carried in a takeout.

pub mod fake;

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

use base64::Engine;
use chrono::{DateTime, Duration, Utc};
use jsonwebtoken::jwk::{AlgorithmParameters, EllipticCurve, Jwk, KeyAlgorithm, PublicKeyUse};
use jsonwebtoken::{Algorithm, DecodingKey, Validation};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use surrealdb::types::SurrealValue;

use crate::db::{Handle, TenantId};
use crate::egress::Egress;
use crate::error::{AppError, Result};
use crate::identity::{self, Opened};
use crate::registry::{ActionDef, ActionKind};

/// Where the provider sends the browser back to, under the workspace's own
/// address. The client reads the code and the `state` there.
pub const RETURN_PATH: &str = "/sso";
/// How long a sign-in may take between leaving for the provider and coming
/// back.
pub const FLOW_MINUTES: i64 = 10;
/// How far the provider's clock may be from this server's, either way.
pub const LEEWAY_SECONDS: i64 = 120;
/// How long the provider's keys are used before they are asked for again.
pub const KEYS_FRESH_MINUTES: i64 = 60;
/// How often, at the most, the provider is asked for its keys: for a key it
/// did not have a moment ago, or when the ones kept are old (condition 4).
pub const ASK_EVERY_MINUTES: i64 = 1;
/// How long keys fetched once still open a sign-in while the provider does
/// not answer; after that, nothing is signed in with them (condition 4).
pub const KEYS_OUTLIVE_HOURS: i64 = 24;
/// The most domains one provider may sign in.
pub const MOST_DOMAINS: usize = 20;

/// What the product says about single sign-on, once at boot (the door, from
/// the product it serves).
#[derive(Clone, Copy)]
pub struct Served {
    /// The workspace's own address, `https://acme.lab.example`, which the
    /// provider sends the browser back to; `None` where the server does not
    /// know it, and then no single sign-on is offered.
    pub returns_to: fn(&TenantId) -> Option<String>,
}

static SERVED: OnceLock<Served> = OnceLock::new();

/// Say it. Once: a second call is ignored, so every test fixture may say it.
pub fn serve(served: Served) {
    let _ = SERVED.set(served);
}

/// The address the provider sends the browser back to, for this workspace.
pub fn return_address(tenant: &TenantId) -> Option<String> {
    let base = SERVED
        .get()
        .and_then(|served| (served.returns_to)(tenant))?;
    let base = base.trim().trim_end_matches('/');
    if base.is_empty() {
        return None;
    }
    Some([base, RETURN_PATH].concat())
}

/// A refusal at the door, by the check that refused it. The person is told
/// the same thing whichever it was (`auth.single_sign_on_refused`); the log
/// and the chain say which, and never the token.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Refused(pub &'static str);

impl Refused {
    pub fn check(self) -> &'static str {
        self.0
    }
}

impl From<Refused> for AppError {
    fn from(_: Refused) -> Self {
        AppError::unauthorized("auth.single_sign_on_refused")
    }
}

fn refused(check: &'static str) -> Refused {
    tracing::info!(check, "a single sign-on was refused");
    Refused(check)
}

// ─────────────────────────── the owner's provider ───────────────────────────

#[derive(Debug, Clone, Deserialize, SurrealValue)]
struct Row {
    issuer: String,
    client_id: String,
    name: String,
    domains: Vec<String>,
    authorization_endpoint: String,
    token_endpoint: String,
    jwks_uri: String,
    auth_method: String,
    connected_at: DateTime<Utc>,
    version: i64,
}

/// The provider as a screen is shown it: never the secret, only whether one
/// is kept that this server can open.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Provider {
    pub issuer: String,
    pub client_id: String,
    pub name: String,
    /// The domains, as the owner writes them: `acme.com, acme.co.uk`.
    pub domains: String,
    pub authorization_endpoint: String,
    pub token_endpoint: String,
    pub jwks_uri: String,
    pub connected_at: DateTime<Utc>,
    pub version: i64,
}

/// What `identity.single_sign_on` answers.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Shown {
    pub provider: Option<Provider>,
    /// A secret is kept, and this server can open it.
    pub secret_set: bool,
    /// The server has a sealing key, so a secret can be kept at all.
    pub can_keep_a_secret: bool,
    /// What the owner gives the provider as the address to come back to,
    /// when the server knows it.
    pub return_address: Option<String>,
}

const ROW_FIELDS: &str = "issuer, client_id, name, domains, authorization_endpoint, \
     token_endpoint, jwks_uri, auth_method, connected_at, version";

async fn row(handle: &Handle) -> Result<Option<Row>> {
    let mut found = handle
        .conn()
        .query(format!(
            "SELECT {ROW_FIELDS} FROM type::record('sso_provider', 'the')"
        ))
        .await
        .map_err(AppError::from)?;
    found.take(0).map_err(AppError::from)
}

#[derive(Debug, Clone, Deserialize, SurrealValue)]
struct KeptSecret {
    sealed: String,
    key_id: String,
}

/// The client secret, opened, for the one call that needs it. `None` when
/// there is none, or when it was sealed under another server's key (a
/// restore): the owner enters it again.
async fn secret(handle: &Handle) -> Result<Option<String>> {
    let mut found = handle
        .conn()
        .query("SELECT sealed, key_id FROM type::record('sso_secret', 'the')")
        .await
        .map_err(AppError::from)?;
    let kept: Option<KeptSecret> = found.take(0).map_err(AppError::from)?;
    let (Some(kept), Some(key)) = (kept, crate::second_step::key()) else {
        return Ok(None);
    };
    if kept.key_id != key.id() {
        return Ok(None);
    }
    String::from_utf8(key.open(&kept.sealed)?)
        .map(Some)
        .map_err(|_| AppError::internal("identity.sso_secret_unreadable"))
}

pub async fn shown(handle: &Handle, tenant: &TenantId) -> Result<Shown> {
    let provider = row(handle).await?.map(|row| Provider {
        domains: row.domains.join(", "),
        issuer: row.issuer,
        client_id: row.client_id,
        name: row.name,
        authorization_endpoint: row.authorization_endpoint,
        token_endpoint: row.token_endpoint,
        jwks_uri: row.jwks_uri,
        connected_at: row.connected_at,
        version: row.version,
    });
    Ok(Shown {
        provider,
        secret_set: secret(handle).await?.is_some(),
        can_keep_a_secret: crate::second_step::key().is_some(),
        return_address: return_address(tenant),
    })
}

/// The button's name, for the sign-in screen: only where a sign-in could
/// finish — a provider connected, its secret one this server opens, and an
/// address to come back to.
pub async fn offered(handle: &Handle, tenant: &TenantId) -> Result<Option<String>> {
    let Some(row) = row(handle).await? else {
        return Ok(None);
    };
    if return_address(tenant).is_none() || secret(handle).await?.is_none() {
        return Ok(None);
    }
    Ok(Some(row.name))
}

/// What an owner sends to connect a provider, or to change it.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Connecting {
    issuer: String,
    client_id: String,
    /// Named so the registry's redaction hides it from every hook and from
    /// the chain (`registry::SECRETS`).
    #[serde(default)]
    client_secret: Option<String>,
    name: String,
    domains: String,
    #[serde(default)]
    version: Option<i64>,
}

/// The provider's published configuration, as much of it as is used.
#[derive(Debug, Deserialize)]
struct Discovered {
    issuer: String,
    authorization_endpoint: String,
    token_endpoint: String,
    jwks_uri: String,
    #[serde(default)]
    token_endpoint_auth_methods_supported: Option<Vec<String>>,
}

/// The domains an owner wrote, each checked: `acme.com, acme.co.uk`.
fn domains_of(written: &str) -> Result<Vec<String>> {
    let wrong = |domain: &str| {
        AppError::new("identity.sso_bad_domain")
            .with("domain", domain)
            .on_field("domains")
    };
    let mut domains: Vec<String> = Vec::new();
    for domain in written
        .split(|c: char| c == ',' || c == ';' || c.is_whitespace())
        .map(|domain| domain.trim().trim_start_matches('@').to_lowercase())
        .filter(|domain| !domain.is_empty())
    {
        let labels: Vec<&str> = domain.split('.').collect();
        let fits = domain.len() <= 253
            && labels.len() >= 2
            && labels.iter().all(|label| {
                (1..=63).contains(&label.len())
                    && !label.starts_with('-')
                    && !label.ends_with('-')
                    && label
                        .chars()
                        .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
            });
        if !fits {
            return Err(wrong(&domain));
        }
        if !domains.contains(&domain) {
            domains.push(domain);
        }
    }
    if domains.is_empty() {
        return Err(AppError::new("identity.sso_no_domain").on_field("domains"));
    }
    if domains.len() > MOST_DOMAINS {
        return Err(AppError::new("identity.sso_too_many_domains")
            .with("most", MOST_DOMAINS)
            .on_field("domains"));
    }
    Ok(domains)
}

/// Read the provider's published configuration, through the egress check.
async fn discover(egress: &Egress, issuer: &str) -> Result<Discovered> {
    let not_read = || AppError::new("identity.sso_not_discovered").on_field("issuer");
    let url = [
        issuer.trim_end_matches('/'),
        "/.well-known/openid-configuration",
    ]
    .concat();
    let answer = egress
        .call(
            "GET",
            &url,
            vec![("accept".into(), "application/json".into())],
            Vec::new(),
        )
        .await
        .map_err(|err| err.on_field("issuer"))?;
    if answer.status != 200 {
        tracing::info!(
            status = answer.status,
            "a provider's configuration was not served"
        );
        return Err(not_read());
    }
    let found: Discovered = serde_json::from_slice(&answer.body).map_err(|_| not_read())?;
    // The document names the issuer it is for, and it is the one the owner
    // typed, character for character (OpenID Connect Discovery 4.3).
    if found.issuer != issuer {
        return Err(AppError::new("identity.sso_issuer_differs")
            .with("found", found.issuer)
            .on_field("issuer"));
    }
    for endpoint in [
        &found.authorization_endpoint,
        &found.token_endpoint,
        &found.jwks_uri,
    ] {
        crate::egress::check_https(endpoint).map_err(|err| err.on_field("issuer"))?;
    }
    Ok(found)
}

/// Connect the workspace's provider, or change it. Answers it as a screen is
/// shown it.
async fn connect(handle: &Handle, tenant: &TenantId, asked: Connecting) -> Result<Shown> {
    let key = crate::second_step::key().ok_or_else(|| AppError::new("identity.sso_no_key"))?;
    if return_address(tenant).is_none() {
        return Err(AppError::new("identity.sso_no_address"));
    }
    let issuer = asked.issuer.trim().to_string();
    crate::egress::check_https(&issuer).map_err(|err| err.on_field("issuer"))?;
    let client_id = asked.client_id.trim().to_string();
    if client_id.is_empty() || client_id.len() > 200 || client_id.contains(char::is_whitespace) {
        return Err(AppError::new("identity.sso_bad_client_id").on_field("clientId"));
    }
    let name = asked.name.trim().to_string();
    if name.is_empty() || name.chars().count() > 40 {
        return Err(AppError::new("identity.sso_bad_name")
            .with("most", 40)
            .on_field("name"));
    }
    let domains = domains_of(&asked.domains)?;

    let previous = row(handle).await?;
    // Another provider, or another client at it, is a new trust: its secret
    // is given again, and the accounts bound to the old one are let go.
    let same_client = previous
        .as_ref()
        .is_some_and(|row| row.issuer == issuer && row.client_id == client_id);
    let sealed = match asked.client_secret.as_deref().map(str::trim) {
        Some(secret) if !secret.is_empty() => {
            if secret.len() > 500 || secret.contains(char::is_whitespace) {
                return Err(AppError::new("identity.sso_bad_secret").on_field("clientSecret"));
            }
            Some(key.seal(secret.as_bytes())?)
        }
        _ => {
            if !same_client || secret(handle).await?.is_none() {
                return Err(AppError::new("identity.sso_needs_secret").on_field("clientSecret"));
            }
            None
        }
    };

    let found = discover(&crate::egress::current(), &issuer).await?;
    let methods = found
        .token_endpoint_auth_methods_supported
        .unwrap_or_default();
    // The standard's default is `basic`; a provider that lists only `post`
    // is spoken to that way.
    let auth_method = if !methods.is_empty()
        && !methods.iter().any(|m| m == "client_secret_basic")
        && methods.iter().any(|m| m == "client_secret_post")
    {
        "post"
    } else {
        "basic"
    };

    handle
        .guarded(
            "LET $was = type::record('sso_provider', 'the').*;
             IF $was != NONE AND $version != $was.version {
                 THROW '{\"code\":\"identity.sso_stale\",\"field\":\"version\"}'
             };
             UPSERT type::record('sso_provider', 'the') SET
                 issuer = $issuer, client_id = $client_id, name = $name, domains = $domains,
                 authorization_endpoint = $authorization_at, token_endpoint = $token_at,
                 jwks_uri = $jwks_at, auth_method = $method, connected_at = time::now(),
                 version = ($was.version ?? 0) + 1;
             IF $sealed {
                 UPSERT type::record('sso_secret', 'the') SET
                     sealed = $sealed, key_id = $key_id, set_at = time::now()
             };
             IF $same = false { DELETE sso_binding };",
        )
        .bind("version", asked.version)
        .bind("issuer", &issuer)
        .bind("client_id", &client_id)
        .bind("name", &name)
        .bind("domains", &domains)
        // `$token` is the database's own name, which a query cannot bind.
        .bind("authorization_at", &found.authorization_endpoint)
        .bind("token_at", &found.token_endpoint)
        .bind("jwks_at", &found.jwks_uri)
        .bind("method", auth_method)
        .bind("sealed", sealed)
        .bind("key_id", key.id())
        .bind("same", same_client)
        .run()
        .await?;
    shown(handle, tenant).await
}

/// Take the provider away, with its secret and every account's binding to
/// it. Passwords and codes still open the workspace, as they did all along
/// (spec 074, question 2).
async fn disconnect(handle: &Handle, tenant: &TenantId) -> Result<Shown> {
    handle
        .guarded(
            "DELETE type::record('sso_provider', 'the');
             DELETE type::record('sso_secret', 'the');
             DELETE sso_binding;",
        )
        .run()
        .await?;
    shown(handle, tenant).await
}

// ─────────────────────────── a sign-in ───────────────────────────

/// Random bytes as base64url, which is what `state`, `nonce` and a PKCE
/// verifier are written in.
fn random_text(bytes: usize) -> String {
    let mut drawn = vec![0u8; bytes];
    getrandom::fill(&mut drawn).expect("the operating system has a random source");
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(drawn)
}

fn digest(text: &str) -> String {
    hex::encode(Sha256::digest(text.as_bytes()))
}

/// A sign-in on its way to the provider: the address the browser goes to,
/// and the flow the tab that started it keeps until it comes back.
#[derive(Debug, Clone)]
pub struct Started {
    pub url: String,
    /// The `state`, `nonce`, PKCE verifier, workspace and end of this
    /// sign-in, sealed under the server's key. Nothing is written for a
    /// sign-in until it comes back, so a stranger starting a thousand writes
    /// nothing; and only the tab that started it can finish it, so a link
    /// carrying somebody else's code and `state` signs nobody in as them (a
    /// login CSRF, found by the security review of this spec).
    pub flow: String,
}

/// What a flow holds, sealed.
#[derive(Debug, Serialize, Deserialize)]
struct Flow {
    tenant: String,
    state: String,
    nonce: String,
    verifier: String,
    /// Its end, in seconds since 1970.
    until: i64,
}

/// The address the browser goes to: the provider's, with the request in it;
/// and the flow its tab keeps.
pub async fn start(
    handle: &Handle,
    tenant: &TenantId,
    now: DateTime<Utc>,
) -> std::result::Result<Started, Refused> {
    let Some(row) = row(handle).await.map_err(|_| refused("provider"))? else {
        return Err(refused("no_provider"));
    };
    let returns_to = return_address(tenant).ok_or_else(|| refused("no_address"))?;
    let key = crate::second_step::key().ok_or_else(|| refused("no_key"))?;
    if secret(handle).await.ok().flatten().is_none() {
        return Err(refused("no_secret"));
    }
    let flow = Flow {
        tenant: tenant.as_str().to_string(),
        state: random_text(32),
        nonce: random_text(32),
        verifier: random_text(32),
        until: (now + Duration::minutes(FLOW_MINUTES)).timestamp(),
    };
    let challenge = base64::engine::general_purpose::URL_SAFE_NO_PAD
        .encode(Sha256::digest(flow.verifier.as_bytes()));
    let mut url =
        reqwest::Url::parse(&row.authorization_endpoint).map_err(|_| refused("provider"))?;
    url.query_pairs_mut()
        .append_pair("response_type", "code")
        .append_pair("client_id", &row.client_id)
        .append_pair("redirect_uri", &returns_to)
        .append_pair("scope", "openid email profile")
        .append_pair("state", &flow.state)
        .append_pair("nonce", &flow.nonce)
        .append_pair("code_challenge", &challenge)
        .append_pair("code_challenge_method", "S256");
    let sealed = serde_json::to_vec(&flow)
        .map_err(|_| refused("not_sealed"))
        .and_then(|bytes| key.seal(&bytes).map_err(|_| refused("not_sealed")))?;
    Ok(Started {
        url: url.to_string(),
        flow: sealed,
    })
}

/// The flow a tab brought back, opened and checked against the workspace, the
/// `state` the provider sent back and the clock; then spent, once.
async fn spent(
    handle: &Handle,
    tenant: &TenantId,
    sealed: &str,
    state: &str,
    now: DateTime<Utc>,
) -> std::result::Result<Flow, Refused> {
    let key = crate::second_step::key().ok_or_else(|| refused("no_key"))?;
    let flow: Flow = key
        .open(sealed)
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .ok_or_else(|| refused("flow"))?;
    // Another workspace's flow, or another sign-in's `state` — a link that
    // carries somebody else's — finishes nothing here.
    if flow.tenant != tenant.as_str()
        || !crate::egress::same(flow.state.as_bytes(), state.as_bytes())
    {
        return Err(refused("flow"));
    }
    if flow.until <= now.timestamp() {
        return Err(refused("flow_expired"));
    }
    // Spent in one statement on a record keyed by the `state`'s digest,
    // before anything is asked of the provider: a second request with it is
    // refused by the record that is already there, and one at the same
    // instant loses to the first.
    let until = DateTime::from_timestamp(flow.until, 0).ok_or_else(|| refused("flow"))?;
    handle
        .conn()
        .query("CREATE type::record('sso_spent', $id) SET expires_at = $until")
        .bind(("id", digest(state)))
        .bind(("until", until))
        .await
        .and_then(|response| response.check())
        .map_err(|_| refused("state"))?;
    Ok(flow)
}

/// What the provider answered at its token endpoint, as much as is used.
#[derive(Deserialize)]
struct Tokens {
    id_token: String,
}

/// The claims of an ID token that are read.
#[derive(Debug, Deserialize)]
struct Claims {
    iss: String,
    sub: String,
    aud: Audience,
    #[serde(default)]
    azp: Option<String>,
    exp: i64,
    iat: i64,
    #[serde(default)]
    nonce: Option<String>,
    #[serde(default)]
    email: Option<String>,
    #[serde(default)]
    email_verified: Option<serde_json::Value>,
    /// Microsoft Entra ID's word for it, which sends no `email_verified`:
    /// whether the address's domain is one its owner verified. Sent only when
    /// the app registration asks for the optional claims `email` and
    /// `xms_edov` (Microsoft's optional claims reference, read 2026-10-09;
    /// not measured against a real tenant, which waits for the owner's
    /// account).
    #[serde(default)]
    xms_edov: Option<serde_json::Value>,
}

#[derive(Debug, Deserialize)]
#[serde(untagged)]
enum Audience {
    One(String),
    Many(Vec<String>),
}

/// What a tab brings back from the provider: the `state` and the code the
/// provider sent it back with, and the flow it kept.
#[derive(Debug, Clone, Copy)]
pub struct Back<'a> {
    pub flow: &'a str,
    pub state: &'a str,
    pub code: &'a str,
}

/// Come back from the provider: spend the `state`, exchange the code, check
/// the ID token, find the account, and open it as the workspace asks — a
/// session, or a sign-in that waits for the second step.
pub async fn sign_in(
    handle: &Handle,
    tenant: &TenantId,
    back: Back<'_>,
    now: DateTime<Utc>,
) -> std::result::Result<Opened, Refused> {
    let (state, code) = (back.state, back.code);
    if state.is_empty()
        || state.len() > 512
        || code.is_empty()
        || code.len() > 4096
        || back.flow.is_empty()
        || back.flow.len() > 4096
    {
        return Err(refused("shape"));
    }
    let flow = spent(handle, tenant, back.flow, state, now).await?;

    let row = row(handle)
        .await
        .map_err(|_| refused("provider"))?
        .ok_or_else(|| refused("no_provider"))?;
    let client_secret = secret(handle)
        .await
        .ok()
        .flatten()
        .ok_or_else(|| refused("no_secret"))?;
    let returns_to = return_address(tenant).ok_or_else(|| refused("no_address"))?;
    let egress = crate::egress::current();

    let id_token = exchange(
        &egress,
        &row,
        &client_secret,
        code,
        &flow.verifier,
        &returns_to,
    )
    .await?;
    let claims = checked(&egress, &row, &id_token, &flow.nonce, now).await?;

    let says_yes = |claim: &Option<serde_json::Value>| match claim {
        Some(serde_json::Value::Bool(yes)) => *yes,
        // Some providers write it as text.
        Some(serde_json::Value::String(text)) => text == "true",
        _ => false,
    };
    let verified = says_yes(&claims.email_verified) || says_yes(&claims.xms_edov);
    if !verified {
        return Err(refused("email_not_verified"));
    }
    let email = claims
        .email
        .as_deref()
        .map(|email| email.trim().to_lowercase())
        .filter(|email| !email.is_empty())
        .ok_or_else(|| refused("no_email"))?;
    let domain = email
        .rsplit_once('@')
        .map(|(_, domain)| domain)
        .ok_or_else(|| refused("no_email"))?;
    if !row.domains.iter().any(|allowed| allowed == domain) {
        return Err(refused("domain"));
    }

    let user = account(handle, &row.issuer, &claims.sub, &email).await?;
    identity::sign_in_vouched_for(handle, &user)
        .await
        .map_err(|err| {
            tracing::info!(code = err.code, "a vouched-for account was not opened");
            refused("account")
        })
}

/// The account a subject opens: the one bound to it, or, the first time, the
/// one with its address — which is bound to it then, if no other subject
/// holds it.
async fn account(
    handle: &Handle,
    issuer: &str,
    subject: &str,
    email: &str,
) -> std::result::Result<identity::User, Refused> {
    let key = digest(&[issuer, "\n", subject].concat());
    if let Some(user) = bound_to(handle, &key).await? {
        // The subject opens its account whatever address the provider now
        // gives it: a person renamed at the provider is still themselves.
        return identity::get_by_id(handle, &user)
            .await
            .map_err(|_| refused("no_account"));
    }
    let user = identity::get_user(handle, email)
        .await
        .map_err(|_| refused("no_account"))?;
    if !user.state().is_ok_and(|state| state.may_sign_in()) {
        return Err(refused("closed"));
    }
    // An account another subject holds is not taken by an address that moved
    // to somebody else at the provider; the unique index on `user` and the
    // record's own key settle two at once.
    let made = handle
        .conn()
        .query(
            "CREATE type::record('sso_binding', $key) SET
                 user = type::record('app_user', $user), issuer = $issuer, subject = $subject",
        )
        .bind(("key", key.clone()))
        .bind(("user", user.id.clone()))
        .bind(("issuer", issuer.to_string()))
        .bind(("subject", subject.to_string()))
        .await
        .and_then(|response| response.check());
    if made.is_err() {
        // The same person coming back twice at once on their first sign-in
        // (two tabs): the other request bound this subject to this very
        // account, which is the same answer.
        return match bound_to(handle, &key).await? {
            Some(bound) if bound == user.id => Ok(user),
            _ => Err(refused("bound_to_another")),
        };
    }
    tracing::info!(user = user.id, "an account was bound to its single sign-on");
    Ok(user)
}

/// The account a subject's binding names, if it has one.
async fn bound_to(handle: &Handle, key: &str) -> std::result::Result<Option<String>, Refused> {
    let mut found = handle
        .conn()
        .query("SELECT VALUE record::id(user) FROM type::record('sso_binding', $key)")
        .bind(("key", key.to_string()))
        .await
        .map_err(|_| refused("binding"))?;
    let bound: Vec<String> = found.take(0).map_err(|_| refused("binding"))?;
    Ok(bound.into_iter().next())
}

/// The code exchanged for the provider's answer, at its token endpoint.
async fn exchange(
    egress: &Egress,
    row: &Row,
    client_secret: &str,
    code: &str,
    verifier: &str,
    returns_to: &str,
) -> std::result::Result<String, Refused> {
    let mut form = reqwest::Url::parse("https://form.invalid/").map_err(|_| refused("exchange"))?;
    {
        let mut pairs = form.query_pairs_mut();
        pairs
            .append_pair("grant_type", "authorization_code")
            .append_pair("code", code)
            .append_pair("redirect_uri", returns_to)
            .append_pair("code_verifier", verifier);
        if row.auth_method == "post" {
            pairs
                .append_pair("client_id", &row.client_id)
                .append_pair("client_secret", client_secret);
        }
    }
    // What follows the `?` (read so, not by `Url::query`, which the source
    // check takes for a database statement).
    let body = form
        .as_str()
        .split_once('?')
        .map_or("", |(_, pairs)| pairs)
        .as_bytes()
        .to_vec();
    let mut headers = vec![
        (
            "content-type".to_string(),
            "application/x-www-form-urlencoded".to_string(),
        ),
        ("accept".to_string(), "application/json".to_string()),
    ];
    if row.auth_method != "post" {
        // Each half form-encoded before they are joined (RFC 6749 2.3.1).
        let encoded = |text: &str| {
            let mut one = reqwest::Url::parse("https://form.invalid/").expect("an address");
            one.query_pairs_mut().append_pair("v", text);
            one.as_str()
                .split_once("?v=")
                .map_or("", |(_, value)| value)
                .to_string()
        };
        let pair = [encoded(&row.client_id), ":".into(), encoded(client_secret)].concat();
        headers.push((
            "authorization".to_string(),
            [
                "Basic ",
                &base64::engine::general_purpose::STANDARD.encode(pair),
            ]
            .concat(),
        ));
    }
    let answer = egress
        .call("POST", &row.token_endpoint, headers, body)
        .await
        .map_err(|err| {
            tracing::info!(
                code = err.code,
                "a provider's token endpoint was not reached"
            );
            refused("exchange_unreachable")
        })?;
    if answer.status != 200 {
        tracing::info!(status = answer.status, "a provider refused a code");
        return Err(refused("exchange"));
    }
    let tokens: Tokens =
        serde_json::from_slice(&answer.body).map_err(|_| refused("no_id_token"))?;
    Ok(tokens.id_token)
}

/// The algorithm a key signs with, taken from the key: RS256 for an RSA key,
/// ES256 for one on P-256, and nothing else. A key that names an algorithm
/// must name that one; a key for encryption signs nothing.
fn algorithm_of(jwk: &Jwk) -> Option<Algorithm> {
    if matches!(
        jwk.common.public_key_use,
        Some(PublicKeyUse::Encryption | PublicKeyUse::Other(_))
    ) {
        return None;
    }
    let by_kind = match &jwk.algorithm {
        AlgorithmParameters::RSA(_) => Algorithm::RS256,
        AlgorithmParameters::EllipticCurve(ec) if ec.curve == EllipticCurve::P256 => {
            Algorithm::ES256
        }
        _ => return None,
    };
    match (jwk.common.key_algorithm, by_kind) {
        (None, by_kind) => Some(by_kind),
        (Some(KeyAlgorithm::RS256), Algorithm::RS256) => Some(Algorithm::RS256),
        (Some(KeyAlgorithm::ES256), Algorithm::ES256) => Some(Algorithm::ES256),
        _ => None,
    }
}

/// The ID token, checked; its claims, or which check refused it.
async fn checked(
    egress: &Egress,
    row: &Row,
    token: &str,
    nonce: &str,
    now: DateTime<Utc>,
) -> std::result::Result<Claims, Refused> {
    // `alg: none`, or any algorithm this library does not know, is no header
    // at all here.
    let header = jsonwebtoken::decode_header(token).map_err(|_| refused("header"))?;
    if !matches!(header.alg, Algorithm::RS256 | Algorithm::ES256) {
        return Err(refused("algorithm"));
    }
    let kid = header.kid.ok_or_else(|| refused("no_key_id"))?;
    let jwk = keys::find(egress, &row.jwks_uri, &kid, now).await?;
    let algorithm = algorithm_of(&jwk).ok_or_else(|| refused("key_kind"))?;
    // The key decides the algorithm; a token that says another is refused,
    // whatever it says.
    if header.alg != algorithm {
        return Err(refused("algorithm"));
    }
    let key = DecodingKey::from_jwk(&jwk).map_err(|_| refused("key_kind"))?;
    // The signature here; every claim below, by hand against this server's
    // clock, so each refusal says which check it was.
    let mut validation = Validation::new(algorithm);
    validation.validate_exp = false;
    validation.validate_nbf = false;
    validation.validate_aud = false;
    validation.required_spec_claims.clear();
    let claims = jsonwebtoken::decode::<Claims>(token, &key, &validation)
        .map_err(|err| match err.kind() {
            jsonwebtoken::errors::ErrorKind::InvalidSignature => refused("signature"),
            jsonwebtoken::errors::ErrorKind::InvalidAlgorithm => refused("algorithm"),
            _ => refused("claims"),
        })?
        .claims;
    if claims.iss != row.issuer {
        return Err(refused("issuer"));
    }
    let audience_holds = match &claims.aud {
        Audience::One(one) => one == &row.client_id,
        // Several audiences: this client among them, and the token issued to
        // it (OpenID Connect Core 3.1.3.7).
        Audience::Many(many) => {
            many.iter().any(|aud| aud == &row.client_id)
                && (many.len() == 1 || claims.azp.as_deref() == Some(row.client_id.as_str()))
        }
    };
    if !audience_holds {
        return Err(refused("audience"));
    }
    if claims
        .azp
        .as_deref()
        .is_some_and(|azp| azp != row.client_id)
    {
        return Err(refused("audience"));
    }
    let seconds = now.timestamp();
    if claims.exp + LEEWAY_SECONDS <= seconds {
        return Err(refused("expired"));
    }
    if claims.iat - LEEWAY_SECONDS > seconds {
        return Err(refused("issued_later"));
    }
    if claims.nonce.as_deref() != Some(nonce) {
        return Err(refused("nonce"));
    }
    if claims.sub.is_empty() || claims.sub.len() > 255 {
        return Err(refused("subject"));
    }
    Ok(claims)
}

/// The providers' published keys, kept for the whole process by the address
/// they are published at (the company's condition 4): asked for
/// again at most once in `ASK_EVERY_MINUTES`, whether for a key not seen yet
/// or because the ones kept are old; and when the provider does not answer,
/// the ones kept still used for `KEYS_OUTLIVE_HOURS` after they were fetched,
/// and then refused.
mod keys {
    use super::*;

    struct Kept {
        keys: Vec<Jwk>,
        /// When the keys were last fetched, or never.
        fetched_at: Option<DateTime<Utc>>,
        /// When the provider was last asked, answered or not.
        asked_at: DateTime<Utc>,
    }

    /// The most addresses kept at once: one per provider in use on this
    /// server, so this is far more than will be, and a bound all the same.
    const MOST_KEPT: usize = 1000;

    static KEPT: OnceLock<Mutex<HashMap<String, Kept>>> = OnceLock::new();

    fn kept() -> std::sync::MutexGuard<'static, HashMap<String, Kept>> {
        KEPT.get_or_init(Default::default)
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// The key a token names, by its id.
    pub(super) async fn find(
        egress: &Egress,
        uri: &str,
        kid: &str,
        now: DateTime<Utc>,
    ) -> std::result::Result<Jwk, Refused> {
        let (known, fresh) = {
            let kept = kept();
            match kept.get(uri) {
                Some(entry) => (
                    entry
                        .keys
                        .iter()
                        .any(|key| key.common.key_id.as_deref() == Some(kid)),
                    entry
                        .fetched_at
                        .is_some_and(|at| now - at < Duration::minutes(KEYS_FRESH_MINUTES)),
                ),
                None => (false, false),
            }
        };
        if !(known && fresh) && claim_a_turn(uri, now) {
            match fetch(egress, uri).await {
                Ok(keys) => {
                    let mut kept = kept();
                    if let Some(entry) = kept.get_mut(uri) {
                        entry.keys = keys;
                        entry.fetched_at = Some(now);
                    }
                }
                Err(check) => tracing::warn!(check, "a provider's keys could not be fetched"),
            }
        }
        let kept = kept();
        let entry = kept.get(uri).ok_or_else(|| refused("keys"))?;
        let Some(fetched_at) = entry.fetched_at else {
            return Err(refused("keys"));
        };
        if now - fetched_at > Duration::hours(KEYS_OUTLIVE_HOURS) {
            return Err(refused("keys_too_old"));
        }
        entry
            .keys
            .iter()
            .find(|key| key.common.key_id.as_deref() == Some(kid))
            .cloned()
            .ok_or_else(|| refused("unknown_key"))
    }

    /// Whether this request may ask the provider now, said and noted in one
    /// step so that two at once do not both ask.
    fn claim_a_turn(uri: &str, now: DateTime<Utc>) -> bool {
        let mut kept = kept();
        if let Some(entry) = kept.get_mut(uri) {
            if now - entry.asked_at < Duration::minutes(ASK_EVERY_MINUTES) {
                return false;
            }
            entry.asked_at = now;
            return true;
        }
        if kept.len() >= MOST_KEPT {
            // The longest unasked goes first.
            if let Some(oldest) = kept
                .iter()
                .min_by_key(|(_, entry)| entry.asked_at)
                .map(|(uri, _)| uri.clone())
            {
                kept.remove(&oldest);
            }
        }
        kept.insert(
            uri.to_string(),
            Kept {
                keys: Vec::new(),
                fetched_at: None,
                asked_at: now,
            },
        );
        true
    }

    /// The keys at the address, through the egress check. One that cannot be
    /// read — a type this server does not take — is left out rather than
    /// losing the others.
    async fn fetch(egress: &Egress, uri: &str) -> std::result::Result<Vec<Jwk>, &'static str> {
        let answer = egress
            .call(
                "GET",
                uri,
                vec![("accept".into(), "application/json".into())],
                Vec::new(),
            )
            .await
            .map_err(|_| "keys_unreachable")?;
        if answer.status != 200 {
            return Err("keys_not_served");
        }
        #[derive(Deserialize)]
        struct Set {
            keys: Vec<serde_json::Value>,
        }
        let set: Set = serde_json::from_slice(&answer.body).map_err(|_| "keys_unreadable")?;
        Ok(set
            .keys
            .into_iter()
            .filter_map(|key| serde_json::from_value::<Jwk>(key).ok())
            .collect())
    }

    /// Forget every provider's keys: for a test that starts from nothing.
    pub fn forget() {
        kept().clear();
    }
}

pub use keys::forget as forget_keys;

// ─────────────────────────── the owner's actions ───────────────────────────

fn read<T: serde::de::DeserializeOwned>(input: serde_json::Value) -> Result<T> {
    serde_json::from_value(input).map_err(|err| {
        tracing::debug!(error = %err, "a single sign-on call was not shaped as expected");
        AppError::new("action.bad_input")
    })
}

fn out<T: Serialize>(value: &T) -> Result<serde_json::Value> {
    serde_json::to_value(value).map_err(|_| AppError::internal("action.bad_output"))
}

/// The owner's: which provider the workspace's people sign in with.
pub fn definitions() -> Vec<ActionDef> {
    vec![
        ActionDef {
            name: "identity.single_sign_on",
            permission: "identity.admin",
            kind: ActionKind::Read,
            confirm: false,
            script_safe: false,
            summary: "The provider this workspace's people may sign in with, what its published configuration said, and the address to give it; never its secret",
            personal: &[],
            handler: |ctx, _input| {
                Box::pin(async move { out(&shown(ctx.handle(), ctx.tenant()).await?) })
            },
        },
        ActionDef {
            name: "identity.connect_single_sign_on",
            permission: "identity.admin",
            kind: ActionKind::Write,
            confirm: false,
            script_safe: false,
            summary: "Connect the provider this workspace's people sign in with, or change it: its issuer, the client id and secret it gave, the button's name and the e-mail domains it may sign in",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let before = shown(ctx.handle(), ctx.tenant()).await?;
                    if let Some(provider) = &before.provider {
                        ctx.remember(provider);
                    }
                    out(&connect(ctx.handle(), ctx.tenant(), read(input)?).await?)
                })
            },
        },
        ActionDef {
            name: "identity.disconnect_single_sign_on",
            permission: "identity.admin",
            kind: ActionKind::Write,
            confirm: true,
            script_safe: false,
            summary: "Take the provider away, with its secret and every account's binding to it; passwords and codes still open the workspace",
            personal: &[],
            handler: |ctx, _input| {
                Box::pin(async move {
                    let before = shown(ctx.handle(), ctx.tenant()).await?;
                    if let Some(provider) = &before.provider {
                        ctx.remember(provider);
                    }
                    out(&disconnect(ctx.handle(), ctx.tenant()).await?)
                })
            },
        },
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn domains_are_written_loosely_and_kept_strictly() {
        assert_eq!(
            domains_of("Acme.com, @acme.co.uk;acme.com\nlab.acme.com").expect("domains"),
            vec!["acme.com", "acme.co.uk", "lab.acme.com"]
        );
        for wrong in [
            "acme",
            "-acme.com",
            "acme..com",
            "acme.com/x",
            "ac me.com,x",
        ] {
            assert!(domains_of(wrong).is_err(), "{wrong}");
        }
        assert_eq!(
            domains_of(" , ").expect_err("none").code,
            "identity.sso_no_domain"
        );
    }

    #[test]
    fn the_key_decides_the_algorithm() {
        let rsa: Jwk = serde_json::from_value(serde_json::json!({
            "kty": "RSA", "kid": "r", "n": "sXch", "e": "AQAB"
        }))
        .expect("an RSA key");
        assert_eq!(algorithm_of(&rsa), Some(Algorithm::RS256));
        let p256: Jwk = serde_json::from_value(serde_json::json!({
            "kty": "EC", "kid": "e", "crv": "P-256", "x": "AA", "y": "AA"
        }))
        .expect("an EC key");
        assert_eq!(algorithm_of(&p256), Some(Algorithm::ES256));
        let named_otherwise: Jwk = serde_json::from_value(serde_json::json!({
            "kty": "RSA", "kid": "r", "alg": "RS512", "n": "sXch", "e": "AQAB"
        }))
        .expect("an RSA key naming RS512");
        assert_eq!(algorithm_of(&named_otherwise), None);
        let for_encryption: Jwk = serde_json::from_value(serde_json::json!({
            "kty": "RSA", "kid": "r", "use": "enc", "n": "sXch", "e": "AQAB"
        }))
        .expect("an RSA key for encryption");
        assert_eq!(algorithm_of(&for_encryption), None);
        let shared: Jwk = serde_json::from_value(serde_json::json!({
            "kty": "oct", "kid": "h", "k": "c2VjcmV0"
        }))
        .expect("a shared secret");
        assert_eq!(algorithm_of(&shared), None);
    }
}
