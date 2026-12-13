use super::*;

pub(super) fn definitions() -> Vec<ActionDef> {
    vec![
        ActionDef {
            name: "website.create",
            permission: "website.write",
            kind: ActionKind::Write,
            confirm: false,
            script_safe: false,
            summary: "Add a page",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let input: NewPage =
                        serde_json::from_value(input).map_err(|err| AppError::bad_input(&err))?;
                    out(create(ctx.handle(), input).await?)
                })
            },
        },
        ActionDef {
            name: "website.list",
            permission: "website.read",
            kind: ActionKind::Read,
            confirm: false,
            script_safe: false,
            summary: "A page of pages",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let page: PageQuery = xlarge_platform::wire::read(input.clone())?;
                    let filter: Filter = xlarge_platform::wire::read(input)?;
                    let listing = list(ctx.handle(), page, filter.include_archived).await?;
                    xlarge_platform::page::answer(listing).await
                })
            },
        },
        ActionDef {
            name: "website.get",
            permission: "website.read",
            kind: ActionKind::Read,
            confirm: false,
            script_safe: false,
            summary: "One page by id",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let at: ById =
                        serde_json::from_value(input).map_err(|err| AppError::bad_input(&err))?;
                    out(get(ctx.handle(), &at.id).await?)
                })
            },
        },
        ActionDef {
            name: "website.update",
            permission: "website.write",
            kind: ActionKind::Write,
            confirm: false,
            script_safe: false,
            summary: "Change a page, at the version you read",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let at: At = serde_json::from_value(input.clone())
                        .map_err(|err| AppError::bad_input(&err))?;
                    let change: PageChange =
                        serde_json::from_value(input).map_err(|err| AppError::bad_input(&err))?;
                    ctx.remember(&get(ctx.handle(), &at.id).await?);
                    out(update(ctx.handle(), &at.id, change).await?)
                })
            },
        },
        ActionDef {
            name: "website.archive",
            permission: "website.write",
            kind: ActionKind::Write,
            confirm: true,
            script_safe: false,
            summary: "Put a page away without deleting it",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let at: At =
                        serde_json::from_value(input).map_err(|err| AppError::bad_input(&err))?;
                    ctx.remember(&get(ctx.handle(), &at.id).await?);
                    out(archive(ctx.handle(), &at.id, at.version).await?)
                })
            },
        },
        ActionDef {
            name: "website.restore",
            permission: "website.write",
            kind: ActionKind::Write,
            confirm: false,
            script_safe: false,
            summary: "Bring a page back from the archive",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let at: At =
                        serde_json::from_value(input).map_err(|err| AppError::bad_input(&err))?;
                    ctx.remember(&get(ctx.handle(), &at.id).await?);
                    out(restore(ctx.handle(), &at.id, at.version).await?)
                })
            },
        },
        ActionDef {
            name: "website.save_site",
            permission: "website.write",
            kind: ActionKind::Write,
            confirm: false,
            script_safe: false,
            summary: "Save the site, its theme and its custom domain",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let change: SiteChange =
                        serde_json::from_value(input).map_err(|err| AppError::bad_input(&err))?;
                    let hosts = Hosts::of(&ctx).await?;
                    if let Some(before) = site(&hosts, ctx.handle()).await? {
                        ctx.remember(&before);
                    }
                    out(save_site(&hosts, ctx.handle(), change).await?)
                })
            },
        },
        ActionDef {
            name: "website.save_menu",
            permission: "website.write",
            kind: ActionKind::Write,
            confirm: false,
            script_safe: false,
            summary: "Replace the menu",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let save: MenuSave =
                        serde_json::from_value(input).map_err(|err| AppError::bad_input(&err))?;
                    ctx.remember(&menu(ctx.handle()).await?);
                    out(save_menu(ctx.handle(), save).await?)
                })
            },
        },
        ActionDef {
            name: "website.save_redirect",
            permission: "website.write",
            kind: ActionKind::Write,
            confirm: false,
            script_safe: false,
            summary: "Replace the redirects",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let save: RedirectSave =
                        serde_json::from_value(input).map_err(|err| AppError::bad_input(&err))?;
                    ctx.remember(&redirects(ctx.handle()).await?);
                    out(save_redirects(ctx.handle(), save).await?)
                })
            },
        },
        ActionDef {
            name: "website.save_blocks",
            permission: "website.write",
            kind: ActionKind::Write,
            confirm: false,
            script_safe: false,
            summary: "Replace a page's blocks, at the version you read",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let save: BlocksSave =
                        serde_json::from_value(input).map_err(|err| AppError::bad_input(&err))?;
                    ctx.remember(&get(ctx.handle(), &save.id).await?);
                    out(save_blocks(ctx.handle(), save).await?)
                })
            },
        },
    ]
}
