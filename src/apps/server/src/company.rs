//! What this build offers the company's console at the company door, beside
//! the door's own conversations (spec 085): giving a module and taking it
//! back, the price list and a workspace's billing (spec 146), and the list of
//! workspaces made by signing up.
//!
//! The door crate keeps the key, the console's address and its account
//! (`xlarge_door::company`); these routes sit behind the same three
//! (`router_with`). A give is an act in the workspace, through the registry,
//! as the machine acting for `console:<account>`, once per account and retry
//! key, so it is in that workspace's own chain. The list names no person and
//! no address: a workspace's key, its company name, its kind, counts, module
//! keys and moments.

use std::collections::{BTreeMap, BTreeSet};

use axum::{
    Extension, Json, Router,
    extract::{Path, Query, State},
    http::HeaderMap,
    response::{IntoResponse, Response},
    routing::{get, post},
};
use chrono::{DateTime, SecondsFormat, Utc};
use serde::{Deserialize, Serialize};
use xlarge_door::company::{Account, Company, refused_with};
use xlarge_platform::context::Ctx;
use xlarge_platform::db::TenantId;
use xlarge_platform::entitlement;
use xlarge_platform::error::{AppError, Result};
use xlarge_platform::identity;
use xlarge_platform::prices::{self, LineDraft, ListDraft};
use xlarge_platform::sign_up;
use xlarge_platform::support;
use xlarge_platform::tenant;

/// How many sign-ups a page of the list holds.
pub const PAGE: usize = 50;

/// The routes, for `xlarge_door::company::router_with`.
pub fn routes() -> Router<Company> {
    Router::new()
        .route(
            "/company/v1/workspaces/{key}/modules/{module}",
            post(give).delete(take_back),
        )
        .route("/company/v1/workspaces/{key}/plan", post(plan_gone))
        .route("/company/v1/prices", get(price_lists))
        .route("/company/v1/prices/drafts", post(draft_price))
        .route(
            "/company/v1/prices/drafts/{version}/publish",
            post(publish_price),
        )
        .route(
            "/company/v1/workspaces/{key}/billing",
            get(read_billing).post(write_billing),
        )
        .route(
            "/company/v1/workspaces/{key}/company-model",
            get(read_company_model),
        )
        .route(
            "/company/v1/workspaces/{key}/leak-guard",
            get(read_leak_guard),
        )
        .route("/company/v1/renewals", get(renewals))
        .route("/company/v1/transfers", get(transfers))
        .route(
            "/company/v1/workspaces/{key}/transfers/{reference}/received",
            post(receive_transfer),
        )
        .route("/company/v1/sign-ups", get(sign_ups))
}

/// What the console sends to give a module: all of it optional.
#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Giving {
    #[serde(default)]
    pub until: Option<String>,
    #[serde(default)]
    pub also: Vec<String>,
    #[serde(default)]
    pub thread: Option<String>,
    #[serde(default)]
    pub note: Option<String>,
}

/// The workspace a request names, if this server answers for it and it is
/// open; anything else is answered as one that does not exist.
async fn workspace(company: &Company, key: &str) -> Result<TenantId> {
    let tenant =
        TenantId::parse(key).map_err(|_| AppError::not_found("company.no_such_workspace"))?;
    let open = company.workspaces().await?;
    if open.iter().any(|(open, _)| open == &tenant) {
        Ok(tenant)
    } else {
        Err(AppError::not_found("company.no_such_workspace"))
    }
}

/// An act of the console's in a workspace: the registry's action, as the
/// machine acting for the account, once per account and retry key.
async fn act(
    company: &Company,
    account: &str,
    headers: &HeaderMap,
    key: &str,
    action: &str,
    input: serde_json::Value,
) -> Result<serde_json::Value> {
    let tenant = workspace(company, key).await?;
    let retry = xlarge_door::http::retry_key(headers)
        .map(str::trim)
        .filter(|key| !key.is_empty())
        .ok_or_else(|| AppError::new("company.retry_key_required"))?;
    let ctx = Ctx::system(&company.db, &company.files, tenant.as_str())
        .await?
        .acting_for("console", account)?;
    let registry = crate::modules::registry()?;
    xlarge_platform::once::call(&registry, &ctx, action, input, Some(retry)).await
}

/// `POST /company/v1/workspaces/{key}/modules/{module}`: `{until?, also?,
/// thread?, note?}`, with an `Idempotency-Key`.
async fn give(
    State(company): State<Company>,
    Extension(Account(account)): Extension<Account>,
    Path((key, module)): Path<(String, String)>,
    headers: HeaderMap,
    body: Option<Json<Giving>>,
) -> Response {
    let giving = body.map(|Json(giving)| giving).unwrap_or_default();
    let input = serde_json::json!({
        "id": module,
        "until": giving.until,
        "also": giving.also,
        "thread": giving.thread,
        "note": giving.note,
    });
    match act(&company, &account, &headers, &key, "workspace.give", input).await {
        Ok(answer) => {
            tracing::info!(
                account,
                workspace = key,
                module,
                "the console gave a module"
            );
            Json(answer).into_response()
        }
        Err(err) => refused_with(err),
    }
}

/// Who the console says is asking. The door checks the role it is told.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ConsoleRole {
    Agent,
    Owner,
    Manager,
}

impl ConsoleRole {
    fn name(self) -> &'static str {
        match self {
            Self::Agent => "agent",
            Self::Owner => "owner",
            Self::Manager => "manager",
        }
    }

    fn may_publish(self) -> bool {
        matches!(self, Self::Owner | Self::Manager)
    }
}

fn role_of(headers: &HeaderMap) -> Option<ConsoleRole> {
    let raw = headers.get("x-console-role")?.to_str().ok()?.trim();
    match raw.to_ascii_lowercase().as_str() {
        "agent" => Some(ConsoleRole::Agent),
        "owner" => Some(ConsoleRole::Owner),
        "manager" => Some(ConsoleRole::Manager),
        _ => None,
    }
}

fn drafts(role: Option<ConsoleRole>) -> Result<ConsoleRole> {
    role.ok_or_else(|| AppError::forbidden("price.role_required"))
}

fn publishes(role: Option<ConsoleRole>) -> Result<ConsoleRole> {
    match role {
        Some(role) if role.may_publish() => Ok(role),
        Some(ConsoleRole::Agent) => Err(AppError::forbidden("price.agent_cannot_publish")),
        _ => Err(AppError::forbidden("price.role_required")),
    }
}

fn known_prices() -> prices::Known {
    let catalog = xlarge_catalog::apps::catalog();
    prices::Known {
        apps: catalog.apps.iter().map(|app| app.key.clone()).collect(),
        bundles: xlarge_catalog::apps::declared_bundles()
            .iter()
            .map(|name| (*name).to_string())
            .collect(),
    }
}

fn covered_apps() -> BTreeMap<String, BTreeSet<String>> {
    let mut covered = BTreeMap::new();
    for name in xlarge_catalog::apps::declared_bundles() {
        if let Some(apps) = xlarge_catalog::apps::bundle_apps(name) {
            covered.insert((*name).to_string(), apps);
        }
    }
    covered
}

/// `POST /company/v1/workspaces/{key}/plan` no longer sets a plan (spec 146).
/// The old call fails before any write, and names the billing route.
async fn plan_gone(Path(key): Path<String>) -> Response {
    tracing::info!(workspace = key, "the console's old plan call was refused");
    refused_with(
        AppError::gone("plan.gone").with("use", format!("/company/v1/workspaces/{key}/billing")),
    )
}

/// `GET /company/v1/prices`: the published list and any draft.
async fn price_lists(
    State(company): State<Company>,
    Extension(Account(account)): Extension<Account>,
) -> Response {
    match prices::current(&match company.db.platform().await {
        Ok(platform) => platform,
        Err(err) => return refused_with(err),
    })
    .await
    {
        Ok(lists) => {
            tracing::info!(account, "the console read the price lists");
            Json(serde_json::json!({ "lists": lists })).into_response()
        }
        Err(err) => refused_with(err),
    }
}

/// One line of a draft, as the console sends it.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct LineAsked {
    #[serde(default)]
    app: Option<String>,
    #[serde(default)]
    bundle: Option<String>,
    usd: i64,
    lira: i64,
    eur: i64,
    #[serde(default)]
    outside_cap: bool,
}

/// A draft version. Publishing is the other route.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct DraftAsked {
    currency_source: String,
    cap_usd: i64,
    cap_lira: i64,
    cap_eur: i64,
    #[serde(default)]
    proposed_by: Option<String>,
    #[serde(default)]
    sources: Option<String>,
    #[serde(default)]
    note: Option<String>,
    #[serde(default)]
    lines: Vec<LineAsked>,
}

/// `POST /company/v1/prices/drafts`. An agent's key may do this.
async fn draft_price(
    State(company): State<Company>,
    Extension(Account(account)): Extension<Account>,
    headers: HeaderMap,
    Json(asked): Json<DraftAsked>,
) -> Response {
    let role = match drafts(role_of(&headers)) {
        Ok(role) => role,
        Err(err) => return refused_with(err),
    };
    let proposed = asked
        .proposed_by
        .as_deref()
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .unwrap_or(role.name())
        .to_string();
    let draft = ListDraft {
        currency_source: asked.currency_source,
        cap_usd: asked.cap_usd,
        cap_lira: asked.cap_lira,
        cap_eur: asked.cap_eur,
        proposed_by: proposed,
        sources: asked.sources,
        note: asked.note,
        lines: asked
            .lines
            .into_iter()
            .map(|line| LineDraft {
                app: line.app,
                bundle: line.bundle,
                usd: line.usd,
                lira: line.lira,
                eur: line.eur,
                outside_cap: line.outside_cap,
            })
            .collect(),
    };
    let platform = match company.db.platform().await {
        Ok(platform) => platform,
        Err(err) => return refused_with(err),
    };
    match prices::save_draft(
        &platform,
        draft,
        &known_prices(),
        &format!("{account} {}", role.name()),
    )
    .await
    {
        Ok(list) => {
            tracing::info!(
                account,
                role = role.name(),
                version = list.version,
                "the console drafted a price list"
            );
            Json(list).into_response()
        }
        Err(err) => refused_with(err),
    }
}

/// `POST /company/v1/prices/drafts/{version}/publish`. The owner or a manager.
async fn publish_price(
    State(company): State<Company>,
    Extension(Account(account)): Extension<Account>,
    Path(version): Path<i64>,
    headers: HeaderMap,
) -> Response {
    let role = match publishes(role_of(&headers)) {
        Ok(role) => role,
        Err(err) => return refused_with(err),
    };
    let platform = match company.db.platform().await {
        Ok(platform) => platform,
        Err(err) => return refused_with(err),
    };
    match prices::publish(&platform, version, &format!("{account} {}", role.name())).await {
        Ok(list) => {
            tracing::info!(
                account,
                role = role.name(),
                version,
                "the console published a price list"
            );
            Json(list).into_response()
        }
        Err(err) => refused_with(err),
    }
}

/// `GET /company/v1/workspaces/{key}/billing`.
async fn read_billing(
    State(company): State<Company>,
    Extension(Account(account)): Extension<Account>,
    Path(key): Path<String>,
) -> Response {
    if let Err(err) = workspace(&company, &key).await {
        return refused_with(err);
    }
    let platform = match company.db.platform().await {
        Ok(platform) => platform,
        Err(err) => return refused_with(err),
    };
    match prices::billing_of(&platform, &key).await {
        Ok(billing) => {
            tracing::info!(account, workspace = key, "the console read the billing");
            Json(serde_json::json!({ "billing": billing })).into_response()
        }
        Err(err) => refused_with(err),
    }
}

/// The day a counts route reads, `YYYY-MM-DD`; today when omitted.
#[derive(Debug, Deserialize)]
pub struct Day {
    #[serde(default)]
    pub day: Option<String>,
}

/// `GET /company/v1/workspaces/{key}/company-model?day=YYYY-MM-DD`: the
/// company model's counts for one workspace and day (spec 148). Shape only:
/// how many asks, tokens each way and refusals by a limit, never a word.
async fn read_company_model(
    State(company): State<Company>,
    Extension(Account(account)): Extension<Account>,
    Path(key): Path<String>,
    Query(asked): Query<Day>,
) -> Response {
    let tenant = match workspace(&company, &key).await {
        Ok(tenant) => tenant,
        Err(err) => return refused_with(err),
    };
    let day = match asked.day.as_deref() {
        Some(day) => match chrono::NaiveDate::parse_from_str(day, "%Y-%m-%d") {
            Ok(day) => day.format("%Y-%m-%d").to_string(),
            Err(_) => {
                return refused_with(AppError::new("company.bad_day").with("given", day));
            }
        },
        None => Utc::now().format("%Y-%m-%d").to_string(),
    };
    let handle = match company.db.tenant(&tenant).await {
        Ok(handle) => handle,
        Err(err) => return refused_with(err),
    };
    match xlarge_platform::agents::company::counts(&handle, &day).await {
        Ok(counts) => {
            tracing::info!(
                account,
                workspace = key,
                day,
                "the console read the company model's counts"
            );
            Json(serde_json::json!({ "counts": counts })).into_response()
        }
        Err(err) => refused_with(err),
    }
}

/// `GET /company/v1/workspaces/{key}/leak-guard?day=YYYY-MM-DD`: how many
/// calls the leak guard refused for one workspace and day (spec 148, part H).
/// Shape only: `tool_value`, `name` or `pattern:<kind>`, and the tool when it
/// was a tool's value, never a word of what was found.
async fn read_leak_guard(
    State(company): State<Company>,
    Extension(Account(account)): Extension<Account>,
    Path(key): Path<String>,
    Query(asked): Query<Day>,
) -> Response {
    let tenant = match workspace(&company, &key).await {
        Ok(tenant) => tenant,
        Err(err) => return refused_with(err),
    };
    let day = match asked.day.as_deref() {
        Some(day) => match chrono::NaiveDate::parse_from_str(day, "%Y-%m-%d") {
            Ok(day) => day.format("%Y-%m-%d").to_string(),
            Err(_) => {
                return refused_with(AppError::new("company.bad_day").with("given", day));
            }
        },
        None => Utc::now().format("%Y-%m-%d").to_string(),
    };
    let handle = match company.db.tenant(&tenant).await {
        Ok(handle) => handle,
        Err(err) => return refused_with(err),
    };
    match xlarge_platform::agents::guard::incidents(&handle, &day).await {
        Ok(incidents) => {
            tracing::info!(
                account,
                workspace = key,
                day,
                "the console read the leak guard's incidents"
            );
            Json(serde_json::json!({ "incidents": incidents })).into_response()
        }
        Err(err) => refused_with(err),
    }
}

/// `POST /company/v1/workspaces/{key}/billing`, with an `Idempotency-Key`.
/// The owner or a manager. An agent is refused before the write.
async fn write_billing(
    State(company): State<Company>,
    Extension(Account(account)): Extension<Account>,
    Path(key): Path<String>,
    headers: HeaderMap,
    Json(mut body): Json<serde_json::Value>,
) -> Response {
    let role = match publishes(role_of(&headers)) {
        Ok(role) => role,
        Err(err) => return refused_with(err),
    };
    let Some(map) = body.as_object_mut() else {
        return refused_with(AppError::new("action.bad_input"));
    };
    map.insert("role".into(), serde_json::json!(role.name()));
    match act(
        &company,
        &account,
        &headers,
        &key,
        "workspace.set_billing",
        body,
    )
    .await
    {
        Ok(answer) => {
            tracing::info!(
                account,
                role = role.name(),
                workspace = key,
                "the console set the billing"
            );
            Json(answer).into_response()
        }
        Err(err) => refused_with(err),
    }
}

/// `GET /company/v1/transfers`: waiting transfer requests.
async fn transfers(
    State(company): State<Company>,
    Extension(Account(account)): Extension<Account>,
) -> Response {
    let platform = match company.db.platform().await {
        Ok(platform) => platform,
        Err(err) => return refused_with(err),
    };
    match xlarge_platform::pay::waiting(&platform).await {
        Ok(waiting) => {
            tracing::info!(account, "the console listed waiting transfers");
            Json(serde_json::json!({ "transfers": waiting })).into_response()
        }
        Err(err) => refused_with(err),
    }
}

/// `POST /company/v1/workspaces/{key}/transfers/{reference}/received`.
/// The owner or a manager. An agent is refused before the write.
async fn receive_transfer(
    State(company): State<Company>,
    Extension(Account(account)): Extension<Account>,
    Path((key, reference)): Path<(String, String)>,
    headers: HeaderMap,
) -> Response {
    if let Err(err) = publishes(role_of(&headers)) {
        return refused_with(err);
    }
    match act(
        &company,
        &account,
        &headers,
        &key,
        "workspace.receive_transfer",
        serde_json::json!({ "id": reference }),
    )
    .await
    {
        Ok(answer) => {
            tracing::info!(
                account,
                workspace = key,
                "the console marked a transfer received"
            );
            Json(answer).into_response()
        }
        Err(err) => refused_with(err),
    }
}

/// How far ahead `GET /company/v1/renewals` looks. Thirty days when omitted.
#[derive(Debug, Deserialize)]
struct Ahead {
    #[serde(default = "thirty_days")]
    days: i64,
}

fn thirty_days() -> i64 {
    30
}

/// `GET /company/v1/renewals?days=30`: who moves to the published list, and
/// by how much a month.
async fn renewals(
    State(company): State<Company>,
    Extension(Account(account)): Extension<Account>,
    Query(ahead): Query<Ahead>,
) -> Response {
    let platform = match company.db.platform().await {
        Ok(platform) => platform,
        Err(err) => return refused_with(err),
    };
    let today = Utc::now().format("%Y-%m-%d").to_string();
    match prices::due(
        &platform,
        &today,
        ahead.days,
        i64::from(xlarge_platform::plan::trial_days()),
        &covered_apps(),
    )
    .await
    {
        Ok(rows) => {
            tracing::info!(account, days = ahead.days, "the console read the renewals");
            Json(serde_json::json!({ "renewals": rows })).into_response()
        }
        Err(err) => refused_with(err),
    }
}

/// `DELETE /company/v1/workspaces/{key}/modules/{module}`, with an
/// `Idempotency-Key`.
async fn take_back(
    State(company): State<Company>,
    Extension(Account(account)): Extension<Account>,
    Path((key, module)): Path<(String, String)>,
    headers: HeaderMap,
) -> Response {
    let input = serde_json::json!({ "id": module });
    match act(
        &company,
        &account,
        &headers,
        &key,
        "workspace.take_back",
        input,
    )
    .await
    {
        Ok(answer) => {
            tracing::warn!(
                account,
                workspace = key,
                module,
                "the console took a module back"
            );
            Json(answer).into_response()
        }
        Err(err) => refused_with(err),
    }
}

/// Where a page of the list starts: after the sign-up named, which is the
/// `next` of the page before.
#[derive(Debug, Deserialize)]
pub struct Paging {
    #[serde(default)]
    pub after: Option<String>,
}

/// One workspace made by signing up, as the console's list shows it.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SignedUp {
    pub key: String,
    pub name: String,
    pub state: String,
    pub signed_up_at: String,
    pub terms: String,
    pub kind: Option<String>,
    pub people: i64,
    pub modules: Vec<String>,
    /// The paid modules somebody there asked for and waits on.
    pub asked: Vec<String>,
    pub last_sign_in_at: Option<String>,
}

/// A page of the list.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SignUps {
    pub sign_ups: Vec<SignedUp>,
    /// Where the next page starts, when there is one.
    pub next: Option<String>,
}

/// The cursor a page hands on: the last row's moment and key.
fn cursor_of(row: &sign_up::SignedUp) -> String {
    format!(
        "{}~{}",
        row.at.to_rfc3339_opts(SecondsFormat::Micros, true),
        row.tenant
    )
}

fn cursor(text: &str) -> Option<(DateTime<Utc>, String)> {
    let (at, tenant) = text.split_once('~')?;
    let at = DateTime::parse_from_rfc3339(at).ok()?.with_timezone(&Utc);
    Some((at, tenant.to_string()))
}

/// `GET /company/v1/sign-ups?after=<next>`: the workspaces this server made
/// by signing up, newest first, fifty a page.
async fn sign_ups(
    State(company): State<Company>,
    Extension(Account(account)): Extension<Account>,
    Query(paging): Query<Paging>,
) -> Response {
    match listed(&company, paging.after.as_deref(), PAGE).await {
        Ok(page) => {
            tracing::info!(account, "the console read the sign-ups");
            Json(page).into_response()
        }
        Err(err) => refused_with(err),
    }
}

/// The page itself, `most` to a page.
pub async fn listed(company: &Company, after: Option<&str>, most: usize) -> Result<SignUps> {
    let before = match after {
        None => None,
        Some(text) => Some(cursor(text).ok_or_else(|| AppError::new("company.bad_cursor"))?),
    };
    let rows = sign_up::page(&company.db, before, most + 1).await?;
    let more = rows.len() > most;
    let rows: Vec<_> = rows.into_iter().take(most).collect();
    let next = if more {
        rows.last().map(cursor_of)
    } else {
        None
    };
    let records = tenant::list(&company.db).await?;
    let served = company.workspaces().await?;
    let mut sign_ups = Vec::new();
    for row in &rows {
        let Some(record) = records.iter().find(|record| record.key == row.tenant) else {
            continue;
        };
        let id = record.id()?;
        let open = served.iter().any(|(open, _)| open == &id);
        let mut said = SignedUp {
            key: record.key.clone(),
            name: record.name.clone(),
            state: record.state.clone(),
            signed_up_at: row.at.to_rfc3339_opts(SecondsFormat::Secs, true),
            terms: row.terms.clone(),
            kind: None,
            people: 0,
            modules: Vec::new(),
            asked: Vec::new(),
            last_sign_in_at: None,
        };
        // A workspace that is closed or gone is listed by its row alone.
        if open {
            let handle = company.db.tenant(&id).await?;
            let (people, last) = identity::people_and_last_sign_in(&handle).await?;
            said.people = people;
            said.last_sign_in_at = last.map(|at| at.to_rfc3339_opts(SecondsFormat::Secs, true));
            said.kind = crate::workspace::kind_of(&handle).await?;
            said.modules = entitlement::live(&company.db, &record.key)
                .await?
                .into_iter()
                .collect();
            said.asked = support::waiting_about(&handle, "workspace.module:")
                .await?
                .into_iter()
                .filter_map(|screen| screen.strip_prefix("workspace.module:").map(str::to_string))
                .collect();
        }
        sign_ups.push(said);
    }
    Ok(SignUps { sign_ups, next })
}
