//! A workspace as a connector (spec 036, ADR 0035): an agent outside this
//! product — Claude at claude.ai, Claude Code on somebody's machine — signs a
//! person of the workspace in through OAuth and calls the workspace's actions
//! as that person, over MCP.
//!
//! Every piece is kept in the workspace's own database:
//!
//! - **The owner's switch** (`connector_setting`): closed until the owner opens
//!   it, and how much of an answer reaches the agent — masked, the default, or
//!   whole. The server's own setting comes first: a server started without the
//!   connector answers none of this (`configure`).
//! - **A program** (`oauth_client`) registers itself (RFC 7591) and holds no
//!   secret; it proves itself with PKCE at every code.
//! - **A request** (`oauth_request`) waits ten minutes for its person, who
//!   signs in with the product's own sign-in, its second step included, and
//!   agrees or refuses on the product's own screen.
//! - **A connector** (`connector`) is one person's consent to one program, under
//!   lendings of theirs (ADR 0013): `agents.reading` (the scope `xl.read`),
//!   and `<module>.agent_writes` for each module they ticked of those the
//!   program asked to write in (`xl.write.<module>`, spec 211). Its access
//!   token is an agent's session that names it, an hour long; its refresh
//!   token is spent at its first use and hands out the next.
//!   Disconnecting it ends both at once.
//!
//! Every call the agent makes goes through the registry as the person, holding
//! the lending, and the chain names the person, that an agent acted, the
//! lending and the connector. What it is answered is masked here
//! (`shown_to_the_agent`) at the owner's level.
//!
//! Each "once" in here — a request answered, a code spent, a refresh token
//! spent — is one statement that writes the one record it is about and says
//! whether it did, so two at once collide on that record and the one run again
//! finds it already done (ADR 0014).

use std::sync::OnceLock;

use base64::Engine;
use chrono::{DateTime, TimeDelta, Utc};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use surrealdb::types::SurrealValue;

use crate::context::Ctx;
use crate::db::Handle;
use crate::error::{AppError, Result};
use crate::identity::Role;
use crate::lending::Lent;
use crate::registry::{ActionDef, ActionKind, Registry};

/// The set a person lends a connector unless they choose another: every read
/// they may make, and nothing that writes (`Registry::lend_reading`).
pub const READING: &str = "agents.reading";

/// The reads the reading set leaves out, by the start of their names:
/// the machinery of trust — lendings and models, keys and hooks, the chain,
/// erasure, signing in, a ticket to listen with — a person's conversations
/// with the team, which no model reads at any level, and asking the
/// workspace's own model, which an agent outside has no business spending.
pub const NEVER_LENT: [&str; 11] = [
    "agents.",
    "apikeys.",
    "webhooks.",
    "audit.",
    "chain.",
    "erasure.",
    "support.",
    "auth.",
    "identity.",
    "notify.ticket",
    "help.ask",
];

/// The scope that lends the reading set (spec 211): what a program is given
/// when it asks for none, as it was before scopes.
pub const READ_SCOPE: &str = "xl.read";
/// The start of a module's write scope: `xl.write.crm` lends `crm.agent_writes`.
pub const WRITE_SCOPE: &str = "xl.write.";
/// How many writes an hour a module's write lending allows, and for how many
/// days it holds. Fewer than the reads: a write changes something.
pub const WRITING_RATE: i64 = 120;
pub const WRITING_DAYS: i64 = 30;

/// The scope a lent set is named by to a program (spec 211, question 1:
/// scopes are names of lending sets): `xl.read` for reading,
/// `xl.write.<module>` for a module's writes, and any other set by its own
/// name, as a connector agreed before scopes may hold.
pub fn scope_of(rights: &str) -> String {
    if rights == READING {
        return READ_SCOPE.to_string();
    }
    match rights
        .strip_suffix(crate::lending::AGENT_WRITES)
        .and_then(|module| module.strip_suffix('.'))
    {
        Some(module) if crate::lending::is_agent_writes(rights) => format!("{WRITE_SCOPE}{module}"),
        _ => rights.to_string(),
    }
}

/// The set a scope lends, when this build has it.
pub fn rights_of(scope: &str) -> Option<String> {
    let rights = if scope == READ_SCOPE {
        READING.to_string()
    } else {
        let module = scope.strip_prefix(WRITE_SCOPE)?;
        if module.is_empty() || module.contains('.') {
            return None;
        }
        crate::lending::agent_writes_of(module)
    };
    crate::lending::catalog()
        .contains_key(&rights)
        .then_some(rights)
}

/// Every scope this build offers, as both metadata documents list them:
/// reading, then one write scope per module that has writes to lend.
pub fn scopes_supported() -> Vec<String> {
    let mut scopes = vec![READ_SCOPE.to_string()];
    scopes.extend(
        crate::lending::catalog()
            .keys()
            .filter(|name| crate::lending::is_agent_writes(name))
            .map(|name| scope_of(name)),
    );
    scopes
}

/// The scopes a program asked for, checked: space-separated (RFC 6749 §3.3),
/// each one this build offers, none twice. None asked is reading, as before
/// scopes. One this build does not offer is `oauth.invalid_scope`, never
/// quietly dropped.
pub fn asked_scopes(scope: Option<&str>) -> Result<Vec<String>> {
    let mut scopes: Vec<String> = Vec::new();
    for one in scope
        .unwrap_or_default()
        .split(' ')
        .filter(|one| !one.is_empty())
    {
        if rights_of(one).is_none() {
            return Err(AppError::new("oauth.invalid_scope").with("scope", one));
        }
        if !scopes.iter().any(|known| known == one) {
            scopes.push(one.to_string());
        }
    }
    if scopes.is_empty() {
        scopes.push(READ_SCOPE.to_string());
    }
    Ok(scopes)
}

/// How long a request waits for its person.
pub const REQUEST_MINUTES: i64 = 10;
/// How long a code handed back through the browser lives.
pub const CODE_SECONDS: i64 = 60;
/// How long an access token lives. An hour, so a connector ended or a person
/// gone is felt within the hour even by a token nobody asks about again.
pub const ACCESS_MINUTES: i64 = 60;
/// How long a refresh token lives unused.
pub const REFRESH_DAYS: i64 = 30;
/// How many programs a workspace keeps waiting for somebody's consent: a
/// stranger's registration costs a row, and the server's sweeper clears one
/// nobody consented to within a day.
pub const MOST_WAITING_CLIENTS: i64 = 200;

/// What this server offers, said once at boot.
#[derive(Debug, Clone, Default)]
pub struct Server {
    /// Whether this server answers a connector at all. Off unless its
    /// operator says so: the hosted service keeps it closed until the lawyer's
    /// word (A28), the demo opens it.
    pub open: bool,
    /// The domain a server that serves many workspaces answers under, so a
    /// workspace's address can be said on its owner's screen.
    pub domain: Option<String>,
    /// The port, said in an address only on this machine (`localhost`).
    pub port: u16,
    /// Whether this is the hosted service (`XLARGE_PLANS=on` or a free
    /// list): a special category of personal data stays closed to every
    /// connector here until the lawyer approves (spec 211 §6, Question 4).
    pub hosted: bool,
}

static SERVER: OnceLock<Server> = OnceLock::new();

/// Say what this server offers. Once: a second call is ignored, so every test
/// fixture may say it.
pub fn configure(server: Server) {
    let _ = SERVER.set(server);
}

/// What this server offers; nothing when it was never said.
pub fn server() -> Server {
    SERVER.get().cloned().unwrap_or_default()
}

/// Whether a host is this machine's, where an address is `http` and carries
/// its port. Everywhere else a workspace is reached over `https` at an edge.
pub fn is_this_machine(host: &str) -> bool {
    let name = match host.rsplit_once(':') {
        Some((name, port)) if port.chars().all(|c| c.is_ascii_digit()) => name,
        _ => host,
    };
    name == "localhost" || name.ends_with(".localhost") || name == "127.0.0.1" || name == "[::1]"
}

/// The origin a request reached this workspace at, from its host: what the
/// connector's metadata names as its issuer and its resource.
pub fn origin_of(host: &str) -> String {
    let host = host.to_ascii_lowercase();
    let scheme = if is_this_machine(&host) {
        "http"
    } else {
        "https"
    };
    format!("{scheme}://{host}")
}

/// The address an agent is given for this workspace, when this server can say
/// it: one that serves many workspaces under a domain. A server for one
/// workspace is reached at whatever address its operator gave it.
pub fn address_of(tenant: &str) -> Option<String> {
    let server = server();
    let domain = server.domain?;
    let mut host = format!("{}.{domain}", tenant.replace('_', "-"));
    if is_this_machine(&host) && server.port != 0 {
        host = format!("{host}:{}", server.port);
    }
    Some(format!("{}/mcp", origin_of(&host)))
}

// ---------------------------------------------------------------------------
// The owner's switch.

/// The owner's switch, as their screen shows it.
#[derive(Debug, Clone, Serialize, Deserialize, SurrealValue)]
#[serde(rename_all = "camelCase")]
pub struct Setting {
    pub open: bool,
    pub level: String,
    pub by: Option<String>,
    pub at: Option<DateTime<Utc>>,
    pub version: i64,
}

impl Setting {
    fn closed() -> Self {
        Self {
            open: false,
            level: "masked".into(),
            by: None,
            at: None,
            version: 0,
        }
    }

    /// The level answers reach the agent at.
    pub fn level(&self) -> crate::agents::Level {
        if self.level == "full" {
            crate::agents::Level::Full
        } else {
            crate::agents::Level::Masked
        }
    }
}

/// The workspace's switch: closed and masked until its owner says otherwise.
pub async fn setting(handle: &Handle) -> Result<Setting> {
    let mut found = handle
        .conn()
        .query(
            "SELECT open, level, by, at, version
             FROM ONLY type::record('connector_setting', 'the')",
        )
        .await
        .map_err(AppError::from)?;
    let row: Option<Setting> = found.take(0).map_err(AppError::from)?;
    Ok(row.unwrap_or_else(Setting::closed))
}

/// Whether an agent may reach this workspace from outside now: the server
/// offers it and the owner opened it.
pub async fn is_open(handle: &Handle) -> Result<bool> {
    Ok(server().open && setting(handle).await?.open)
}

/// Open a workspace to connectors as the machine, for a laboratory the demo
/// makes (spec 036): the visitor did not open it, and the chain does not say
/// they did. Masked, as every workspace starts.
pub async fn open_for_the_demo(handle: &Handle) -> Result<()> {
    handle
        .guarded(
            "UPSERT type::record('connector_setting', 'the') SET
                 open = true, level = 'masked', by = 'system', at = time::now(),
                 version = (version ?? 0) + 1;",
        )
        .run()
        .await?;
    Ok(())
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Switching {
    open: Option<bool>,
    level: Option<String>,
    version: i64,
}

/// The owner opens or closes the workspace to connectors, or says how much
/// they are shown. Closing it ends no connector: each is refused at its next
/// call while it is closed, and works again when it is opened.
async fn switch(ctx: &Ctx, asked: Switching) -> Result<Setting> {
    let before = setting(ctx.handle()).await?;
    ctx.remember(&before);
    let open = asked.open.unwrap_or(before.open);
    let level = asked.level.unwrap_or_else(|| before.level.clone());
    if level != "masked" && level != "full" {
        return Err(AppError::new("agents.unknown_level")
            .with("level", level)
            .on_field("level"));
    }
    ctx.handle()
        .guarded(
            "LET $was = (SELECT VALUE version FROM ONLY type::record('connector_setting', 'the')) ?? 0;
             IF $version != $was {
                 THROW '{\"code\":\"agents.stale\",\"field\":\"version\"}'
             };
             UPSERT type::record('connector_setting', 'the') SET
                 open = $open, level = $level, by = $by, at = <datetime> $now,
                 version = $was + 1;",
        )
        .bind("version", asked.version)
        .bind("open", open)
        .bind("level", &level)
        .bind("by", ctx.actor())
        .bind("now", ctx.now())
        .run()
        .await?;
    setting(ctx.handle()).await
}

/// What the owner's screen shows: the switch, and the address to give an
/// agent when this server can say it.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Shown {
    pub setting: Setting,
    /// Whether this server offers connectors at all.
    pub offered: bool,
    pub address: Option<String>,
}

async fn shown(ctx: &Ctx) -> Result<Shown> {
    Ok(Shown {
        setting: setting(ctx.handle()).await?,
        offered: server().open,
        address: address_of(ctx.tenant().as_str()),
    })
}

// ---------------------------------------------------------------------------
// A program, registering itself.

/// A program that registered itself, as it is told it was.
#[derive(Debug, Clone, Serialize, Deserialize, SurrealValue)]
pub struct Client {
    pub id: String,
    pub name: String,
    pub redirect_uris: Vec<String>,
    pub created_at: DateTime<Utc>,
}

/// Whether an address is a loopback one, on which a program on somebody's
/// machine listens on whatever port it was given (RFC 8252).
pub fn is_loopback(uri: &str) -> bool {
    reqwest::Url::parse(uri).is_ok_and(|url| {
        url.scheme() == "http"
            && matches!(url.host_str(), Some("localhost" | "127.0.0.1" | "[::1]"))
    })
}

/// Whether an address may be one a program is sent back to: `https`, or
/// loopback `http`, with no fragment and no secret in it.
fn may_be_sent_back_to(uri: &str) -> bool {
    let Ok(url) = reqwest::Url::parse(uri) else {
        return false;
    };
    let scheme_fits = url.scheme() == "https" || is_loopback(uri);
    scheme_fits
        && url.fragment().is_none()
        && url.username().is_empty()
        && url.password().is_none()
        && url.host_str().is_some()
        && uri.len() <= 500
}

/// Whether the address asked for is one the program registered: the same, or
/// for a loopback address the same but for its port, which a program on
/// somebody's machine draws anew each time (RFC 8252 §7.3).
pub fn sends_back_to(registered: &[String], asked: &str) -> bool {
    if registered.iter().any(|one| one == asked) {
        return true;
    }
    if !is_loopback(asked) {
        return false;
    }
    let portless = |uri: &str| {
        reqwest::Url::parse(uri).ok().map(|mut url| {
            let _ = url.set_port(None);
            url
        })
    };
    let Some(asked) = portless(asked) else {
        return false;
    };
    registered
        .iter()
        .filter(|one| is_loopback(one))
        .any(|one| portless(one).as_ref() == Some(&asked))
}

/// Register a program (RFC 7591). It is given an id and no secret. A
/// workspace keeps at most `MOST_WAITING_CLIENTS` waiting for anybody's
/// consent; one nobody consented to within a day is cleared by the server's
/// sweeper (`door::sweep`), never by a request, which clears no row that is
/// not its own (ADR 0014).
pub async fn register(handle: &Handle, name: &str, redirect_uris: &[String]) -> Result<Client> {
    let name = name.trim();
    let name = if name.is_empty() { "?" } else { name };
    if name.chars().count() > 80 {
        return Err(AppError::new("oauth.invalid_client_metadata").on_field("client_name"));
    }
    if redirect_uris.is_empty()
        || redirect_uris.len() > 5
        || !redirect_uris.iter().all(|uri| may_be_sent_back_to(uri))
    {
        return Err(AppError::new("oauth.invalid_redirect_uri").on_field("redirect_uris"));
    }
    let id = crate::ids::new_id().to_lowercase();
    let mut done = handle
        .guarded(
            "IF count(SELECT id FROM oauth_client WHERE used_at = NONE) >= $most {
                 THROW '{\"code\":\"oauth.too_many_clients\"}'
             };
             CREATE type::record('oauth_client', $id) SET
                 name = $name, redirect_uris = $uris;
             RETURN (SELECT record::id(id) AS id, name, redirect_uris, created_at
                     FROM ONLY type::record('oauth_client', $id));",
        )
        .bind("id", &id)
        .bind("name", name)
        .bind("uris", redirect_uris)
        .bind("most", MOST_WAITING_CLIENTS)
        .run()
        .await
        .map_err(|err| {
            if err.code == "oauth.too_many_clients" {
                AppError::too_many("oauth.too_many_clients")
            } else {
                err
            }
        })?;
    let client: Option<Client> = done.answer()?;
    client.ok_or_else(|| AppError::internal("oauth.client_not_written"))
}

/// A program, by the id it was given.
pub async fn client(handle: &Handle, id: &str) -> Result<Option<Client>> {
    let mut found = handle
        .conn()
        .query(
            "SELECT record::id(id) AS id, name, redirect_uris, created_at
             FROM ONLY type::record('oauth_client', $id)",
        )
        .bind(("id", id.to_string()))
        .await
        .map_err(AppError::from)?;
    found.take(0).map_err(AppError::from)
}

// ---------------------------------------------------------------------------
// A request for a person's consent.

/// What a program asked for, checked: a code, for this program, sent back to
/// an address it registered, with a PKCE challenge made with SHA-256.
#[derive(Debug, Clone)]
pub struct Asked {
    pub client: String,
    pub redirect_uri: String,
    pub state: Option<String>,
    pub challenge: String,
    /// The origin the request reached this workspace at: who the program is
    /// told answered (RFC 9207), as its metadata named it.
    pub issuer: String,
    /// The scopes it asked for, checked (`asked_scopes`).
    pub scopes: Vec<String>,
}

/// Keep a request for its person, for ten minutes. Its id is all the browser
/// carries to the consent screen.
pub async fn ask(handle: &Handle, asked: &Asked) -> Result<String> {
    let id = crate::ids::new_id().to_lowercase();
    handle
        .guarded(
            "CREATE type::record('oauth_request', $id) SET
                 client = $client, redirect_uri = $redirect, state = $state ?? NONE,
                 challenge = $challenge, issuer = $issuer, scopes = $scopes,
                 expires_at = time::now() + <duration> $lasts;",
        )
        .bind("id", &id)
        .bind("issuer", &asked.issuer)
        .bind("scopes", &asked.scopes)
        .bind("client", &asked.client)
        .bind("redirect", &asked.redirect_uri)
        .bind("state", &asked.state)
        .bind("challenge", &asked.challenge)
        .bind("lasts", format!("{REQUEST_MINUTES}m"))
        .run()
        .await?;
    Ok(id)
}

#[derive(Debug, Clone, Deserialize, SurrealValue)]
struct RequestRow {
    client: String,
    redirect_uri: String,
    state: Option<String>,
    challenge: String,
    issuer: String,
    /// None on a request kept before scopes: it asked for reading.
    scopes: Option<Vec<String>>,
    expires_at: DateTime<Utc>,
    answered_at: Option<DateTime<Utc>>,
}

impl RequestRow {
    /// What it asked for: reading, when it was kept before scopes.
    fn asked(&self) -> Vec<String> {
        match &self.scopes {
            Some(scopes) if !scopes.is_empty() => scopes.clone(),
            _ => vec![READ_SCOPE.to_string()],
        }
    }
}

async fn request(handle: &Handle, id: &str) -> Result<RequestRow> {
    let mut found = handle
        .conn()
        .query(
            "SELECT client, redirect_uri, state, challenge, issuer, scopes, expires_at, answered_at
             FROM ONLY type::record('oauth_request', $id)",
        )
        .bind(("id", id.to_string()))
        .await
        .map_err(AppError::from)?;
    let row: Option<RequestRow> = found.take(0).map_err(AppError::from)?;
    row.ok_or_else(|| AppError::not_found("oauth.no_such_request"))
}

/// The host a program sends its person back to, as the consent screen names it.
fn host_of(uri: &str) -> String {
    reqwest::Url::parse(uri)
        .ok()
        .and_then(|url| url.host_str().map(str::to_string))
        .unwrap_or_default()
}

/// A request, as its person is shown it before they agree.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Consenting {
    pub id: String,
    /// The program's name, as it registered itself: its own word, and the
    /// screen says so.
    pub client: String,
    /// Where it sends the person back: the host, said plainly (the MCP
    /// authorization spec asks for it).
    pub redirect_host: String,
    /// Sent back to this machine alone, which any program on it can claim to
    /// be: the screen warns.
    pub loopback: bool,
    pub expires_at: DateTime<Utc>,
    /// The set lent unless another is chosen.
    pub rights: String,
    /// The scopes the program asked for (spec 211).
    pub scopes: Vec<String>,
    /// Whether it asked to write anywhere: the screen then offers each module
    /// it named, none ticked.
    pub asks_to_write: bool,
    /// How much of an answer the agent is shown here.
    pub level: String,
}

/// One module a program asked to write in, as the consent screen offers it.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Offered {
    pub scope: String,
    pub module: String,
}

/// A request still waiting for its person, or why not.
async fn waiting(ctx: &Ctx, id: &str) -> Result<(RequestRow, Client)> {
    if !is_open(ctx.handle()).await? {
        return Err(AppError::not_found("oauth.no_such_request"));
    }
    let row = request(ctx.handle(), id).await?;
    if row.answered_at.is_some() {
        return Err(AppError::new("oauth.request_answered"));
    }
    if row.expires_at <= ctx.now() {
        return Err(AppError::new("oauth.request_expired"));
    }
    let client = client(ctx.handle(), &row.client)
        .await?
        .ok_or_else(|| AppError::not_found("oauth.no_such_request"))?;
    Ok((row, client))
}

async fn consenting(ctx: &Ctx, id: &str) -> Result<Consenting> {
    let (row, client) = waiting(ctx, id).await?;
    let scopes = row.asked();
    Ok(Consenting {
        id: id.to_string(),
        client: client.name,
        redirect_host: host_of(&row.redirect_uri),
        loopback: is_loopback(&row.redirect_uri),
        expires_at: row.expires_at,
        rights: READING.into(),
        asks_to_write: scopes.iter().any(|scope| scope.starts_with(WRITE_SCOPE)),
        scopes,
        level: setting(ctx.handle()).await?.level,
    })
}

/// The modules a waiting request asked to write in, for the consent screen to
/// offer one by one.
async fn offered(ctx: &Ctx, id: &str) -> Result<Vec<Offered>> {
    let (row, _client) = waiting(ctx, id).await?;
    Ok(row
        .asked()
        .into_iter()
        .filter_map(|scope| {
            let module = scope.strip_prefix(WRITE_SCOPE)?.to_string();
            Some(Offered { scope, module })
        })
        .collect())
}

/// The address a person is sent back to with the answer: the program's own,
/// with what it is told added to the query, and the state it sent, and who
/// is answering (RFC 9207).
pub fn sent_back(
    redirect_uri: &str,
    said: &[(&str, &str)],
    state: Option<&str>,
    issuer: &str,
) -> Result<String> {
    let mut url = reqwest::Url::parse(redirect_uri)
        .map_err(|_| AppError::internal("oauth.bad_redirect_uri"))?;
    {
        let mut query = url.query_pairs_mut();
        for (key, value) in said {
            query.append_pair(key, value);
        }
        if let Some(state) = state {
            query.append_pair("state", state);
        }
        query.append_pair("iss", issuer);
    }
    Ok(url.into())
}

/// Spend a request: only once, and only while it waits.
async fn answer(ctx: &Ctx, id: &str) -> Result<()> {
    ctx.handle()
        .guarded(
            "LET $done = (UPDATE type::record('oauth_request', $id)
                 SET answered_at = <datetime> $now
                 WHERE answered_at = NONE AND expires_at > <datetime> $now
                 RETURN VALUE id);
             IF array::len($done) = 0 {
                 THROW '{\"code\":\"oauth.request_answered\"}'
             };",
        )
        .bind("id", id)
        .bind("now", ctx.now())
        .run()
        .await?;
    Ok(())
}

#[derive(Debug, Deserialize)]
struct Agreeing {
    id: String,
    /// One set to lend instead of what the program asked for, as the screen
    /// before scopes offered.
    rights: Option<String>,
    /// Whether the person lends reading (spec 211): ticked unless they untick
    /// it.
    reading: Option<bool>,
    /// The write scopes the person ticked, of those the program asked for.
    /// None ticked is none lent.
    writes: Option<Vec<String>>,
}

/// The sets a person grants, as scopes, of those the program asked for: they
/// may grant less than asked, never more. Reading is offered whatever was
/// asked and is ticked unless they untick it.
fn granted(asked: &[String], agreeing: &Agreeing) -> Result<Vec<String>> {
    let chosen = agreeing
        .rights
        .as_deref()
        .map(str::trim)
        .filter(|rights| !rights.is_empty());
    if let Some(rights) = chosen {
        return Ok(vec![scope_of(rights)]);
    }
    let mut scopes = Vec::new();
    if agreeing.reading.unwrap_or(true) {
        scopes.push(READ_SCOPE.to_string());
    }
    for scope in agreeing.writes.iter().flatten() {
        let scope = scope.trim();
        if scope.is_empty() || scopes.iter().any(|known| known == scope) {
            continue;
        }
        if !scope.starts_with(WRITE_SCOPE) || !asked.iter().any(|one| one == scope) {
            return Err(AppError::new("agent.scope_not_asked")
                .with("scope", scope)
                .on_field("writes"));
        }
        scopes.push(scope.to_string());
    }
    if scopes.is_empty() {
        return Err(AppError::new("agent.nothing_granted").on_field("reading"));
    }
    Ok(scopes)
}

/// What agreeing answers: the connector, and where the browser goes next.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct Agreed {
    connector: Connector,
    /// The program's address with the code in it: a link with a secret in it,
    /// which the chain keeps as `[redacted]`.
    secret_link: String,
    away: bool,
}

/// The person agrees: one of their sets is lent (or lent again), the connector
/// is made, and a code for it goes back to the program through the browser.
async fn agree(ctx: &Ctx, asked: Agreeing) -> Result<Agreed> {
    crate::lending::the_person_s_own(ctx)?;
    let (row, client) = waiting(ctx, &asked.id).await?;
    // Each scope granted is one of the person's sets, lent (or lent again)
    // at its own rate and for its own days.
    let mut sets = Vec::new();
    for scope in granted(&row.asked(), &asked)? {
        let wanted = match asked.rights.as_deref().map(str::trim) {
            Some(rights) if !rights.is_empty() => Some(rights.to_string()),
            _ => rights_of(&scope),
        };
        let rights = wanted
            .and_then(|wanted| crate::lending::catalog().remove(&wanted))
            .ok_or_else(|| {
                AppError::new("agent.no_such_rights")
                    .with("rights", &scope)
                    .on_field("rights")
            })?;
        sets.push(rights);
    }
    answer(ctx, &asked.id).await?;
    let mut lent = Vec::new();
    for rights in &sets {
        let lending = crate::lending::lend(ctx, rights).await?;
        lent.push(Held {
            id: lending.id,
            rights: lending.rights,
        });
    }
    // The first is kept where a connector before scopes kept its one lending,
    // so whatever reads those two still reads the first.
    let first = lent
        .first()
        .cloned()
        .ok_or_else(|| AppError::internal("agent.lending_not_written"))?;
    let connector = crate::ids::new_id().to_lowercase();
    let (code, kept) = crate::identity::new_link_secret();
    ctx.handle()
        .guarded(
            "CREATE type::record('connector', $connector) SET
                 person = $person, client = $client, name = $name,
                 redirect_host = $host, lending = $lending, rights = $rights,
                 lendings = $lendings, connected_at = <datetime> $now;
             CREATE type::record('oauth_code', $code_id) SET
                 code_hash = $kept, client = $client, redirect_uri = $redirect,
                 challenge = $challenge, connector = $connector,
                 expires_at = <datetime> $now + <duration> $lasts;
             UPDATE type::record('oauth_client', $client) SET used_at = <datetime> $now;",
        )
        .bind("connector", &connector)
        .bind("person", ctx.actor())
        .bind("client", &client.id)
        .bind("name", &client.name)
        .bind("host", host_of(&row.redirect_uri))
        .bind("lending", &first.id)
        .bind("rights", &first.rights)
        .bind("lendings", &lent)
        .bind("now", ctx.now())
        .bind("code_id", crate::ids::new_id())
        .bind("kept", &kept)
        .bind("redirect", &row.redirect_uri)
        .bind("challenge", &row.challenge)
        .bind("lasts", format!("{CODE_SECONDS}s"))
        .run()
        .await?;
    let made = one(ctx.handle(), &connector)
        .await?
        .ok_or_else(|| AppError::internal("oauth.connector_not_written"))?;
    let secret_link = sent_back(
        &row.redirect_uri,
        &[("code", &code)],
        row.state.as_deref(),
        &row.issuer,
    )?;
    Ok(Agreed {
        connector: made,
        secret_link,
        away: true,
    })
}

/// The person refuses: the program is told so, and nothing is lent.
async fn refuse(ctx: &Ctx, asked: ById) -> Result<serde_json::Value> {
    let (row, _client) = waiting(ctx, &asked.id).await?;
    answer(ctx, &asked.id).await?;
    let secret_link = sent_back(
        &row.redirect_uri,
        &[("error", "access_denied")],
        row.state.as_deref(),
        &row.issuer,
    )?;
    Ok(serde_json::json!({ "secretLink": secret_link, "away": true }))
}

// ---------------------------------------------------------------------------
// A connector, and its tokens.

/// One lending a connector holds, as it is kept on the connector.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, SurrealValue)]
pub struct Held {
    pub id: String,
    pub rights: String,
}

/// One person's consent to one program.
#[derive(Debug, Clone, Serialize, Deserialize, SurrealValue)]
#[serde(rename_all = "camelCase")]
pub struct Connector {
    pub id: String,
    pub person: String,
    pub client: String,
    pub name: String,
    pub redirect_host: String,
    /// The first lending it holds: its only one, for a connector agreed
    /// before scopes.
    pub lending: String,
    pub rights: String,
    /// Every lending it holds (spec 211): reading and each module it may
    /// write. None on a connector agreed before scopes, which holds
    /// `lending` alone.
    pub lendings: Option<Vec<Held>>,
    pub connected_at: DateTime<Utc>,
    pub disconnected_at: Option<DateTime<Utc>>,
    pub used_at: Option<DateTime<Utc>>,
}

const FIELDS: &str = "record::id(id) AS id, person, client, name, redirect_host, lending, rights, \
                      lendings, connected_at, disconnected_at, used_at";

impl Connector {
    /// Every lending it holds: the list, or the one a connector agreed before
    /// scopes holds.
    pub fn held(&self) -> Vec<Held> {
        match &self.lendings {
            Some(lendings) if !lendings.is_empty() => lendings.clone(),
            _ => vec![Held {
                id: self.lending.clone(),
                rights: self.rights.clone(),
            }],
        }
    }

    /// What it was granted, as the scopes a token response names.
    pub fn scope(&self) -> String {
        self.held()
            .iter()
            .map(|held| scope_of(&held.rights))
            .collect::<Vec<_>>()
            .join(" ")
    }
}

async fn one(handle: &Handle, id: &str) -> Result<Option<Connector>> {
    let mut found = handle
        .conn()
        .query(format!(
            "SELECT {FIELDS} FROM ONLY type::record('connector', $id)"
        ))
        .bind(("id", id.to_string()))
        .await
        .map_err(AppError::from)?;
    found.take(0).map_err(AppError::from)
}

/// What a connector's access token holds, read at every request: its
/// lendings, and the connector by id. A connector disconnected, or one that
/// is not this person's, holds nothing.
pub(crate) async fn held(handle: &Handle, id: &str, person: &str) -> Result<(Vec<Lent>, String)> {
    let found = one(handle, id)
        .await?
        .filter(|connector| connector.person == person && connector.disconnected_at.is_none())
        .ok_or_else(|| AppError::unauthorized("identity.no_session"))?;
    // Best effort, and at most once in ten minutes, as a session's last use is.
    let touch = handle
        .conn()
        .query(
            "UPDATE type::record('connector', $id) SET used_at = time::now()
             WHERE used_at IS NONE OR used_at < time::now() - 10m",
        )
        .bind(("id", id.to_string()))
        .await
        .and_then(|response| response.check());
    if let Err(err) = touch {
        tracing::warn!(
            kind = err.kind_str(),
            code = %crate::error::map_database_error(&err).code,
            "could not record when a connector was last used"
        );
    }
    let lent = found
        .held()
        .into_iter()
        .map(|held| Lent {
            id: held.id,
            rights: held.rights,
        })
        .collect();
    Ok((lent, found.id))
}

/// A person's connectors, newest first; an owner's, everybody's.
async fn connectors(ctx: &Ctx) -> Result<Vec<Connector>> {
    let everybody = ctx.role() == Role::Owner;
    let mut found = ctx
        .handle()
        .conn()
        .query(format!(
            "SELECT {FIELDS} FROM connector
             WHERE $everybody OR person = $person
             ORDER BY connected_at DESC LIMIT 200"
        ))
        .bind(("everybody", everybody))
        .bind(("person", ctx.actor().to_string()))
        .await
        .map_err(AppError::from)?;
    found.take(0).map_err(AppError::from)
}

/// One connector: the person's own, or anybody's for an owner.
async fn connected(ctx: &Ctx, id: &str) -> Result<Connector> {
    one(ctx.handle(), id)
        .await?
        .filter(|found| found.person == ctx.actor() || ctx.role() == Role::Owner)
        .ok_or_else(|| AppError::not_found("agent.no_such_connector"))
}

/// End a connector: its access tokens at once, its refresh tokens with them.
/// The person's own, or anybody's for an owner. The lending it held stays: the
/// person may have lent the same set elsewhere, and takes it back on its own.
async fn disconnect(ctx: &Ctx, id: &str) -> Result<Connector> {
    let before = one(ctx.handle(), id)
        .await?
        .ok_or_else(|| AppError::not_found("agent.no_such_connector"))?;
    if before.person != ctx.actor() && ctx.role() != Role::Owner {
        return Err(AppError::not_found("agent.no_such_connector"));
    }
    ctx.remember(&before);
    ctx.handle()
        .guarded(
            "UPDATE type::record('connector', $id)
                 SET disconnected_at = disconnected_at ?? <datetime> $now;
             UPDATE oauth_refresh SET spent_at = <datetime> $now
                 WHERE connector = $id AND spent_at = NONE;",
        )
        .bind("id", id)
        .bind("now", ctx.now())
        .run()
        .await?;
    crate::identity::end_connector_sessions(ctx.handle(), id).await?;
    one(ctx.handle(), id)
        .await?
        .ok_or_else(|| AppError::internal("oauth.connector_not_written"))
}

/// What the token endpoint hands a program.
#[derive(Debug, Clone, Serialize)]
pub struct Tokens {
    pub access_token: String,
    pub token_type: &'static str,
    pub expires_in: i64,
    pub refresh_token: String,
    /// What the person granted, as scopes (RFC 6749 §5.1): it may be less
    /// than the program asked for.
    pub scope: String,
}

/// The S256 challenge a verifier makes (RFC 7636 §4.2).
pub fn challenge_of(verifier: &str) -> String {
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()))
}

/// Whether a verifier is the one a challenge was made from (RFC 7636, S256).
pub fn verifies(verifier: &str, challenge: &str) -> bool {
    // 43 to 128 of the unreserved characters, as the RFC says a verifier is.
    let shaped = (43..=128).contains(&verifier.len())
        && verifier
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_' | b'~'));
    if !shaped {
        return false;
    }
    let made = challenge_of(verifier);
    // Both public by the time they meet here; equal or not is all that is
    // asked, and in constant time anyway.
    made.len() == challenge.len()
        && made
            .bytes()
            .zip(challenge.bytes())
            .fold(0u8, |acc, (a, b)| acc | (a ^ b))
            == 0
}

/// A code, brought back by the program that asked for it, for its tokens.
///
/// Spent once: the code's row is written as spent in the same statement that
/// finds it unspent, so two exchanges at once collide on it and the one run
/// again finds it spent. Every refusal is the same `invalid_grant`, so a
/// wrong verifier tells nobody the code was right.
pub async fn exchange(
    handle: &Handle,
    code: &str,
    client: &str,
    redirect_uri: &str,
    verifier: &str,
) -> Result<Tokens> {
    #[derive(Debug, Deserialize, SurrealValue)]
    struct Spent {
        client: String,
        redirect_uri: String,
        challenge: String,
        connector: String,
    }
    let now = Utc::now();
    let mut done = handle
        .guarded(
            "LET $spent = (UPDATE oauth_code SET spent_at = <datetime> $now
                 WHERE code_hash = $hash AND spent_at = NONE AND expires_at > <datetime> $now
                 RETURN client, redirect_uri, challenge, connector);
             IF array::len($spent) = 0 {
                 THROW '{\"code\":\"oauth.invalid_grant\"}'
             };
             RETURN $spent[0];",
        )
        .bind("hash", crate::identity::digest_of(code))
        .bind("now", now)
        .run()
        .await?;
    let spent: Option<Spent> = done.answer()?;
    let spent = spent.ok_or_else(|| AppError::new("oauth.invalid_grant"))?;
    if spent.client != client
        || spent.redirect_uri != redirect_uri
        || !verifies(verifier, &spent.challenge)
    {
        return Err(AppError::new("oauth.invalid_grant"));
    }
    // A wrong verifier returns above and leaves the code spent. Only a failed
    // issue puts it back, so the same exchange can be tried again.
    match issue(handle, &spent.connector, client).await {
        Ok(tokens) => Ok(tokens),
        Err(err) => {
            handle
                .guarded(
                    "UPDATE oauth_code SET spent_at = NONE
                     WHERE code_hash = $hash AND spent_at = <datetime> $now",
                )
                .bind("hash", crate::identity::digest_of(code))
                .bind("now", now)
                .run()
                .await?;
            Err(err)
        }
    }
}

/// A refresh token, for the next access token and the next refresh token.
/// Spent once, the same way a code is.
pub async fn refresh(handle: &Handle, token: &str, client: &str) -> Result<Tokens> {
    #[derive(Debug, Deserialize, SurrealValue)]
    struct Spent {
        connector: String,
        client: String,
    }
    let now = Utc::now();
    let mut done = handle
        .guarded(
            "LET $spent = (UPDATE oauth_refresh SET spent_at = <datetime> $now
                 WHERE token_hash = $hash AND spent_at = NONE AND expires_at > <datetime> $now
                 RETURN connector, client);
             IF array::len($spent) = 0 {
                 THROW '{\"code\":\"oauth.invalid_grant\"}'
             };
             RETURN $spent[0];",
        )
        .bind("hash", crate::identity::digest_of(token))
        .bind("now", now)
        .run()
        .await?;
    let spent: Option<Spent> = done.answer()?;
    let spent = spent.ok_or_else(|| AppError::new("oauth.invalid_grant"))?;
    if spent.client != client {
        return Err(AppError::new("oauth.invalid_grant"));
    }
    // A wrong client returns above and leaves the token spent. Only a failed
    // issue puts it back, so the same refresh can be tried again.
    match issue(handle, &spent.connector, client).await {
        Ok(tokens) => Ok(tokens),
        Err(err) => {
            handle
                .guarded(
                    "UPDATE oauth_refresh SET spent_at = NONE
                     WHERE token_hash = $hash AND spent_at = <datetime> $now",
                )
                .bind("hash", crate::identity::digest_of(token))
                .bind("now", now)
                .run()
                .await?;
            Err(err)
        }
    }
}

/// An access token and a refresh token for a connector that still holds.
async fn issue(handle: &Handle, connector: &str, client: &str) -> Result<Tokens> {
    let found = one(handle, connector)
        .await?
        .filter(|found| found.disconnected_at.is_none() && found.client == client)
        .ok_or_else(|| AppError::new("oauth.invalid_grant"))?;
    let (access, _) = crate::identity::open_for_a_connector(
        handle,
        &found.person,
        &found.id,
        TimeDelta::minutes(ACCESS_MINUTES),
    )
    .await
    .map_err(|_| AppError::new("oauth.invalid_grant"))?;
    let (refresh, kept) = crate::identity::new_link_secret();
    handle
        .guarded(
            "CREATE type::record('oauth_refresh', $id) SET
                 token_hash = $kept, connector = $connector, client = $client,
                 expires_at = time::now() + <duration> $lasts;",
        )
        .bind("id", crate::ids::new_id())
        .bind("kept", &kept)
        .bind("connector", &found.id)
        .bind("client", client)
        .bind("lasts", format!("{REFRESH_DAYS}d"))
        .run()
        .await?;
    Ok(Tokens {
        access_token: access,
        token_type: "Bearer",
        expires_in: ACCESS_MINUTES * 60,
        refresh_token: refresh,
        scope: found.scope(),
    })
}

/// A header's value, undone from MCP's Base64 form when it is in it
/// (`=?base64?…?=`), so it can be compared with the body it mirrors.
pub fn header_value(value: &str) -> Option<String> {
    match value
        .strip_prefix("=?base64?")
        .and_then(|rest| rest.strip_suffix("?="))
    {
        Some(encoded) => base64::engine::general_purpose::STANDARD
            .decode(encoded)
            .ok()
            .and_then(|bytes| String::from_utf8(bytes).ok()),
        None => Some(value.to_string()),
    }
}

// ---------------------------------------------------------------------------
// What the agent is shown.

/// One tool's answer as the agent is shown it, at the owner's level: masked,
/// every field a read policy guards, every field the action calls personal
/// and every field its module masks to an outside agent (spec 211 §6) reach
/// it as a mark, whoever's they are; whole, the answer. A field of a special
/// category (health, biometric, criminal) is a mark at both levels while its
/// category is closed, which today it always is. A secret reaches no agent at
/// either.
pub fn shown_to_the_agent(
    registry: &Registry,
    def: &ActionDef,
    level: crate::agents::Level,
    answer: serde_json::Value,
) -> serde_json::Value {
    let answer = crate::registry::redact(answer);
    let answer = match level {
        crate::agents::Level::Full => answer,
        _ => {
            let mut fields: Vec<String> = registry.guarded_fields(def.name);
            fields.extend(def.personal.iter().map(|field| field.to_string()));
            fields.extend(registry.masked_outside(def.name).iter().cloned());
            crate::agents::turn::masked(answer, &fields)
        }
    };
    let special: Vec<String> = registry
        .special_fields()
        .iter()
        .filter(|(_, category)| !crate::special::is_open(*category))
        .map(|(field, _)| field.clone())
        .collect();
    if special.is_empty() {
        answer
    } else {
        special_marked(answer, &special)
    }
}

/// The same answer with each of these fields, at any depth and however it is
/// spelled, a mark whatever it holds, nothing included: an outside agent is
/// not told whether an incident has an injury at all (spec 211 §6).
fn special_marked(value: serde_json::Value, fields: &[String]) -> serde_json::Value {
    let special = |key: &str| {
        let key = crate::registry::folded(key);
        fields
            .iter()
            .any(|field| crate::registry::folded(field) == key)
    };
    match value {
        serde_json::Value::Object(map) => serde_json::Value::Object(
            map.into_iter()
                .map(|(key, inner)| {
                    if special(&key) {
                        (
                            key,
                            serde_json::Value::String(crate::agents::turn::MASKED.into()),
                        )
                    } else {
                        (key, special_marked(inner, fields))
                    }
                })
                .collect(),
        ),
        serde_json::Value::Array(items) => serde_json::Value::Array(
            items
                .into_iter()
                .map(|item| special_marked(item, fields))
                .collect(),
        ),
        other => other,
    }
}

// ---------------------------------------------------------------------------
// The actions.

#[derive(Debug, Deserialize)]
struct ById {
    id: String,
}

fn out<T: Serialize>(value: &T) -> Result<serde_json::Value> {
    serde_json::to_value(value).map_err(|_| AppError::internal("action.bad_output"))
}

/// The owner's switch, a person's consent and their connectors.
pub fn definitions() -> Vec<ActionDef> {
    vec![
        ActionDef {
            name: "agents.connector",
            permission: "platform.admin",
            kind: ActionKind::Read,
            confirm: false,
            script_safe: false,
            summary: "Whether agents outside may reach this workspace as its people, how much they are shown, and the address to give them",
            personal: &[],
            handler: |ctx, _input| Box::pin(async move { out(&shown(&ctx).await?) }),
        },
        ActionDef {
            name: "agents.set_connector",
            permission: "platform.admin",
            kind: ActionKind::Write,
            confirm: false,
            script_safe: false,
            summary: "Open or close this workspace to agents outside, or say how much they are shown",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let asked: Switching = crate::wire::read(input)?;
                    switch(&ctx, asked).await?;
                    out(&shown(&ctx).await?)
                })
            },
        },
        ActionDef {
            name: "agents.connect_request",
            permission: "agents.own",
            kind: ActionKind::Read,
            confirm: false,
            script_safe: false,
            summary: "A program asking to act for this person, as they are shown it before they agree",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let asked: ById = crate::wire::read(input)?;
                    out(&consenting(&ctx, &asked.id).await?)
                })
            },
        },
        ActionDef {
            name: "agents.connect_scopes",
            permission: "agents.own",
            kind: ActionKind::Read,
            confirm: false,
            script_safe: false,
            summary: "The modules a program asking to act for this person asked to write in, for them to tick",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let asked: ById = crate::wire::read(input)?;
                    out(&offered(&ctx, &asked.id).await?)
                })
            },
        },
        ActionDef {
            name: "agents.connect",
            permission: "agents.own",
            kind: ActionKind::Write,
            // The consent screen is the question; a second one would be
            // asked twice. No agent takes it: a person's own act alone
            // (`lending::the_person_s_own`), and no set lends it.
            confirm: false,
            script_safe: false,
            summary: "Agree that a program acts for this person under the sets of their rights they ticked",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let asked: Agreeing = crate::wire::read(input)?;
                    out(&agree(&ctx, asked).await?)
                })
            },
        },
        ActionDef {
            name: "agents.refuse_connect",
            permission: "agents.own",
            kind: ActionKind::Write,
            confirm: false,
            script_safe: false,
            summary: "Refuse a program that asked to act for this person",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let asked: ById = crate::wire::read(input)?;
                    refuse(&ctx, asked).await
                })
            },
        },
        ActionDef {
            name: "agents.connectors",
            permission: "agents.own",
            kind: ActionKind::Read,
            confirm: false,
            script_safe: false,
            summary: "The programs this person let act for them, newest first; an owner sees everybody's",
            personal: &[],
            handler: |ctx, _input| Box::pin(async move { out(&connectors(&ctx).await?) }),
        },
        ActionDef {
            name: "agents.connected",
            permission: "agents.own",
            kind: ActionKind::Read,
            confirm: false,
            script_safe: false,
            summary: "One program this person let act for them",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let asked: ById = crate::wire::read(input)?;
                    out(&connected(&ctx, &asked.id).await?)
                })
            },
        },
        ActionDef {
            name: "agents.disconnect",
            permission: "agents.own",
            kind: ActionKind::Write,
            confirm: false,
            script_safe: false,
            summary: "End a program's access: it stops at its next call",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let asked: ById = crate::wire::read(input)?;
                    out(&disconnect(&ctx, &asked.id).await?)
                })
            },
        },
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_verifier_is_checked_against_its_challenge() {
        // RFC 7636, appendix B.
        let verifier = "dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk";
        let challenge = "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM";
        assert!(verifies(verifier, challenge));
        assert!(!verifies(
            verifier,
            "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cN"
        ));
        assert!(
            !verifies("short", challenge),
            "a verifier too short to be one"
        );
    }

    #[test]
    fn a_loopback_address_matches_on_any_port_and_nothing_else_does() {
        let registered = vec![
            "http://localhost/callback".to_string(),
            "https://claude.ai/api/mcp/auth_callback".to_string(),
        ];
        assert!(sends_back_to(&registered, "http://localhost:3118/callback"));
        assert!(sends_back_to(
            &registered,
            "https://claude.ai/api/mcp/auth_callback"
        ));
        assert!(!sends_back_to(
            &registered,
            "http://localhost:3118/elsewhere"
        ));
        assert!(!sends_back_to(
            &registered,
            "https://claude.ai:444/api/mcp/auth_callback"
        ));
        assert!(!sends_back_to(
            &registered,
            "https://evil.example/api/mcp/auth_callback"
        ));
        assert!(
            !sends_back_to(&registered, "http://127.0.0.1:3118/callback"),
            "another host"
        );
    }

    #[test]
    fn only_https_and_loopback_are_addresses_to_send_somebody_back_to() {
        assert!(may_be_sent_back_to(
            "https://claude.ai/api/mcp/auth_callback"
        ));
        assert!(may_be_sent_back_to("http://127.0.0.1:9000/cb"));
        assert!(!may_be_sent_back_to(
            "http://claude.ai/api/mcp/auth_callback"
        ));
        assert!(!may_be_sent_back_to("https://claude.ai/cb#fragment"));
        assert!(!may_be_sent_back_to("https://user:pass@claude.ai/cb"));
        assert!(!may_be_sent_back_to("javascript:alert(1)"));
    }

    #[test]
    fn an_address_on_this_machine_is_http_and_any_other_https() {
        assert_eq!(
            origin_of("acme.localhost:8080"),
            "http://acme.localhost:8080"
        );
        assert_eq!(
            origin_of("Demo-3.XL.yerly.app"),
            "https://demo-3.xl.yerly.app"
        );
    }

    #[test]
    fn the_answer_goes_back_with_the_state_and_who_answered() {
        let sent = sent_back(
            "https://claude.ai/api/mcp/auth_callback?x=1",
            &[("code", "abc")],
            Some("s t"),
            "https://demo-3.xl.yerly.app",
        )
        .expect("an address");
        assert_eq!(
            sent,
            "https://claude.ai/api/mcp/auth_callback?x=1&code=abc&state=s+t&iss=https%3A%2F%2Fdemo-3.xl.yerly.app"
        );
    }
}
