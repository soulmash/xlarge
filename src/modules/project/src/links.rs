//! Records a project points at (spec 178, task 55): a purchase order, a
//! transfer, a manufacturing order or an expense. The id and the label are
//! stored as given. This module does not read those tables.

use serde::{Deserialize, Serialize};
use surrealdb::types::SurrealValue;
use xlarge_platform::company::{self, READ_IN};
use xlarge_platform::db::Handle;
use xlarge_platform::error::{AppError, Result};
use xlarge_platform::ids;
use xlarge_platform::page::{self, Cursor, Listing, Page, SortKey, Source};
use xlarge_platform::registry::{ActionDef, ActionKind};
use xlarge_platform::wire::{self, tidy};

use crate::work;

const KINDS: &[&str] = &["purchase", "transfer", "manufacturing", "expense"];

const LINK_FIELDS: &str = "record::id(id) AS id, record::id(company ?? company:the) AS company, record::id(project) AS project, \
     kind, foreign_id, label, version";

#[derive(Debug, Clone, Serialize, Deserialize, SurrealValue)]
#[serde(rename_all = "camelCase")]
pub struct Link {
    pub id: String,
    pub company: String,
    pub project: String,
    pub kind: String,
    pub foreign_id: String,
    pub label: String,
    pub version: i64,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NewLink {
    pub project: String,
    pub kind: String,
    pub foreign_id: String,
    pub label: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
struct LinkQuery {
    #[serde(flatten)]
    page: Page,
    #[serde(default)]
    project: Option<String>,
}

fn clipped(text: String, field: &str, max: usize) -> Result<String> {
    let text =
        tidy(Some(text)).ok_or_else(|| AppError::new("project.link_needed").on_field(field))?;
    if text.chars().count() > max {
        return Err(AppError::new("project.name_too_long").on_field(field));
    }
    Ok(text)
}

async fn read_link(handle: &Handle, id: &str) -> Result<Link> {
    let (open, companies) = company::bound(handle);
    let mut response = handle
        .company_read()
        .conn()
        .query(format!(
            "SELECT {LINK_FIELDS} FROM type::record('project_link', $id) WHERE {READ_IN}"
        ))
        .bind(("id", id.to_string()))
        .bind(("xl_open", open))
        .bind(("xl_companies", companies))
        .await
        .map_err(AppError::from)?;
    let row: Option<Link> = response.take(0).map_err(AppError::from)?;
    row.ok_or_else(|| AppError::not_found("project.no_such_link").with("id", id))
}

pub async fn links(handle: &Handle, page: &Page, project: Option<&str>) -> Result<Listing<Link>> {
    let mut filter = vec![READ_IN];
    if page.searched().is_some() {
        filter.push("fn::fold_key(label) CONTAINS fn::fold_key($query)");
    }
    if project.is_some() {
        filter.push("project = type::record('project', $project)");
    }
    let mut binds = page.query_binds();
    company::extend_binds(handle, &mut binds);
    if let Some(project) = project {
        binds.push(("project", serde_json::json!(project)));
    }
    page::read(
        handle,
        Source {
            table: "project_link",
            fields: LINK_FIELDS,
            order_by: "label",
            sort_key: SortKey::Text,
            newest_first: false,
            filter: &filter,
        },
        page,
        binds,
        |row: &Link| Cursor::at(row.label.clone(), row.id.clone()),
    )
    .await
}

pub async fn add_link(handle: &Handle, input: NewLink) -> Result<Link> {
    let project = work::project_row(handle, &input.project).await?;
    company::write_company(handle, Some(&project.company))?;
    if !KINDS.contains(&input.kind.as_str()) {
        return Err(AppError::new("project.bad_link_kind").on_field("kind"));
    }
    let foreign_id = clipped(input.foreign_id, "foreignId", 80)?;
    let label = clipped(input.label, "label", 120)?;
    let id = ids::new_id();
    handle
        .guarded(
            "CREATE type::record('project_link', $id) SET
                 company = type::record('company', $company),
                 project = type::record('project', $project),
                 kind = $kind, foreign_id = $foreign_id, label = $label",
        )
        .bind("id", &id)
        .bind("company", &project.company)
        .bind("project", &project.id)
        .bind("kind", &input.kind)
        .bind("foreign_id", foreign_id)
        .bind("label", label)
        .run()
        .await
        .map_err(|err| {
            if err.code == "db.duplicate" {
                AppError::new("project.link_already").on_field("foreignId")
            } else {
                err
            }
        })?;
    read_link(handle, &id).await
}

pub fn definitions() -> Vec<ActionDef> {
    vec![
        ActionDef {
            name: "project.links",
            permission: "project.read",
            kind: ActionKind::Read,
            confirm: false,
            script_safe: true,
            summary: "The purchase orders, transfers, manufacturing orders and expenses a project links, or every link",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let asked: LinkQuery = wire::read(input)?;
                    crate::actions::out(
                        &links(ctx.handle(), &asked.page, asked.project.as_deref()).await?,
                    )
                })
            },
        },
        ActionDef {
            name: "project.add_link",
            permission: "project.write",
            kind: ActionKind::Write,
            confirm: false,
            script_safe: false,
            summary: "Link a purchase order, a transfer, a manufacturing order or an expense to a project",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let input: NewLink = wire::read(input)?;
                    crate::actions::out(&add_link(ctx.handle(), input).await?)
                })
            },
        },
    ]
}
