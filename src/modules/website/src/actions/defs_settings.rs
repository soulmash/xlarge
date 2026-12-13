use super::*;

pub(super) fn definitions() -> Vec<ActionDef> {
    vec![
        ActionDef {
            name: "website.create_mail_template",
            permission: "website.write",
            kind: ActionKind::Write,
            confirm: false,
            script_safe: false,
            summary: "Save a mail from the same blocks as a page",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let input: NewMail =
                        serde_json::from_value(input).map_err(|err| AppError::bad_input(&err))?;
                    out(mail::create(ctx.handle(), input).await?)
                })
            },
        },
        ActionDef {
            name: "website.update_mail_template",
            permission: "website.write",
            kind: ActionKind::Write,
            confirm: false,
            script_safe: false,
            summary: "Change a saved mail, at the version you read",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let change: MailChange =
                        serde_json::from_value(input).map_err(|err| AppError::bad_input(&err))?;
                    ctx.remember(&mail::get(ctx.handle(), &change.id).await?);
                    out(mail::update(ctx.handle(), change).await?)
                })
            },
        },
        ActionDef {
            name: "website.get_mail_template",
            permission: "website.read",
            kind: ActionKind::Read,
            confirm: false,
            script_safe: false,
            summary: "One saved mail and its mail-safe preview",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let at: ById =
                        serde_json::from_value(input).map_err(|err| AppError::bad_input(&err))?;
                    out(mail::get(ctx.handle(), &at.id).await?)
                })
            },
        },
        ActionDef {
            name: "website.mail_preview",
            permission: "website.read",
            kind: ActionKind::Read,
            confirm: false,
            script_safe: false,
            summary: "Preview blocks as mail-safe HTML, without saving",
            personal: &[],
            handler: |_ctx, input| {
                Box::pin(async move {
                    let draft: MailDraft =
                        serde_json::from_value(input).map_err(|err| AppError::bad_input(&err))?;
                    out(mail::preview(draft)?)
                })
            },
        },
        ActionDef {
            name: "website.profile_set",
            permission: "website.own",
            kind: ActionKind::Write,
            confirm: false,
            script_safe: false,
            summary: "Turn the signed-in member's public profile on or off, and set its picture",
            personal: &["picture"],
            handler: |ctx, input| {
                Box::pin(async move {
                    let body: profile::ProfileSet =
                        serde_json::from_value(input).map_err(|err| AppError::bad_input(&err))?;
                    let user = ctx.principal().user.clone();
                    out(&profile::set(ctx.handle(), &user, body).await?)
                })
            },
        },
        ActionDef {
            name: "website.site",
            permission: "website.read",
            kind: ActionKind::Read,
            confirm: false,
            script_safe: true,
            summary: "The site row, or nothing when nobody has saved one",
            personal: &[],
            handler: |ctx, _input| {
                Box::pin(async move {
                    let hosts = Hosts::of(&ctx).await?;
                    out(site(&hosts, ctx.handle()).await?)
                })
            },
        },
        ActionDef {
            name: "website.save_shop",
            permission: "website.write",
            kind: ActionKind::Write,
            confirm: false,
            script_safe: false,
            summary: "Save the checkout's legal pages and how long a cart waits",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let setup: cart::ShopSetup =
                        serde_json::from_value(input).map_err(|err| AppError::bad_input(&err))?;
                    let version = cart::save_settings(ctx.handle(), setup).await?;
                    out(serde_json::json!({ "version": version }))
                })
            },
        },
        ActionDef {
            name: "website.shop_setup",
            permission: "website.read",
            kind: ActionKind::Read,
            confirm: false,
            script_safe: true,
            summary: "The shop terms and the checkout pages, for the settings screen",
            personal: &[],
            handler: |ctx, _input| {
                Box::pin(async move { out(cart::shop_setup(ctx.handle()).await?) })
            },
        },
        ActionDef {
            name: "website.save_terms",
            permission: "website.write",
            kind: ActionKind::Write,
            confirm: false,
            script_safe: false,
            summary: "Save the merchant's shop terms, or clear them",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let body: cart::TermsSave =
                        serde_json::from_value(input).map_err(|err| AppError::bad_input(&err))?;
                    cart::save_terms(ctx.handle(), &body.terms).await?;
                    out(cart::shop_setup(ctx.handle()).await?)
                })
            },
        },
        ActionDef {
            name: "website.mail_themes",
            permission: "website.read",
            kind: ActionKind::Read,
            confirm: false,
            script_safe: true,
            summary: "The three ready mail themes: plain, newsletter and announcement",
            personal: &[],
            handler: |_ctx, input| {
                Box::pin(async move {
                    let ask: MailThemeAsk =
                        serde_json::from_value(input).map_err(|err| AppError::bad_input(&err))?;
                    out(serde_json::json!({
                        "themes": mail::themes(ask.language.as_deref().unwrap_or("en")),
                    }))
                })
            },
        },
        ActionDef {
            name: "website.redirects",
            permission: "website.read",
            kind: ActionKind::Read,
            confirm: false,
            script_safe: false,
            summary: "The redirects, one page at a time",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let page: PageQuery = xlarge_platform::wire::read(input)?;
                    xlarge_platform::page::answer(
                        crate::parity::list_redirects(ctx.handle(), &page).await?,
                    )
                    .await
                })
            },
        },
        ActionDef {
            name: "website.add_redirect",
            permission: "website.write",
            kind: ActionKind::Write,
            confirm: false,
            script_safe: false,
            summary: "Add a redirect, or replace the one from the same path",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let body: crate::parity::RedirectInput =
                        serde_json::from_value(input).map_err(|err| AppError::bad_input(&err))?;
                    let saved = crate::parity::add_redirect(ctx.handle(), body).await?;
                    // The form's box is `code`. The stored row keeps `status`.
                    out(serde_json::json!({
                        "fromPath": saved.from_path,
                        "toPath": saved.to_path,
                        "code": saved.status,
                    }))
                })
            },
        },
        ActionDef {
            name: "website.remove_redirect",
            permission: "website.write",
            kind: ActionKind::Write,
            confirm: true,
            script_safe: false,
            summary: "Drop the redirect from a path",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let body: crate::parity::RedirectDrop =
                        serde_json::from_value(input).map_err(|err| AppError::bad_input(&err))?;
                    crate::parity::remove_redirect(ctx.handle(), body).await?;
                    out(serde_json::json!({ "removed": true }))
                })
            },
        },
        ActionDef {
            name: "website.visitors",
            permission: "website.read",
            kind: ActionKind::Read,
            confirm: false,
            script_safe: false,
            summary: "Visitors and the pages they opened",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let page: PageQuery = xlarge_platform::wire::read(input)?;
                    xlarge_platform::page::answer(
                        crate::parity::list_visitors(ctx.handle(), &page).await?,
                    )
                    .await
                })
            },
        },
        ActionDef {
            name: "website.set_extra",
            permission: "website.write",
            kind: ActionKind::Write,
            confirm: false,
            script_safe: false,
            summary: "Turn an extra checkout line on or off",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let body: crate::parity::ExtraSave =
                        serde_json::from_value(input).map_err(|err| AppError::bad_input(&err))?;
                    let answer = serde_json::json!({ "key": body.key, "on": body.on });
                    crate::parity::set_extra(ctx.handle(), body).await?;
                    out(answer)
                })
            },
        },
    ]
}
