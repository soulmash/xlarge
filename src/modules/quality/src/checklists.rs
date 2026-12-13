//! Checklists (spec 022).
//!
//! A template and its items in order, each required or not; a template put
//! away is offered for no new run (docs/invariants.md 1082), and its items are
//! listed in their order (1083). A run copies the items as they are the moment
//! it starts (1079), its items are ticked with a note, and it is completed
//! once, with who and when, when every required item is ticked (1094).

use serde::Deserialize;
use surrealdb::types::SurrealValue;
use xlarge_platform::company::{self, READ_AND, READ_IN};
use xlarge_platform::context::Ctx;
use xlarge_platform::db::Handle;
use xlarge_platform::error::{AppError, Result};
use xlarge_platform::ids;
use xlarge_platform::page::{Listing, Page};

use crate::issues::tidy;
use crate::model::{
    At, Item, NewItem, NewTemplate, Run, RunItem, RunSummary, Template, TemplateChange,
    TemplateRow, Ticking,
};

const TEMPLATE_FIELDS: &str = "record::id(id) AS id, name, description, active, version";
const ITEM_FIELDS: &str = "record::id(id) AS id, position, text, required";
const RUN_FIELDS: &str = "record::id(id) AS id, template_name, state, \
     started_by.email AS started_by, <string> started_at AS started_at, \
     IF completed_at = NONE THEN NONE ELSE <string> completed_at END AS completed_at";
const RUN_ITEM_FIELDS: &str = "record::id(id) AS id, position, text, required, ticked, note, \
     IF ticked_by = NONE THEN NONE ELSE ticked_by.email END AS ticked_by, \
     IF ticked_at = NONE THEN NONE ELSE <string> ticked_at END AS ticked_at";

async fn template_row(handle: &Handle, id: &str) -> Result<TemplateRow> {
    let mut response = handle
        .conn()
        .query(format!(
            "SELECT {TEMPLATE_FIELDS} FROM type::record('checklist_template', $id)"
        ))
        .bind(("id", id.trim().to_string()))
        .await
        .map_err(AppError::from)?;
    let found: Option<TemplateRow> = response.take(0).map_err(AppError::from)?;
    found.ok_or_else(|| AppError::not_found("quality.no_such_template").on_field("id"))
}

/// Every template, by name: the ones in use, or all when asked (1082).
pub async fn templates(handle: &Handle, page: &Page) -> Result<Listing<TemplateRow>> {
    let mut response = handle
        .conn()
        .query(format!(
            "SELECT {TEMPLATE_FIELDS} FROM checklist_template ORDER BY active DESC, name LIMIT 1000"
        ))
        .await
        .map_err(AppError::from)?;
    let rows: Vec<TemplateRow> = response.take(0).map_err(AppError::from)?;
    let wanted = page.searched().map(xlarge_platform::import::fold);
    Ok(Listing {
        rows: rows
            .into_iter()
            .filter(|row| {
                wanted
                    .as_deref()
                    .is_none_or(|wanted| xlarge_platform::import::fold(&row.name).contains(wanted))
            })
            .collect(),
        next_cursor: None,
    })
}

/// A template, its items in order (1083) and its runs, newest first.
pub async fn template(handle: &Handle, id: &str) -> Result<Template> {
    let row = template_row(handle, id).await?;
    let (open, companies) = company::bound(handle);
    let mut response = handle
        .conn()
        .query(format!(
            "SELECT {ITEM_FIELDS} FROM checklist_item
                 WHERE template = type::record('checklist_template', $id) ORDER BY position;
             SELECT {RUN_FIELDS} FROM checklist_run
                 WHERE template = type::record('checklist_template', $id) AND {READ_IN}
                 ORDER BY started_at DESC LIMIT 200;"
        ))
        .bind(("xl_open", open))
        .bind(("xl_companies", companies))
        .bind(("id", row.id.clone()))
        .await
        .map_err(AppError::from)?;
    let items: Vec<Item> = response.take(0).map_err(AppError::from)?;
    let runs: Vec<RunSummary> = response.take(1).map_err(AppError::from)?;
    Ok(Template { row, items, runs })
}

pub async fn add_template(ctx: &Ctx, input: NewTemplate) -> Result<Template> {
    let handle = ctx.handle();
    let name =
        tidy(Some(input.name)).ok_or_else(|| AppError::new("field.required").on_field("name"))?;
    let id = ids::new_id();
    handle
        .guarded(
            "CREATE type::record('checklist_template', $id) SET name = $name,
                 description = $description ?? NONE;",
        )
        .bind("id", id.clone())
        .bind("name", name)
        .bind("description", tidy(input.description))
        .run()
        .await?;
    template(handle, &id).await
}

pub async fn update_template(ctx: &Ctx, change: TemplateChange) -> Result<Template> {
    let handle = ctx.handle();
    let found = template_row(handle, &change.id).await?;
    if found.version != change.version {
        return Err(AppError::conflict("quality.stale").on_field("version"));
    }
    handle
        .guarded(
            "LET $changed = (UPDATE type::record('checklist_template', $id) SET
                 name = $name ?? name,
                 description = IF $set_description THEN $description ?? NONE ELSE description END,
                 active = $active ?? active,
                 version = version + 1
             WHERE version = $version RETURN VALUE id);
             IF array::len($changed) = 0 { THROW '{\"code\":\"quality.stale\",\"field\":\"version\"}' };",
        )
        .bind("id", found.id.clone())
        .bind("version", change.version)
        .bind("name", tidy(change.name))
        .bind("set_description", change.description.is_some())
        .bind("description", tidy(change.description.flatten()))
        .bind("active", change.active)
        .run()
        .await?;
    template(handle, &found.id).await
}

/// An item at the end of a template; runs already started keep theirs.
pub async fn add_item(ctx: &Ctx, input: NewItem) -> Result<Item> {
    let handle = ctx.handle();
    let found = template_row(handle, &input.id).await?;
    let text =
        tidy(Some(input.text)).ok_or_else(|| AppError::new("field.required").on_field("text"))?;
    let id = ids::new_id();
    handle
        .guarded(
            "LET $template = type::record('checklist_template', $of);
             LET $next = array::len(SELECT VALUE id FROM checklist_item WHERE template = $template) + 1;
             CREATE type::record('checklist_item', $id) SET template = $template,
                 position = $next, text = $text, required = $required;",
        )
        .bind("of", found.id)
        .bind("id", id.clone())
        .bind("text", text)
        .bind("required", input.required.unwrap_or(true))
        .run()
        .await
        // Two adds can count the same length. The unique place refuses the
        // loser; say so, instead of the database's own duplicate.
        .map_err(|err| {
            if err.code == "db.duplicate" {
                AppError::conflict("quality.item_taken")
            } else {
                err
            }
        })?;
    let mut response = handle
        .conn()
        .query(format!(
            "SELECT {ITEM_FIELDS} FROM type::record('checklist_item', $id)"
        ))
        .bind(("id", id))
        .await
        .map_err(AppError::from)?;
    let written: Option<Item> = response.take(0).map_err(AppError::from)?;
    written.ok_or_else(|| AppError::internal("quality.item_not_written"))
}

pub async fn run(handle: &Handle, id: &str) -> Result<Run> {
    #[derive(Deserialize, SurrealValue)]
    struct Head {
        template: String,
        note: Option<String>,
        completed_by: Option<String>,
        version: i64,
    }
    let (open, companies) = company::bound(handle);
    let mut response = handle
        .conn()
        .query(format!(
            "SELECT {RUN_FIELDS} FROM type::record('checklist_run', $id) WHERE {READ_IN};
             SELECT record::id(template) AS template, note,
                    IF completed_by = NONE THEN NONE ELSE completed_by.email END AS completed_by,
                    version
                 FROM type::record('checklist_run', $id) WHERE {READ_IN};
             SELECT {RUN_ITEM_FIELDS} FROM checklist_run_item
                 WHERE run = type::record('checklist_run', $id) ORDER BY position;"
        ))
        .bind(("xl_open", open))
        .bind(("xl_companies", companies))
        .bind(("id", id.trim().to_string()))
        .await
        .map_err(AppError::from)?;
    let row: Option<RunSummary> = response.take(0).map_err(AppError::from)?;
    let head: Option<Head> = response.take(1).map_err(AppError::from)?;
    let items: Vec<RunItem> = response.take(2).map_err(AppError::from)?;
    let (Some(row), Some(head)) = (row, head) else {
        return Err(AppError::not_found("quality.no_such_run").on_field("id"));
    };
    Ok(Run {
        open: row.state == "open",
        template: head.template,
        note: head.note,
        completed_by: head.completed_by,
        version: head.version,
        items,
        row,
    })
}

/// A run of a template in use, its items copied as they are now (1079).
pub async fn start_run(ctx: &Ctx, template_id: &str) -> Result<Run> {
    let handle = ctx.handle();
    let found = template_row(handle, template_id).await?;
    if !found.active {
        return Err(AppError::new("quality.template_put_away").on_field("id"));
    }
    let id = ids::new_id();
    let company = company::write_company(handle, None)?;
    handle
        .guarded(
            "LET $template = type::record('checklist_template', $of);
             CREATE type::record('checklist_run', $id) SET template = $template,
                 company = type::record('company', $company),
                 template_name = $template.name, started_by = type::record('app_user', $by);
             FOR $item IN (SELECT position, text, required FROM checklist_item
                           WHERE template = $template ORDER BY position) {
                 CREATE checklist_run_item SET run = type::record('checklist_run', $id),
                     position = $item.position, text = $item.text, required = $item.required;
             };",
        )
        .bind("of", found.id)
        .bind("id", id.clone())
        .bind("company", company)
        .bind("by", ctx.principal().user.clone())
        .run()
        .await?;
    run(handle, &id).await
}

/// One item of an open run ticked, by its number, with a note.
pub async fn tick(ctx: &Ctx, input: Ticking) -> Result<RunItem> {
    let handle = ctx.handle();
    let found = run(handle, &input.id).await?;
    if !found.open {
        return Err(AppError::new("quality.run_completed").on_field("id"));
    }
    let item = found
        .items
        .iter()
        .find(|item| item.position == input.position)
        .ok_or_else(|| AppError::not_found("quality.no_such_item").on_field("position"))?;
    handle
        .guarded(
            "UPDATE type::record('checklist_run_item', $item) SET ticked = true,
                 note = $note ?? note, ticked_by = type::record('app_user', $by),
                 ticked_at = time::now();",
        )
        .bind("item", item.id.clone())
        .bind("note", tidy(input.note))
        .bind("by", ctx.principal().user.clone())
        .run()
        .await?;
    run(handle, &found.row.id)
        .await?
        .items
        .into_iter()
        .find(|item| item.position == input.position)
        .ok_or_else(|| AppError::internal("quality.item_not_written"))
}

/// Completed once, when every required item is ticked (1094).
pub async fn complete(ctx: &Ctx, at: At) -> Result<Run> {
    let handle = ctx.handle();
    let found = run(handle, &at.id).await?;
    if found.version != at.version {
        return Err(AppError::conflict("quality.stale").on_field("version"));
    }
    if !found.open {
        return Err(AppError::new("quality.run_completed").on_field("state"));
    }
    if found.items.iter().any(|item| item.required && !item.ticked) {
        return Err(AppError::new("quality.required_items_left").on_field("state"));
    }
    let (open, companies) = company::bound(handle);
    handle
        .guarded(format!(
            "LET $changed = (UPDATE type::record('checklist_run', $id) SET state = 'completed',
                 completed_by = type::record('app_user', $by), completed_at = time::now(),
                 version = version + 1
             WHERE version = $version{READ_AND} RETURN VALUE id);
             IF array::len($changed) = 0 {{ THROW '{{\"code\":\"quality.stale\",\"field\":\"version\"}}' }};"
        ))
        .bind("xl_open", open)
        .bind("xl_companies", companies)
        .bind("id", found.row.id.clone())
        .bind("by", ctx.principal().user.clone())
        .bind("version", at.version)
        .run()
        .await?;
    run(handle, &found.row.id).await
}
