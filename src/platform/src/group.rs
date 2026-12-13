//! A group of workspaces on one server (spec 083): a head workspace whose
//! owner reads the members' figures together.
//!
//! A workspace joins only when its own owner agrees, from inside it; it
//! leaves by its owner's word; the head's owner asks, takes an ask back, and
//! ends the group. The rows are the platform's (`workspace_group`,
//! `group_member`). A workspace is in one group at most, asked or a member,
//! which the unique index on `group_member.tenant` keeps in the statement that
//! writes it, however many ask at once. The head is a member of its own group.
//!
//! This is the one way a handler reaches a workspace other than its own
//! (`Ctx::in_a_member`): both are members of one group, and the person is an
//! active owner of the other one too, by the same address.

use serde::{Deserialize, Serialize};
use surrealdb::types::SurrealValue;

use crate::db::Handle;
use crate::error::{AppError, Result};

/// How many workspaces a group holds, its head with them.
pub const MOST_MEMBERS: i64 = 20;

/// A group as a workspace in it sees it.
#[derive(Debug, Clone, Serialize, Deserialize, SurrealValue, PartialEq)]
pub struct Group {
    /// The head workspace's key, which names the group.
    pub head: String,
    pub name: String,
    pub members: Vec<Member>,
}

/// One workspace of a group, or one asked to join it.
#[derive(Debug, Clone, Serialize, Deserialize, SurrealValue, PartialEq)]
pub struct Member {
    pub tenant: String,
    /// `asked` or `member`.
    pub state: String,
    pub asked_at: String,
    pub joined_at: Option<String>,
}

const MEMBER_FIELDS: &str = "tenant, state, <string> asked_at AS asked_at, \
     IF joined_at = NONE THEN NONE ELSE <string> joined_at END AS joined_at";

/// The group a workspace is in, or has been asked to join; none otherwise.
pub async fn of(platform: &Handle, tenant: &str) -> Result<Option<Group>> {
    let mut response = platform
        .conn()
        .query(format!(
            "LET $head = (SELECT VALUE head FROM group_member WHERE tenant = $tenant)[0];
             RETURN IF $head = NONE THEN NONE ELSE {{
                 head: $head,
                 name: (SELECT VALUE name FROM type::record('workspace_group', $head))[0],
                 members: (SELECT {MEMBER_FIELDS}, asked_at AS at FROM group_member
                     WHERE head = $head ORDER BY at)
             }} END;"
        ))
        .bind(("tenant", tenant.to_string()))
        .await
        .map_err(AppError::from)?
        .check()
        .map_err(AppError::from)?;
    let found: Option<Group> = response.take(1).map_err(AppError::from)?;
    Ok(found)
}

/// A workspace makes a group with itself at its head.
pub async fn form(
    platform: &Handle,
    head: &str,
    name: &str,
    now: chrono::DateTime<chrono::Utc>,
) -> Result<()> {
    platform
        .guarded(
            "IF array::len(SELECT VALUE id FROM group_member WHERE tenant = $head) > 0 {
                 THROW '{\"code\":\"group.already_in_one\"}';
             };
             CREATE type::record('workspace_group', $head)
                 SET head = $head, name = $name, at = <datetime>$now;
             CREATE group_member SET head = $head, tenant = $head, state = 'member',
                 asked_at = <datetime>$now, joined_at = <datetime>$now;",
        )
        .bind("head", head)
        .bind("name", name.trim())
        .bind("now", now)
        .run()
        .await
        .map_err(|err| taken(err, "group.already_in_one"))?;
    Ok(())
}

/// The head's owner asks another workspace on this server to join.
pub async fn ask(
    platform: &Handle,
    head: &str,
    tenant: &str,
    now: chrono::DateTime<chrono::Utc>,
) -> Result<()> {
    platform
        .guarded(
            "IF array::len(SELECT VALUE id FROM group_member
                     WHERE head = $head AND tenant = $head AND state = 'member') = 0 {
                 THROW '{\"code\":\"group.not_the_head\"}';
             };
             IF $tenant = $head
                 OR array::len(SELECT VALUE id FROM tenant
                     WHERE key = $tenant AND state = 'active') = 0 {
                 THROW '{\"code\":\"group.no_such_workspace\",\"field\":\"workspace\"}';
             };
             IF array::len(SELECT VALUE id FROM group_member WHERE head = $head) >= $most {
                 THROW '{\"code\":\"group.full\"}';
             };
             CREATE group_member SET head = $head, tenant = $tenant, state = 'asked',
                 asked_at = <datetime>$now;",
        )
        .bind("head", head)
        .bind("tenant", tenant.trim())
        .bind("most", MOST_MEMBERS)
        .bind("now", now)
        .run()
        .await
        .map_err(|err| taken(err, "group.taken"))?;
    Ok(())
}

/// A workspace's owner agrees to the group that asked it.
pub async fn agree(
    platform: &Handle,
    tenant: &str,
    now: chrono::DateTime<chrono::Utc>,
) -> Result<()> {
    let mut response = platform
        .conn()
        .query(
            "UPDATE group_member SET state = 'member', joined_at = <datetime>$now
             WHERE tenant = $tenant AND state = 'asked' RETURN VALUE head",
        )
        .bind(("tenant", tenant.to_string()))
        .bind(("now", now))
        .await
        .map_err(AppError::from)?
        .check()
        .map_err(AppError::from)?;
    let heads: Vec<String> = response.take(0).map_err(AppError::from)?;
    if heads.is_empty() {
        return Err(AppError::not_found("group.nothing_asked"));
    }
    Ok(())
}

/// A workspace leaves its group, or turns an ask down: by its own owner's
/// word. The head leaves only by ending the group.
pub async fn leave(platform: &Handle, tenant: &str) -> Result<()> {
    let mut response = platform
        .conn()
        .query("DELETE group_member WHERE tenant = $tenant AND head != $tenant RETURN BEFORE")
        .bind(("tenant", tenant.to_string()))
        .await
        .map_err(AppError::from)?
        .check()
        .map_err(AppError::from)?;
    let gone: Vec<serde_json::Value> = response.take(0).map_err(AppError::from)?;
    if gone.is_empty() {
        return Err(AppError::not_found("group.not_in_one"));
    }
    Ok(())
}

/// The head's owner takes back an ask its workspace has not answered.
pub async fn withdraw(platform: &Handle, head: &str, tenant: &str) -> Result<()> {
    let mut response = platform
        .conn()
        .query(
            "DELETE group_member WHERE head = $head AND tenant = $tenant AND state = 'asked'
             RETURN BEFORE",
        )
        .bind(("head", head.to_string()))
        .bind(("tenant", tenant.to_string()))
        .await
        .map_err(AppError::from)?
        .check()
        .map_err(AppError::from)?;
    let gone: Vec<serde_json::Value> = response.take(0).map_err(AppError::from)?;
    if gone.is_empty() {
        return Err(AppError::not_found("group.nothing_asked"));
    }
    Ok(())
}

/// The head's owner ends the group: every member and every ask with it.
pub async fn end(platform: &Handle, head: &str) -> Result<()> {
    platform
        .guarded(
            "IF array::len(SELECT VALUE id FROM group_member
                     WHERE head = $head AND tenant = $head) = 0 {
                 THROW '{\"code\":\"group.not_the_head\"}';
             };
             DELETE group_member WHERE head = $head;
             DELETE type::record('workspace_group', $head);",
        )
        .bind("head", head)
        .run()
        .await?;
    Ok(())
}

/// A workspace deleted leaves its group; a head deleted ends it.
pub async fn forget(platform: &Handle, tenant: &str) -> Result<()> {
    platform
        .conn()
        .query(
            "DELETE group_member WHERE head = $tenant OR tenant = $tenant;
             DELETE type::record('workspace_group', $tenant);",
        )
        .bind(("tenant", tenant.to_string()))
        .await
        .map_err(AppError::from)?
        .check()
        .map_err(AppError::from)?;
    Ok(())
}

/// Whether two workspaces are both members of one group.
pub async fn together(platform: &Handle, one: &str, other: &str) -> Result<bool> {
    let mut response = platform
        .conn()
        .query(
            "LET $head = (SELECT VALUE head FROM group_member
                 WHERE tenant = $one AND state = 'member')[0];
             RETURN $head != NONE AND array::len(SELECT VALUE id FROM group_member
                 WHERE head = $head AND tenant = $other AND state = 'member') > 0;",
        )
        .bind(("one", one.to_string()))
        .bind(("other", other.to_string()))
        .await
        .map_err(AppError::from)?
        .check()
        .map_err(AppError::from)?;
    let found: Option<bool> = response.take(1).map_err(AppError::from)?;
    Ok(found.unwrap_or(false))
}

/// The unique index's refusal, said as the rule.
fn taken(err: AppError, code: &str) -> AppError {
    if err.code == "db.duplicate" {
        AppError::new(code)
    } else {
        err
    }
}
