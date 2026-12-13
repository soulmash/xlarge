//! A customer's shared projects on the portal (spec 178, C54).
//!
//! Read only, through project's door: the tasks and how far they have gone.
//! No rate, no hours, no bill.

use serde::Deserialize;
use xlarge_module_project::published::{SharedProject, SharedTask};
use xlarge_platform::context::Ctx;
use xlarge_platform::error::{AppError, Result};
use xlarge_platform::page::Listing;
use xlarge_platform::registry::{ActionDef, ActionKind};
use xlarge_platform::wire::read;

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct OfProject {
    pub project: String,
}

fn customer(ctx: &Ctx) -> Result<String> {
    ctx.principal()
        .portal
        .clone()
        .ok_or_else(|| AppError::forbidden("portal.only_for_a_customer"))
}

fn out<T: serde::Serialize>(value: &T) -> Result<serde_json::Value> {
    serde_json::to_value(value).map_err(|_| AppError::internal("action.bad_output"))
}

/// Projects shared with this customer.
pub async fn projects(ctx: &Ctx) -> Result<Listing<SharedProject>> {
    let partner = customer(ctx)?;
    let rows = xlarge_module_project::published::shared_projects(ctx.handle(), &partner).await?;
    Ok(Listing {
        rows,
        next_cursor: None,
    })
}

/// Tasks of one project shared with this customer. Another customer's
/// project is not found, the same answer as one nobody has.
pub async fn tasks(ctx: &Ctx, project: &str) -> Result<Listing<SharedTask>> {
    let partner = customer(ctx)?;
    let rows = xlarge_module_project::published::shared_tasks(ctx.handle(), &partner, project)
        .await?
        .ok_or_else(|| AppError::not_found("customer_portal.no_such_project"))?;
    Ok(Listing {
        rows,
        next_cursor: None,
    })
}

pub fn definitions() -> Vec<ActionDef> {
    vec![
        ActionDef {
            name: "customer_portal.projects",
            permission: "customer_portal.portal",
            kind: ActionKind::Read,
            confirm: false,
            script_safe: true,
            summary: "A customer's shared projects and how far the tasks have gone",
            personal: &[],
            handler: |ctx, _input| Box::pin(async move { out(&projects(&ctx).await?) }),
        },
        ActionDef {
            name: "customer_portal.project_tasks",
            permission: "customer_portal.portal",
            kind: ActionKind::Read,
            confirm: false,
            script_safe: true,
            summary: "The tasks of one project shared with this customer",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let asked: OfProject = read(input)?;
                    out(&tasks(&ctx, &asked.project).await?)
                })
            },
        },
    ]
}
