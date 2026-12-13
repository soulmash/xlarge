//! The overdue alert (spec 100, decision 4).
//!
//! An action past its due day tells its person, once. After the owner's
//! days — seven unless they set another number — it tells the manager, once.
//! A rule is written when the workspace does not have it, and left as it is
//! when it does, so one that was turned off stays off. Setting the days
//! rewrites the escalation rule: that is the only way a new number is heard.

use xlarge_platform::context::Ctx;
use xlarge_platform::db::Handle;
use xlarge_platform::error::{AppError, Result};
use xlarge_platform::identity::Role;
use xlarge_platform::notify::{self, Level, NewRule};

use crate::model::Escalation;

pub const DEFAULT_DAYS: i64 = 7;
const MIN_DAYS: i64 = 1;
const MAX_DAYS: i64 = 365;
const SETTING: &str = "the";

const OVERDUE_QUERY: &str = "SELECT record::id(id) AS id, what, due_on AS dueOn, \
     record::id(assignee) AS to FROM capa_action \
     WHERE done = false AND due_on < $today";

/// The id carries the review day, so the next day set on the risk rings once
/// of its own and the day already rung does not ring again.
const RISK_REVIEW_QUERY: &str = "SELECT string::concat(record::id(id), ':', review_on) AS id, \
     title, review_on AS reviewOn FROM risk \
     WHERE state = 'open' AND review_on <= $today";

/// The rule's query is stored text with only `$today` bound, so the days go
/// in as a duration literal: a number this module checked (1 to 365).
fn escalate_query(days: i64) -> String {
    format!(
        "SELECT record::id(id) AS id, what, due_on AS dueOn FROM capa_action \
         WHERE done = false \
         AND due_on < time::format(<datetime> ($today + 'T00:00:00Z') - <duration> '{days}d', '%Y-%m-%d')"
    )
}

fn overdue_rule() -> NewRule {
    NewRule {
        key: "qms.overdue".into(),
        name: "CAPA action overdue".into(),
        query: OVERDUE_QUERY.into(),
        code: "qms.alert.overdue".into(),
        level: Some(Level::Warning),
        role: None,
        link: Some("screen:qms.capas".into()),
    }
}

fn risk_review_rule() -> NewRule {
    NewRule {
        key: "qms.risk_review".into(),
        name: "Risk review due".into(),
        query: RISK_REVIEW_QUERY.into(),
        code: "qms.alert.risk_review".into(),
        level: Some(Level::Warning),
        role: Some(Role::Manager),
        link: Some("screen:qms.risks".into()),
    }
}

fn escalate_rule(days: i64) -> NewRule {
    NewRule {
        key: "qms.escalate".into(),
        name: "CAPA action still overdue".into(),
        query: escalate_query(days),
        code: "qms.alert.escalated".into(),
        level: Some(Level::Danger),
        role: Some(Role::Manager),
        link: Some("screen:qms.capas".into()),
    }
}

/// The rules, and the seven days when nobody has set them. Called from
/// `seed`, not from `seed::once`.
pub async fn sow(handle: &Handle) -> Result<()> {
    let days = ensure_days(handle).await?;
    notify::ensure_rule(handle, overdue_rule()).await?;
    notify::ensure_rule(handle, escalate_rule(days)).await?;
    notify::ensure_rule(handle, risk_review_rule()).await?;
    Ok(())
}

async fn ensure_days(handle: &Handle) -> Result<i64> {
    if let Some(days) = read_days(handle).await? {
        return Ok(days);
    }
    handle
        .conn()
        .query("CREATE type::record('qms_setting', $id) SET escalate_after_days = $days")
        .bind(("id", SETTING.to_string()))
        .bind(("days", DEFAULT_DAYS))
        .await
        .and_then(|response| response.check())
        .map_err(AppError::from)?;
    Ok(DEFAULT_DAYS)
}

async fn read_days(handle: &Handle) -> Result<Option<i64>> {
    let mut response = handle
        .conn()
        .query("SELECT VALUE escalate_after_days FROM type::record('qms_setting', $id)")
        .bind(("id", SETTING.to_string()))
        .await
        .map_err(AppError::from)?;
    response.take(0).map_err(AppError::from)
}

/// The days in force. Seven when the workspace has not written them.
pub async fn escalation(handle: &Handle) -> Result<Escalation> {
    Ok(Escalation {
        days: ensure_days(handle).await?,
    })
}

/// Set the days, and rewrite the escalation rule so the clock uses them.
pub async fn set_escalation(ctx: &Ctx, days: i64) -> Result<Escalation> {
    if !(MIN_DAYS..=MAX_DAYS).contains(&days) {
        return Err(AppError::new("qms.bad_days")
            .with("days", days.to_string())
            .on_field("days"));
    }
    ctx.handle()
        .conn()
        .query("UPSERT type::record('qms_setting', $id) SET escalate_after_days = $days")
        .bind(("id", SETTING.to_string()))
        .bind(("days", days))
        .await
        .and_then(|response| response.check())
        .map_err(AppError::from)?;
    notify::put_rule(ctx.handle(), escalate_rule(days)).await?;
    Ok(Escalation { days })
}
