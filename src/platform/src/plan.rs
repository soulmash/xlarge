//! A workspace's plan (spec 145): what it may use while a trial runs.
//!
//! Users are unlimited (spec 146). What a workspace pays lives on
//! `workspace_billing`, not here. This row keeps the trial: the plan it
//! started on, the one app it keeps, and the days.
//!
//! The row lives in the platform database, with the entitlements, so a
//! workspace cannot grant itself a plan. No row is a server of one's own,
//! where entitlements stay as they were granted and every community module
//! is free. On the hosted service a workspace with no row is marked
//! grandfathered at boot: the plan is named, and nothing it uses is turned
//! off until the operator sets a plan.

use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

use chrono::NaiveDate;

use serde::{Deserialize, Serialize};
use surrealdb::types::SurrealValue;

use crate::context::Ctx;
use crate::db::{Db, Handle};
use crate::error::{AppError, Result};
use crate::identity::{self, UserState};
use crate::tenant::{self, State};

/// Set at boot when the server was started with `XLARGE_PLANS=on`. A test
/// leaves it off, which is a server of one's own.
static ON: AtomicBool = AtomicBool::new(false);

/// The server runs with plans. Called once, at boot, before it serves.
pub fn enable(on: bool) {
    ON.store(on, Ordering::SeqCst);
}

/// Whether this process gives each workspace a plan.
pub fn on() -> bool {
    ON.load(Ordering::SeqCst)
}

/// How many days a sign-up's trial lasts. 30 until boot says otherwise.
static TRIAL_DAYS: AtomicU32 = AtomicU32::new(30);

/// Remember the trial's length. Zero is left as the default: an empty setting
/// and `0` both mean 30.
pub fn set_trial_days(days: u32) {
    if days >= 1 {
        TRIAL_DAYS.store(days, Ordering::SeqCst);
    }
}

/// The trial's length, in days.
pub fn trial_days() -> u32 {
    TRIAL_DAYS.load(Ordering::SeqCst)
}

/// `kurumsal` when the kind is a laboratory and this build has enterprise.
/// Anything else on the hosted service starts on `standart`.
pub fn trial_plan(kind: Option<&str>, has_enterprise: bool) -> &'static str {
    if kind == Some("laboratory") && has_enterprise {
        "kurumsal"
    } else {
        "standart"
    }
}

/// `en`, `de`, or `tr` for anything else, including a language nobody named.
pub fn normalize_language(given: Option<&str>) -> String {
    match given.map(str::trim) {
        Some("en") => "en".into(),
        Some("de") => "de".into(),
        _ => "tr".into(),
    }
}

/// Whole days from `from` to `to`, both `YYYY-MM-DD`. Negative when `to` is earlier.
pub fn days_between(from: &str, to: &str) -> Option<i64> {
    let from = NaiveDate::parse_from_str(from, "%Y-%m-%d").ok()?;
    let to = NaiveDate::parse_from_str(to, "%Y-%m-%d").ok()?;
    Some((to - from).num_days())
}

/// `day` plus `days`, as `YYYY-MM-DD`.
pub fn add_days(day: &str, days: i64) -> Option<String> {
    let date = NaiveDate::parse_from_str(day, "%Y-%m-%d").ok()?;
    let next = date.checked_add_signed(chrono::Duration::days(days))?;
    Some(next.format("%Y-%m-%d").to_string())
}

/// `ucretsiz`, `standart` or `kurumsal`.
pub fn known(plan: &str) -> bool {
    matches!(plan, "ucretsiz" | "standart" | "kurumsal")
}

/// The dictionary code of a plan's name, so each language says its own word.
pub fn name_code(plan: &str) -> String {
    format!("plan.name.{plan}")
}

/// What the operator set, or what the boot wrote for a workspace that had none.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, SurrealValue)]
#[serde(rename_all = "camelCase")]
pub struct WorkspacePlan {
    pub plan: String,
    pub paid_until: Option<String>,
    pub kept_app: Option<String>,
    pub grandfathered: bool,
    /// The day the trial started, where the workspace is, `YYYY-MM-DD`.
    pub trial_started: Option<String>,
    /// The day the trial ends. The workspace is still on the trial that day
    /// until the daily pass moves it.
    pub trial_ends: Option<String>,
    /// `tr`, `en` or `de`: the language the trial's mail is written in.
    pub language: Option<String>,
    /// The last day the apps that were not kept stay readable.
    pub readonly_until: Option<String>,
    pub warned_23: bool,
    pub warned_28: bool,
}

/// What a caller writes. The company door checks the shape before this.
#[derive(Debug, Clone)]
pub struct Draft {
    pub plan: String,
    pub paid_until: Option<String>,
    pub kept_app: Option<String>,
    pub grandfathered: bool,
    pub trial_started: Option<String>,
    pub trial_ends: Option<String>,
    pub language: Option<String>,
    pub readonly_until: Option<String>,
    pub warned_23: bool,
    pub warned_28: bool,
}

impl Draft {
    /// A plan with no trial. What the operator sets, and what a boot marks.
    pub fn of(
        plan: &str,
        paid_until: Option<String>,
        kept_app: Option<String>,
        grandfathered: bool,
    ) -> Self {
        Self {
            plan: plan.into(),
            paid_until,
            kept_app,
            grandfathered,
            trial_started: None,
            trial_ends: None,
            language: None,
            readonly_until: None,
            warned_23: false,
            warned_28: false,
        }
    }

    /// The free plan, keeping whatever the workspace already uses.
    pub fn grandfathered() -> Self {
        Self::of("ucretsiz", None, None, true)
    }
}

const FIELDS: &str = "plan, paid_until, kept_app, grandfathered, \
     trial_started, trial_ends, language, readonly_until, \
     warned_23 ?? false AS warned_23, warned_28 ?? false AS warned_28";

/// The workspace's plan, or none on a server of one's own.
pub async fn of(platform: &Handle, tenant: &str) -> Result<Option<WorkspacePlan>> {
    let mut response = platform
        .conn()
        .query(format!(
            "SELECT {FIELDS} FROM type::record('workspace_plan', $tenant)"
        ))
        .bind(("tenant", tenant.to_string()))
        .await
        .map_err(AppError::from)?;
    response.take(0).map_err(AppError::from)
}

/// A trial still running: the plan a sign-up starts on, and today before the
/// day it ends. No plan is a server of one's own, which is not a trial.
/// Demo follows this (spec 185) without a module opening the platform database.
pub async fn trial_is_open(ctx: &Ctx) -> Result<bool> {
    let Some(plan) = of(&ctx.platform().await?, ctx.tenant().as_str()).await? else {
        return Ok(false);
    };
    let today = ctx.today().to_string();
    Ok(matches!(plan.plan.as_str(), "standart" | "kurumsal")
        && plan
            .trial_ends
            .as_deref()
            .is_some_and(|ends| today.as_str() < ends))
}

/// Write the plan. The same workspace is the same row.
pub async fn keep(db: &Db, tenant: &str, draft: Draft) -> Result<WorkspacePlan> {
    keep_on(&db.platform().await?, tenant, draft).await
}

/// `keep`, through a handle on the platform's database a request already holds.
pub async fn keep_on(platform: &Handle, tenant: &str, draft: Draft) -> Result<WorkspacePlan> {
    platform
        .conn()
        .query(
            "UPSERT type::record('workspace_plan', $tenant) SET
                 plan = $plan, paid_until = $paid_until,
                 kept_app = $kept_app, grandfathered = $grandfathered,
                 trial_started = $trial_started, trial_ends = $trial_ends,
                 language = $language, readonly_until = $readonly_until,
                 warned_23 = $warned_23, warned_28 = $warned_28",
        )
        .bind(("tenant", tenant.to_string()))
        .bind(("plan", draft.plan))
        .bind(("paid_until", draft.paid_until))
        .bind(("kept_app", draft.kept_app))
        .bind(("grandfathered", draft.grandfathered))
        .bind(("trial_started", draft.trial_started))
        .bind(("trial_ends", draft.trial_ends))
        .bind(("language", draft.language))
        .bind(("readonly_until", draft.readonly_until))
        .bind(("warned_23", draft.warned_23))
        .bind(("warned_28", draft.warned_28))
        .await
        .and_then(|response| response.check())
        .map_err(AppError::from)?;
    of(platform, tenant)
        .await?
        .ok_or_else(|| AppError::internal("plan.not_written"))
}

/// The trial has ended: the free plan, the one app it keeps, and the day the
/// others stop being readable. The trial's own days and its mail flags stay,
/// so a second pass can see that this already happened.
pub async fn fall_to_free(
    platform: &Handle,
    tenant: &str,
    kept_app: Option<&str>,
    readonly_until: &str,
) -> Result<WorkspacePlan> {
    platform
        .conn()
        .query(
            "UPDATE type::record('workspace_plan', $tenant) SET
                 plan = 'ucretsiz', paid_until = NONE,
                 kept_app = $kept_app, grandfathered = false,
                 readonly_until = $readonly_until",
        )
        .bind(("tenant", tenant.to_string()))
        .bind(("kept_app", kept_app.map(str::to_string)))
        .bind(("readonly_until", readonly_until.to_string()))
        .await
        .and_then(|response| response.check())
        .map_err(AppError::from)?;
    of(platform, tenant)
        .await?
        .ok_or_else(|| AppError::internal("plan.not_written"))
}

/// The owner chose a different app to keep, during the ninety readable days.
pub async fn set_kept(platform: &Handle, tenant: &str, kept_app: &str) -> Result<()> {
    platform
        .conn()
        .query("UPDATE type::record('workspace_plan', $tenant) SET kept_app = $kept_app")
        .bind(("tenant", tenant.to_string()))
        .bind(("kept_app", kept_app.to_string()))
        .await
        .and_then(|response| response.check())
        .map_err(AppError::from)?;
    Ok(())
}

/// The reminder for this day was queued. `which` is 23 or 28.
///
/// The two statements are written out. A name interpolated into the query
/// is a query body the boundary scan will not accept, and these two columns
/// are the only ones this sets.
pub async fn mark_warned(platform: &Handle, tenant: &str, which: i64) -> Result<()> {
    let response = match which {
        23 => platform
            .conn()
            .query("UPDATE type::record('workspace_plan', $tenant) SET warned_23 = true"),
        28 => platform
            .conn()
            .query("UPDATE type::record('workspace_plan', $tenant) SET warned_28 = true"),
        _ => return Err(AppError::internal("plan.not_written")),
    };
    response
        .bind(("tenant", tenant.to_string()))
        .await
        .and_then(|response| response.check())
        .map_err(AppError::from)?;
    Ok(())
}

/// Mark every workspace that has no plan, and is not deleted, as the free
/// plan keeping what it already uses. Idempotent: a row that is there is
/// left as it is, and no entitlement is written.
pub async fn grandfather_missing(db: &Db) -> Result<usize> {
    let mut marked = 0;
    for record in tenant::list(db).await? {
        if record.state()? == State::Deleted {
            continue;
        }
        if grandfather_if_unset(db, &record.key).await? {
            marked += 1;
        }
    }
    Ok(marked)
}

/// Mark this workspace if it has no plan yet. Returns whether a row was written.
pub async fn grandfather_if_unset(db: &Db, tenant: &str) -> Result<bool> {
    let platform = db.platform().await?;
    if of(&platform, tenant).await?.is_some() {
        return Ok(false);
    }
    keep(db, tenant, Draft::grandfathered()).await?;
    Ok(true)
}

/// People who can sign in and are not deactivated.
///
/// A customer of the portal is a session of kind `portal`, and the company's
/// support is the console actor `console:<account>`. Neither is an `app_user`,
/// so neither is counted.
pub async fn seats_used(handle: &Handle) -> Result<i64> {
    let mut response = handle
        .conn()
        .query(
            "RETURN count(SELECT id FROM app_user
             WHERE state IN ['invited', 'active'])",
        )
        .await
        .map_err(AppError::from)?;
    let counted: Option<i64> = response.take(0).map_err(AppError::from)?;
    Ok(counted.unwrap_or(0))
}

/// How full the plan is, for the owner's People screen.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Seats {
    pub used: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub seats: Option<i64>,
    pub limited: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub plan: Option<String>,
}

/// How many people can sign in. Users are unlimited (spec 146), so the line
/// the People screen shows for a cap stays hidden.
pub async fn seats(ctx: &Ctx) -> Result<Seats> {
    Ok(Seats {
        used: seats_used(ctx.handle()).await?,
        seats: None,
        limited: false,
        plan: None,
    })
}

/// Users are unlimited (spec 146). Inviting the next person is always allowed
/// here; the count is what [`seats`] reports.
pub async fn ensure_seat(ctx: &Ctx) -> Result<()> {
    let _ = seats(ctx).await?;
    Ok(())
}

/// Whether inviting this address, or opening this account again, would add
/// somebody who can sign in.
pub fn adds_a_seat(state: Option<UserState>) -> bool {
    !state.is_some_and(UserState::may_sign_in)
}

/// The state of the person this address already is, or none.
pub async fn state_of(ctx: &Ctx, email: &str) -> Result<Option<UserState>> {
    match identity::get_user(ctx.handle(), email).await {
        Ok(user) => Ok(Some(user.state()?)),
        Err(err) if err.code == "identity.user_not_found" => Ok(None),
        Err(err) => Err(err),
    }
}
