//! The stages a request moves through (spec 178).

use super::answer;
use xlarge_platform::company::{self, READ_IN};
use xlarge_platform::db::Handle;
use xlarge_platform::error::{AppError, Result};
use xlarge_platform::ids;
use xlarge_platform::page::Page;
use xlarge_platform::registry::{ActionDef, ActionKind};
use xlarge_platform::wire::tidy;

use crate::model::{At, NewStage, Stage, StageChange};

const STAGE_FIELDS: &str = "record::id(id) AS id, record::id(company ?? type::record('company', 'the')) AS company, name, '' AS label, kind, position, \
     archived, version";
const STAGE_KINDS: [&str; 4] = ["new", "in_progress", "done", "cancelled"];

/// A sown stage is named by the dictionary's word for its id until somebody
/// renames it; a stage of the workspace's by the name it was given.
pub fn stage_label(key: &str, name: Option<&str>) -> String {
    let kind = STAGE_KINDS
        .iter()
        .find(|kind| key == **kind || key.ends_with(&format!("_{kind}")))
        .copied()
        .unwrap_or(key);
    name.map_or_else(|| format!("equipment.stage.{kind}"), str::to_string)
}

fn a_stage_kind(kind: &str) -> Result<String> {
    let kind = kind.trim().to_lowercase();
    if STAGE_KINDS.contains(&kind.as_str()) {
        Ok(kind)
    } else {
        Err(AppError::new("equipment.no_such_stage_kind")
            .with("kind", kind)
            .on_field("kind"))
    }
}

/// The workspace's stages, in their order, put away ones included.
pub async fn stages(handle: &Handle) -> Result<Vec<Stage>> {
    seed_stages(handle).await?;
    let (open, companies) = company::bound(handle);
    let mut found = handle
        .company_read()
        .conn()
        .query(format!(
            "SELECT {STAGE_FIELDS} FROM maintenance_stage WHERE {} ORDER BY position, id",
            READ_IN
        ))
        .bind(("xl_open", open))
        .bind(("xl_companies", companies))
        .await
        .map_err(AppError::from)?;
    let mut rows: Vec<Stage> = found.take(0).map_err(AppError::from)?;
    for row in &mut rows {
        row.label = stage_label(&row.id, row.name.as_deref());
    }
    Ok(rows)
}

/// The first stage still in use that stands for this state.
pub(super) async fn stage_for(
    handle: &Handle,
    kind: &str,
    company_id: &str,
) -> Result<Option<String>> {
    Ok(stages(handle)
        .await?
        .into_iter()
        .find(|stage| stage.kind == kind && stage.company == company_id && !stage.archived)
        .map(|stage| stage.id))
}

/// The four stages a workspace starts with, each once: what the module's
/// seed writes.
pub async fn seed_stages(handle: &Handle) -> Result<usize> {
    let company_id = company::write_company(handle, None)?;
    seed_stages_for(handle, &company_id).await
}

pub(super) async fn seed_stages_for(handle: &Handle, company_id: &str) -> Result<usize> {
    company::write_company(handle, Some(company_id))?;
    let mut sown = 0;
    for (kind, position) in [
        ("new", 10),
        ("in_progress", 20),
        ("done", 30),
        ("cancelled", 40),
    ] {
        let key = if company_id == "the" {
            kind.to_string()
        } else {
            format!("{company_id}_{kind}")
        };
        let made: Vec<String> = handle
            .company_read()
            .conn()
            .query(
                "IF !record::exists(type::record('maintenance_stage', $key)) {
                     CREATE type::record('maintenance_stage', $key)
                         SET company = type::record('company', $company),
                             kind = $kind, position = $position RETURN VALUE record::id(id);
                 };",
            )
            .bind(("key", key))
            .bind(("kind", kind.to_string()))
            .bind(("company", company_id.to_string()))
            .bind(("position", position))
            .await
            .map_err(AppError::from)?
            .take(0)
            .unwrap_or_default();
        sown += made.len();
    }
    Ok(sown)
}

/// One stage by id.
async fn stage_by_id(handle: &Handle, id: &str) -> Result<Stage> {
    stages(handle)
        .await?
        .into_iter()
        .find(|stage| stage.id == id.trim())
        .ok_or_else(|| AppError::not_found("equipment.no_such_stage").on_field("id"))
}

/// A stage of the workspace's own, after the last one in use.
pub async fn add_stage(handle: &Handle, input: NewStage) -> Result<Stage> {
    let company_id = company::write_company(handle, None)?;
    let name = input.name.trim();
    if name.is_empty() || name.chars().count() > 80 {
        return Err(AppError::new("equipment.say_the_stage").on_field("name"));
    }
    let kind = a_stage_kind(input.kind.as_deref().unwrap_or("in_progress"))?;
    let last = stages(handle)
        .await?
        .iter()
        .filter(|stage| !stage.archived)
        .map(|stage| stage.position)
        .max()
        .unwrap_or(0);
    let position = input.position.unwrap_or(last + 10);
    if position < 0 {
        return Err(AppError::new("equipment.bad_position").on_field("position"));
    }
    let id = ids::new_id().to_lowercase();
    handle
        .guarded(
            "CREATE type::record('maintenance_stage', $key)
                 SET company = type::record('company', $company),
                     name = $name, kind = $kind, position = $position;",
        )
        .bind("key", id.clone())
        .bind("company", company_id)
        .bind("name", name)
        .bind("kind", kind)
        .bind("position", position)
        .run()
        .await?;
    stage_by_id(handle, &id).await
}

/// A stage renamed, moved, or made to stand for another state, at the
/// version read. It never changes the face of work already in it.
pub async fn update_stage(handle: &Handle, change: StageChange) -> Result<Stage> {
    let held = stage_by_id(handle, &change.id).await?;
    company::write_company(handle, Some(&held.company))?;
    let set_name = change.name.is_some();
    let name = tidy(change.name);
    if name
        .as_deref()
        .is_some_and(|name| name.chars().count() > 80)
    {
        return Err(AppError::new("equipment.say_the_stage").on_field("name"));
    }
    if change.position.is_some_and(|position| position < 0) {
        return Err(AppError::new("equipment.bad_position").on_field("position"));
    }
    let kind = change.kind.as_deref().map(a_stage_kind).transpose()?;
    let version = match change.version {
        Some(version) => version,
        None => stages(handle)
            .await?
            .into_iter()
            .find(|stage| stage.id == change.id.trim())
            .map(|stage| stage.version)
            .ok_or_else(|| AppError::not_found("equipment.no_such_stage").on_field("id"))?,
    };
    handle
        .guarded(
            "LET $done = (UPDATE type::record('maintenance_stage', $id)
                 SET name = IF $set_name THEN $name ELSE name END,
                     kind = IF $set_kind THEN $kind ELSE kind END,
                     position = IF $set_position THEN $position ELSE position END,
                     version = version + 1
                 WHERE version = $version RETURN VALUE id);
             IF array::len($done) = 0 {
                 THROW '{\"code\":\"equipment.stale\",\"field\":\"version\"}'
             };",
        )
        .bind("id", change.id.trim())
        .bind("version", version)
        .bind("set_name", set_name)
        .bind("name", name)
        .bind("set_kind", kind.is_some())
        .bind("kind", kind)
        .bind("set_position", change.position.is_some())
        .bind("position", change.position)
        .run()
        .await?;
    stage_by_id(handle, change.id.trim()).await
}

/// A stage put away or brought back, at the version read. Work already in it
/// stays there; a put-away stage is not offered for a move.
pub async fn set_stage_archived(handle: &Handle, at: At, archived: bool) -> Result<Stage> {
    let held = stage_by_id(handle, &at.id).await?;
    company::write_company(handle, Some(&held.company))?;
    handle
        .guarded(
            "LET $done = (UPDATE type::record('maintenance_stage', $id)
                 SET archived = $archived, version = version + 1
                 WHERE version = $version RETURN VALUE id);
             IF array::len($done) = 0 {
                 THROW '{\"code\":\"equipment.stale\",\"field\":\"version\"}'
             };",
        )
        .bind("id", at.id.trim())
        .bind("version", at.version)
        .bind("archived", archived)
        .run()
        .await?;
    stage_by_id(handle, at.id.trim()).await
}

/// What the stage screens may ask for (spec 178).
pub fn stage_definitions() -> Vec<ActionDef> {
    vec![
        ActionDef {
            name: "equipment.stages",
            permission: "equipment.read",
            kind: ActionKind::Read,
            confirm: false,
            script_safe: true,
            summary: "The workspace's maintenance stages, in their order",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let page: Page = xlarge_platform::wire::read(input)?;
                    let typed = page.searched().map(xlarge_platform::import::fold);
                    let rows: Vec<Stage> = stages(ctx.handle())
                        .await?
                        .into_iter()
                        .filter(|stage| {
                            typed.as_ref().is_none_or(|typed| {
                                xlarge_platform::import::fold(&stage.label).contains(typed)
                                    || stage.name.as_deref().is_some_and(|name| {
                                        xlarge_platform::import::fold(name).contains(typed)
                                    })
                            })
                        })
                        .collect();
                    answer(serde_json::json!({ "rows": rows }))
                })
            },
        },
        ActionDef {
            name: "equipment.add_stage",
            permission: "equipment.write",
            kind: ActionKind::Write,
            confirm: false,
            script_safe: true,
            summary: "Add a maintenance stage of the workspace's own",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let input: NewStage = xlarge_platform::wire::read(input)?;
                    // The one stage made, not the whole list: the web client
                    // reads a list as A2UI messages and would swallow the
                    // screen the form asks to open next.
                    answer(add_stage(ctx.handle(), input).await?)
                })
            },
        },
        ActionDef {
            name: "equipment.update_stage",
            permission: "equipment.write",
            kind: ActionKind::Write,
            confirm: false,
            script_safe: true,
            summary: "Rename a maintenance stage or move it in the order",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let change: StageChange = xlarge_platform::wire::read(input)?;
                    answer(update_stage(ctx.handle(), change).await?)
                })
            },
        },
        ActionDef {
            name: "equipment.archive_stage",
            permission: "equipment.write",
            kind: ActionKind::Write,
            confirm: true,
            script_safe: false,
            summary: "Put a maintenance stage away",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let at: At = xlarge_platform::wire::read(input)?;
                    answer(set_stage_archived(ctx.handle(), at, true).await?)
                })
            },
        },
        ActionDef {
            name: "equipment.restore_stage",
            permission: "equipment.write",
            kind: ActionKind::Write,
            confirm: false,
            script_safe: false,
            summary: "Bring a maintenance stage back",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let at: At = xlarge_platform::wire::read(input)?;
                    answer(set_stage_archived(ctx.handle(), at, false).await?)
                })
            },
        },
    ]
}
