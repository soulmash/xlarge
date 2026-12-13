use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use surrealdb::types::SurrealValue;

use crate::db::Handle;
use crate::error::{AppError, Result};

use super::RULE_VERSION;

/// Which version of the rule this person accepted before writing to another,
/// and when.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, SurrealValue)]
#[serde(rename_all = "camelCase")]
pub struct Accepted {
    pub version: i64,
    pub accepted_at: DateTime<Utc>,
}

/// What this person accepted of the rule, or none before they did.
pub async fn rule_accepted(handle: &Handle, person: &str) -> Result<Option<Accepted>> {
    let mut response = handle
        .conn()
        .query("SELECT version, accepted_at FROM ONLY type::record('chat_rule', $person)")
        .bind(("person", person.to_string()))
        .await
        .map_err(AppError::from)?;
    response.take(0).map_err(AppError::from)
}

/// A person accepts the rule as it is worded now: one-to-one messages are for
/// work alone (A33; a rule of use, not a consent). Kept with its version and
/// moment; accepting another wording than today's is refused.
pub async fn accept_rule(handle: &Handle, person: &str, version: i64) -> Result<Accepted> {
    if version != RULE_VERSION {
        return Err(AppError::conflict("talk.rule_changed").with("version", RULE_VERSION));
    }
    let mut response = handle
        .conn()
        .query(
            "UPSERT type::record('chat_rule', $person)
                 SET person = $person, version = $version, accepted_at = time::now()
             RETURN version, accepted_at",
        )
        .bind(("person", person.to_string()))
        .bind(("version", version))
        .await
        .map_err(AppError::from)?;
    let accepted: Option<Accepted> = response.take(0).map_err(AppError::from)?;
    accepted.ok_or_else(|| AppError::internal("talk.rule_not_kept"))
}

/// Whether this person may write to another: they accepted the rule as it is
/// worded now.
pub async fn may_write_to_people(handle: &Handle, person: &str) -> Result<bool> {
    Ok(rule_accepted(handle, person)
        .await?
        .is_some_and(|accepted| accepted.version == RULE_VERSION))
}
