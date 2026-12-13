//! The company door (spec 036): what Yerly Tech's support console reads of a server
//! built on this door, and the console's acts on it.
//!
//! The console holds no product code and no connection to the product's
//! database; it asks here. The door listens on a port of its own that the
//! front door does not forward, and answers the console alone, twice over: the
//! request carries the console's key (`Authorization: Bearer <key>`), of which
//! the server keeps only the SHA-256, in a file the operator writes on the server
//! and that is read at every request; and it comes from the address the
//! console's container has, looked up again for every request, since a
//! container that restarts comes back at another. Anything else is refused,
//! the same way every time, whatever was missing. The same rules as Yerly's
//! door (Yerly's spec 014), so the console meets one kind of door.
//!
//! A read that shows a person's words, and every act, names the console
//! account that asks (`X-Console-Account`, a ULID); an act runs through the
//! workspace's registry as the machine acting for `console:<account>`
//! (`Ctx::acting_for`), once per account and retry key (`once::call`). The
//! product calls nobody: the console comes here (ADR 0016).

use std::net::{IpAddr, SocketAddr};
use std::path::PathBuf;

use axum::{
    Json, Router,
    extract::{ConnectInfo, Path, Query, Request, State},
    http::{HeaderMap, StatusCode, header},
    middleware::Next,
    response::{IntoResponse, Response},
    routing::{get, post},
};
use chrono::SecondsFormat;
use serde::Serialize;
use xlarge_platform::context::Ctx;
use xlarge_platform::db::{Db, TenantId};
use xlarge_platform::error::{AppError, Result};
use xlarge_platform::files::Store;
use xlarge_platform::identity;
use xlarge_platform::support;
use xlarge_platform::tenant::{self, State as Lifecycle};

use crate::workspaces::Served;

/// What the door is given at start.
#[derive(Clone)]
pub struct Company {
    pub db: Db,
    pub files: Store,
    /// The workspaces this server answers for: its own, or every one under
    /// its domain.
    pub served: Served,
    /// The SHA-256 of the console's key, lowercase hex, read at every request,
    /// so a new key needs no restart. Missing or empty, the door answers
    /// nobody.
    pub key_digest_file: Option<PathBuf>,
    /// The console, by the name its container has on the network both share,
    /// or by address.
    pub console: String,
    /// The commit this server was built from, when the stack says it.
    pub commit: Option<String>,
}

pub fn router(company: Company) -> Router {
    router_with(company, Router::new())
}

/// The company door with the product's own routes beside the door's (spec
/// 085): a product that offers the console more than conversations, as
/// xlarge gives its modules, adds them here. They sit behind the same key, the
/// same address and the same console account as the door's own, and their
/// handlers read the account as `Extension<Account>`.
pub fn router_with(company: Company, theirs: Router<Company>) -> Router {
    // What shows a person's words or acts names the console account that asks;
    // the counts do not.
    let named = Router::new()
        .route("/company/v1/support", get(conversations))
        .route("/company/v1/support/{id}/reply", post(reply))
        .merge(theirs)
        .layer(axum::middleware::from_fn(an_account));
    Router::new()
        .route("/company/v1/summary", get(summary))
        .merge(named)
        // Every request is let in or refused before anything is routed, so a
        // stranger meets the same refusal on every path.
        .layer(axum::middleware::from_fn_with_state(
            company.clone(),
            let_in,
        ))
        .with_state(company)
}

/// The console account that asks, by its id: a ULID, as the console's own
/// record names it.
#[derive(Debug, Clone)]
pub struct Account(pub String);

/// A ULID: 26 characters of Crockford's base 32, in capitals.
fn an_account_id(text: &str) -> bool {
    text.len() == 26
        && text
            .chars()
            .all(|c| c.is_ascii_digit() || (c.is_ascii_uppercase() && !"ILOU".contains(c)))
}

/// A request that names no console account is refused as a stranger is.
async fn an_account(mut request: Request, next: Next) -> Response {
    let id = request
        .headers()
        .get("x-console-account")
        .and_then(|value| value.to_str().ok())
        .map(str::trim)
        .filter(|id| an_account_id(id))
        .map(String::from);
    match id {
        Some(id) => {
            request.extensions_mut().insert(Account(id));
            next.run(request).await
        }
        None => {
            tracing::warn!("the company door refused a request naming no console account");
            StatusCode::FORBIDDEN.into_response()
        }
    }
}

/// The console, with its key, from its address; everybody else the refusal.
async fn let_in(State(company): State<Company>, request: Request, next: Next) -> Response {
    let peer = request
        .extensions()
        .get::<ConnectInfo<SocketAddr>>()
        .map(|ConnectInfo(at)| at.ip());
    // Both are asked whatever the first says, so how long a refusal takes
    // does not tell which one it was.
    let key = company.key_holds(request.headers());
    let from = from_the_console(&company.console, peer).await;
    match (from, key) {
        (true, Ok(())) => next.run(request).await,
        (from, key) => {
            // The log says why, and never what the request carried.
            // Whose connection it was, by the console's or not: never a
            // person's address, which a log line here would never have anyway.
            let connection = if from {
                "the console's"
            } else {
                "not the console's"
            };
            let key = key.err().unwrap_or("the console's");
            let peer = peer.map(|at| at.to_string()).unwrap_or_default();
            tracing::warn!(peer, connection, key, "the company door refused a request");
            StatusCode::FORBIDDEN.into_response()
        }
    }
}

impl Company {
    /// Whether the request carries the key whose digest is kept.
    fn key_holds(&self, headers: &HeaderMap) -> std::result::Result<(), &'static str> {
        let kept = self
            .key_digest_file
            .as_ref()
            .and_then(|file| std::fs::read_to_string(file).ok())
            .map(|text| text.trim().to_ascii_lowercase())
            .filter(|digest| !digest.is_empty())
            .ok_or("no key's digest is kept")?;
        let key = headers
            .get(header::AUTHORIZATION)
            .and_then(|value| value.to_str().ok())
            .and_then(|value| value.strip_prefix("Bearer "))
            .map(str::trim)
            .filter(|key| !key.is_empty())
            .ok_or("no key")?;
        if same(identity::digest_of(key).as_bytes(), kept.as_bytes()) {
            Ok(())
        } else {
            Err("another key")
        }
    }

    /// The workspaces this server answers for that are open: its own, or
    /// every one under its domain on a trial or in use.
    pub async fn workspaces(&self) -> Result<Vec<(TenantId, String)>> {
        let all = tenant::list(&self.db).await?;
        let mut open = Vec::new();
        for record in all {
            let lives = matches!(record.state()?, Lifecycle::Trial | Lifecycle::Active);
            let ours = match &self.served {
                Served::One(tenant) => tenant.as_str() == record.key,
                Served::ByHost { .. } => true,
            };
            if lives && ours {
                open.push((record.id()?, record.name));
            }
        }
        Ok(open)
    }
}

/// Equal bytes, compared in the same time wherever the first difference is.
fn same(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let difference = a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y));
    std::hint::black_box(difference) == 0
}

/// Whether a connection comes from the console: its address, or one its name
/// has now. Never remembered between requests.
async fn from_the_console(console: &str, peer: Option<IpAddr>) -> bool {
    let Some(peer) = peer.map(|at| at.to_canonical()) else {
        return false;
    };
    if let Ok(address) = console.parse::<IpAddr>() {
        return address.to_canonical() == peer;
    }
    match tokio::net::lookup_host((console, 0)).await {
        Ok(mut found) => found.any(|at| at.ip().to_canonical() == peer),
        Err(err) => {
            tracing::warn!(console, error = %err, "the console's name did not resolve");
            false
        }
    }
}

/// The answer, in the names the console reads.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Summary {
    pub read_at: String,
    pub server: Server,
    /// Absent when the database does not answer.
    pub support: Option<Waiting>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Server {
    pub commit: Option<String>,
    pub database_answers: bool,
    pub workspaces: Option<usize>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Waiting {
    /// Conversations not yet answered, across every workspace.
    pub unanswered: i64,
}

/// `GET /company/v1/summary`: the server, and how many conversations wait.
async fn summary(State(company): State<Company>) -> Response {
    let now = company.db.clock().now();
    let mut answer = Summary {
        read_at: now.to_rfc3339_opts(SecondsFormat::Secs, true),
        server: Server {
            commit: company.commit.clone(),
            database_answers: company.db.answers().await,
            workspaces: None,
        },
        support: None,
    };
    if answer.server.database_answers {
        match counted(&company).await {
            Ok((workspaces, unanswered)) => {
                answer.server.workspaces = Some(workspaces);
                answer.support = Some(Waiting { unanswered });
                return Json(answer).into_response();
            }
            Err(err) => {
                tracing::error!(code = %err.code, "the company door could not count");
                answer.server.database_answers = false;
            }
        }
    }
    (StatusCode::SERVICE_UNAVAILABLE, Json(answer)).into_response()
}

async fn counted(company: &Company) -> Result<(usize, i64)> {
    let workspaces = company.workspaces().await?;
    let mut unanswered = 0;
    for (tenant, _) in &workspaces {
        let handle = company.db.tenant(tenant).await?;
        unanswered += support::waiting(&handle).await?;
    }
    Ok((workspaces.len(), unanswered))
}

/// A conversation, as the console's page shows it: the writer by name and
/// role, never by address, kept by neither side's record but the workspace's.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Conversation {
    /// `<workspace>.<thread>`: a workspace's key holds no dot.
    pub id: String,
    pub workspace: WorkspaceName,
    pub name: String,
    pub role: String,
    pub screen: Option<String>,
    pub state: String,
    pub created_at: String,
    pub updated_at: String,
    pub messages: Vec<Said>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceName {
    pub key: String,
    pub name: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Said {
    /// `person` or `team`.
    pub side: String,
    pub text: String,
    pub at: String,
}

#[derive(Debug, serde::Deserialize)]
struct Asked {
    /// `open` (waiting for the team) or `answered`; both when absent.
    #[serde(default)]
    state: Option<String>,
}

/// `GET /company/v1/support?state=open|answered`: the conversations of every
/// workspace this server answers for, the one moved last first.
async fn conversations(
    State(company): State<Company>,
    axum::Extension(Account(account)): axum::Extension<Account>,
    Query(asked): Query<Asked>,
) -> Response {
    let state = match asked.state.as_deref() {
        None | Some("") => None,
        Some(state @ ("open" | "answered")) => Some(state.to_string()),
        Some(_) => return refused_with(AppError::new("company.bad_state").on_field("state")),
    };
    match read(&company, state.as_deref()).await {
        Ok(rows) => {
            tracing::info!(
                account,
                read = rows.len(),
                "the console read the conversations"
            );
            Json(rows).into_response()
        }
        Err(err) => refused_with(err),
    }
}

async fn read(company: &Company, state: Option<&str>) -> Result<Vec<Conversation>> {
    let stamp = |at: chrono::DateTime<chrono::Utc>| at.to_rfc3339_opts(SecondsFormat::Secs, true);
    let mut rows = Vec::new();
    for (tenant, name) in company.workspaces().await? {
        let handle = company.db.tenant(&tenant).await?;
        for thread in support::for_the_team(&handle, state).await? {
            rows.push(Conversation {
                id: format!("{}.{}", tenant.as_str(), thread.id),
                workspace: WorkspaceName {
                    key: tenant.as_str().to_string(),
                    name: name.clone(),
                },
                name: thread.name,
                role: thread.role,
                screen: thread.screen,
                state: thread.state,
                created_at: stamp(thread.created_at),
                updated_at: stamp(thread.updated_at),
                messages: thread
                    .messages
                    .into_iter()
                    .map(|message| Said {
                        side: message.side,
                        text: message.text,
                        at: stamp(message.at),
                    })
                    .collect(),
            });
        }
    }
    rows.sort_by(|a, b| b.updated_at.cmp(&a.updated_at));
    Ok(rows)
}

#[derive(Debug, serde::Deserialize)]
struct Answering {
    #[serde(default)]
    text: String,
}

/// `POST /company/v1/support/{id}/reply`: `{text}`, with an `Idempotency-Key`;
/// the team's answer, which shows in the writer's messages and rings their
/// bell. Answered with the conversation's id and state, and a repeat says so.
async fn reply(
    State(company): State<Company>,
    axum::Extension(Account(account)): axum::Extension<Account>,
    Path(id): Path<String>,
    headers: HeaderMap,
    Json(answering): Json<Answering>,
) -> Response {
    let Some((workspace, thread)) = id.split_once('.') else {
        return refused_with(AppError::not_found("support.not_found"));
    };
    let Ok(tenant) = TenantId::parse(workspace) else {
        return refused_with(AppError::not_found("support.not_found"));
    };
    let known = match company.workspaces().await {
        Ok(open) => open.iter().any(|(open, _)| open == &tenant),
        Err(err) => return refused_with(err),
    };
    if !known {
        return refused_with(AppError::not_found("support.not_found"));
    }
    let Some(key) = crate::http::retry_key(&headers)
        .map(str::trim)
        .filter(|key| !key.is_empty())
    else {
        return refused_with(AppError::new("company.retry_key_required"));
    };
    let acted = async {
        let ctx = Ctx::system(&company.db, &company.files, tenant.as_str())
            .await?
            .acting_for("console", &account)?;
        let registry = crate::registry()?;
        xlarge_platform::once::call(
            &registry,
            &ctx,
            "support.reply",
            serde_json::json!({ "thread": thread, "text": answering.text }),
            Some(key),
        )
        .await
    };
    match acted.await {
        Ok(answer) => {
            tracing::info!(account, "the console answered a conversation");
            Json(answer).into_response()
        }
        Err(err) => refused_with(err),
    }
}

/// The product's own code, for the console to say in its words, with the box
/// it names; a server's failure says its code alone.
pub fn refused_with(err: AppError) -> Response {
    let status = StatusCode::from_u16(err.status).unwrap_or(StatusCode::BAD_REQUEST);
    if status.is_server_error() {
        tracing::error!(code = %err.code, "the company door could not answer");
        return (status, Json(serde_json::json!({ "code": err.code }))).into_response();
    }
    let mut said = serde_json::json!({ "code": err.code });
    if let Some(field) = &err.field {
        said["field"] = serde_json::json!(field);
    }
    if !err.params.is_empty() {
        said["params"] = serde_json::json!(err.params);
    }
    (status, Json(said)).into_response()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_account_is_a_ulid_and_nothing_else() {
        assert!(an_account_id("01M49S2PS95KNXM04Y0S5J8QFB"));
        for not in [
            "",
            "01m49s2ps95knxm04y0s5j8qfb",
            "01M49S2PS95KNXM04Y0S5J8QF",
            "01M49S2PS95KNXM04Y0S5J8QFBX",
            "01M49S2PS95KNXM04Y0S5J8QFI",
            "01M49S2PS95KNXM04Y0S5J8QFL",
            "01M49S2PS95KNXM04Y0S5J8QFO",
            "01M49S2PS95KNXM04Y0S5J8QFU",
            "12",
            "console:01M49S2PS95KNXM04",
        ] {
            assert!(!an_account_id(not), "{not}");
        }
    }

    #[test]
    fn same_bytes_and_only_those() {
        assert!(same(b"abc", b"abc"));
        assert!(!same(b"abc", b"abd"));
        assert!(!same(b"abc", b"ab"));
        assert!(same(b"", b""));
    }
}
