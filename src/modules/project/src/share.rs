//! Sharing a project with its customer (spec 178, C54).
//!
//! The share is one row. The portal reads tasks and progress through
//! [`crate::published`] and nothing else: no rate, no hours, no bill.

use serde::{Deserialize, Serialize};
use surrealdb::types::SurrealValue;
use xlarge_platform::company::{self, READ_AND};
use xlarge_platform::db::Handle;
use xlarge_platform::error::{AppError, Result};
use xlarge_platform::ids;

use crate::work;

/// A project the customer may read: where it stands, as a count.
#[derive(Debug, Clone, Serialize, Deserialize, SurrealValue)]
#[serde(rename_all = "camelCase")]
pub struct SharedProject {
    pub id: String,
    pub name: String,
    pub state: String,
    pub tasks: i64,
    pub done: i64,
    /// "1 / 2", tasks done over tasks.
    pub progress: String,
}

/// One task as the customer reads it. Name and state only.
#[derive(Debug, Clone, Serialize, Deserialize, SurrealValue)]
#[serde(rename_all = "camelCase")]
pub struct SharedTask {
    pub id: String,
    pub name: String,
    pub state: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, SurrealValue)]
#[serde(rename_all = "camelCase")]
struct ShareRow {
    id: String,
    project: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct OfProject {
    #[serde(alias = "id")]
    pub project: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Shared {
    pub id: String,
    pub project: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Unshared {
    pub id: String,
    pub removed: bool,
}

#[derive(Debug, Deserialize, SurrealValue)]
struct Head {
    id: String,
    name: String,
    state: String,
}

#[derive(Debug, Deserialize, SurrealValue)]
struct Progress {
    tasks: i64,
    done: i64,
}

/// Share a project that has a customer. Sharing it again changes nothing.
pub async fn share(handle: &Handle, project: &str) -> Result<Shared> {
    let row = work::project_row(handle, project).await?;
    company::write_company(handle, Some(&row.company))?;
    if row.partner.is_none() {
        return Err(AppError::new("project.share_needs_customer").on_field("partner"));
    }
    if let Some(existing) = share_of(handle, &row.id).await? {
        return Ok(Shared {
            id: existing.id,
            project: existing.project,
        });
    }
    let id = ids::new_id();
    handle
        .guarded(
            "CREATE type::record('project_share', $id) SET
                 company = type::record('company', $company),
                 project = type::record('project', $project)",
        )
        .bind("id", &id)
        .bind("company", &row.company)
        .bind("project", &row.id)
        .run()
        .await?;
    Ok(Shared {
        id,
        project: row.id,
    })
}

/// Withdraw the share. Withdrawing one that is not shared changes nothing.
pub async fn unshare(handle: &Handle, project: &str) -> Result<Unshared> {
    let row = work::project_row(handle, project).await?;
    company::write_company(handle, Some(&row.company))?;
    let existing = share_of(handle, &row.id).await?;
    if let Some(existing) = &existing {
        handle
            .guarded("DELETE type::record('project_share', $id)")
            .bind("id", &existing.id)
            .run()
            .await?;
    }
    Ok(Unshared {
        id: row.id,
        removed: existing.is_some(),
    })
}

async fn share_of(handle: &Handle, project: &str) -> Result<Option<ShareRow>> {
    let (open, companies) = company::bound(handle);
    let mut response = handle
        .company_read()
        .conn()
        .query(format!(
            "SELECT record::id(id) AS id, record::id(project) AS project
             FROM project_share
             WHERE project = type::record('project', $project) {READ_AND}
             LIMIT 1"
        ))
        .bind(("project", project.to_string()))
        .bind(("xl_open", open))
        .bind(("xl_companies", companies))
        .await
        .map_err(AppError::from)?;
    let rows: Vec<ShareRow> = response.take(0).map_err(AppError::from)?;
    Ok(rows.into_iter().next())
}

/// Projects this customer may read, with how many tasks are done.
pub async fn shared_projects(handle: &Handle, partner: &str) -> Result<Vec<SharedProject>> {
    let (open, companies) = company::bound(handle);
    let mut response = handle
        .company_read()
        .conn()
        .query(format!(
            "SELECT record::id(project) AS id, project.name AS name, project.state AS state
             FROM project_share
             WHERE project.partner = type::record('partner', $partner) {READ_AND}
             ORDER BY name"
        ))
        .bind(("partner", partner.to_string()))
        .bind(("xl_open", open))
        .bind(("xl_companies", companies))
        .await
        .map_err(AppError::from)?;
    let heads: Vec<Head> = response.take(0).map_err(AppError::from)?;
    let mut rows = Vec::with_capacity(heads.len());
    for head in heads {
        let (tasks, done) = progress_of(handle, &head.id).await?;
        rows.push(SharedProject {
            id: head.id,
            name: head.name,
            state: head.state,
            tasks,
            done,
            progress: format!("{done} / {tasks}"),
        });
    }
    Ok(rows)
}

/// Tasks of one project, when it is shared with this customer. None when it
/// is not, the same answer as a project nobody has.
pub async fn shared_tasks(
    handle: &Handle,
    partner: &str,
    project: &str,
) -> Result<Option<Vec<SharedTask>>> {
    let (open, companies) = company::bound(handle);
    let mut response = handle
        .company_read()
        .conn()
        .query(format!(
            "SELECT VALUE record::id(project) FROM project_share
             WHERE project = type::record('project', $project)
               AND project.partner = type::record('partner', $partner) {READ_AND};
             SELECT record::id(id) AS id, name, state FROM project_task
             WHERE project = type::record('project', $project) {READ_AND}
             ORDER BY name"
        ))
        .bind(("partner", partner.to_string()))
        .bind(("project", project.to_string()))
        .bind(("xl_open", open))
        .bind(("xl_companies", companies))
        .await
        .map_err(AppError::from)?;
    let shared: Vec<String> = response.take(0).map_err(AppError::from)?;
    if shared.is_empty() {
        return Ok(None);
    }
    let tasks: Vec<SharedTask> = response.take(1).map_err(AppError::from)?;
    Ok(Some(tasks))
}

async fn progress_of(handle: &Handle, project: &str) -> Result<(i64, i64)> {
    let (open, companies) = company::bound(handle);
    let mut response = handle
        .company_read()
        .conn()
        .query(format!(
            "SELECT count() AS tasks, count(state = 'done') AS done
             FROM project_task
             WHERE project = type::record('project', $project) {READ_AND}
             GROUP ALL"
        ))
        .bind(("project", project.to_string()))
        .bind(("xl_open", open))
        .bind(("xl_companies", companies))
        .await
        .map_err(AppError::from)?;
    let rows: Vec<Progress> = response.take(0).map_err(AppError::from)?;
    Ok(rows
        .into_iter()
        .next()
        .map(|row| (row.tasks, row.done))
        .unwrap_or((0, 0)))
}

pub fn definitions() -> Vec<xlarge_platform::registry::ActionDef> {
    use xlarge_platform::registry::{ActionDef, ActionKind};
    use xlarge_platform::wire::read;

    vec![
        ActionDef {
            name: "project.share",
            permission: "project.write",
            kind: ActionKind::Write,
            confirm: false,
            script_safe: false,
            summary: "Share a project with its customer on the portal",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let asked: OfProject = read(input)?;
                    crate::actions::out(&share(ctx.handle(), &asked.project).await?)
                })
            },
        },
        ActionDef {
            name: "project.unshare",
            permission: "project.write",
            kind: ActionKind::Write,
            confirm: false,
            script_safe: false,
            summary: "Stop sharing a project with its customer",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let asked: OfProject = read(input)?;
                    crate::actions::out(&unshare(ctx.handle(), &asked.project).await?)
                })
            },
        },
    ]
}
