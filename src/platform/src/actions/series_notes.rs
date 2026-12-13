use crate::error::AppError;
use crate::registry::{ActionDef, ActionKind};

use super::shared::{ById, out, read};

pub(super) fn series() -> Vec<ActionDef> {
    vec![
        // The workspace's number series, the owner's (spec 133).
        ActionDef {
            name: "series.list",
            permission: "series.keep",
            kind: ActionKind::Read,
            confirm: false,
            script_safe: false,
            summary: "Every number series of the workspace's modules: its prefix, its padding, how it restarts and its next number",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let page: crate::page::Page = read(input)?;
                    let typed = page.searched().map(crate::import::fold);
                    let rows: Vec<crate::series::Shown> =
                        crate::series::shown(ctx.handle(), ctx.timezone(), |module| {
                            crate::entitlement::is_platform(module)
                                || ctx.entitled().contains(module)
                        })
                        .await?
                        .into_iter()
                        .filter(|row| {
                            typed.as_ref().is_none_or(|typed| {
                                crate::import::fold(&row.id).contains(typed.as_str())
                                    || crate::import::fold(&row.next_number)
                                        .contains(typed.as_str())
                            })
                        })
                        .collect();
                    out(&crate::page::Listing::of_all(rows, &page))
                })
            },
        },
        ActionDef {
            name: "series.one",
            permission: "series.keep",
            kind: ActionKind::Read,
            confirm: false,
            script_safe: false,
            summary: "One number series and its next number",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let args: ById = read(input)?;
                    crate::series::shown_one(ctx.handle(), &args.id, ctx.timezone())
                        .await?
                        .map(|series| out(&series))
                        .unwrap_or_else(|| {
                            Err(AppError::not_found("series.unknown").with("series", &args.id))
                        })
                })
            },
        },
        ActionDef {
            name: "series.update",
            permission: "series.keep",
            kind: ActionKind::Write,
            confirm: false,
            script_safe: false,
            summary: "Change a number series' prefix and padding, or raise its next number; it never goes back",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let args: crate::series::Changing = read(input)?;
                    out(&crate::series::change(ctx.handle(), ctx.timezone(), args).await?)
                })
            },
        },
    ]
}

pub(super) fn notes() -> Vec<ActionDef> {
    vec![
        // The owner's note on a module's screens (spec 131).
        ActionDef {
            name: "module_notes.list",
            permission: "module_notes.keep",
            kind: ActionKind::Read,
            confirm: false,
            script_safe: false,
            summary: "The owner's notes on the modules' screens, and to whom each is shown",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let page: crate::notes::Paging = read(input)?;
                    out(&crate::notes::page(ctx.handle(), page).await?)
                })
            },
        },
        ActionDef {
            name: "module_notes.note",
            permission: "module_notes.keep",
            kind: ActionKind::Read,
            confirm: false,
            script_safe: false,
            summary: "One module's note",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let args: ById = read(input)?;
                    crate::notes::get(ctx.handle(), &args.id)
                        .await?
                        .map(|note| out(&note))
                        .unwrap_or_else(|| {
                            Err(AppError::not_found("module_notes.no_such_note")
                                .with("id", &args.id))
                        })
                })
            },
        },
        ActionDef {
            name: "module_notes.modules",
            permission: "module_notes.keep",
            kind: ActionKind::Read,
            confirm: false,
            script_safe: false,
            summary: "The modules this workspace has, for a note's picker",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let typed = input
                        .get("query")
                        .and_then(|query| query.as_str())
                        .map(crate::import::fold)
                        .unwrap_or_default();
                    let mut modules: Vec<String> = ctx
                        .entitled()
                        .iter()
                        .filter(|key| !crate::entitlement::is_platform(key))
                        .filter(|key| crate::import::fold(key).contains(typed.as_str()))
                        .cloned()
                        .collect();
                    modules.sort();
                    let rows: Vec<serde_json::Value> = modules
                        .into_iter()
                        .map(|key| serde_json::json!({ "key": key, "name": key }))
                        .collect();
                    Ok(serde_json::json!({ "rows": rows }))
                })
            },
        },
        ActionDef {
            name: "module_notes.write",
            permission: "module_notes.keep",
            kind: ActionKind::Write,
            confirm: false,
            script_safe: false,
            summary: "The owner's note on a module's screens, shown to everybody, the managers or only the owner",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let args: crate::notes::Writing = read(input)?;
                    out(&crate::notes::write(&ctx, args).await?)
                })
            },
        },
        ActionDef {
            name: "module_notes.remove",
            permission: "module_notes.keep",
            kind: ActionKind::Write,
            confirm: true,
            script_safe: false,
            summary: "Take a module's note away",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let args: crate::notes::Removing = read(input)?;
                    crate::notes::remove(&ctx, args).await
                })
            },
        },
    ]
}
