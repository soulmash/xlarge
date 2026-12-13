use super::*;

pub(super) fn definitions() -> Vec<ActionDef> {
    vec![
        ActionDef {
            name: "website.create_forum",
            permission: "website.write",
            kind: ActionKind::Write,
            confirm: false,
            script_safe: false,
            summary: "Add a forum",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let input: NewForum =
                        serde_json::from_value(input).map_err(|err| AppError::bad_input(&err))?;
                    out(forum::create_forum(ctx.handle(), input).await?)
                })
            },
        },
        ActionDef {
            name: "website.update_forum",
            permission: "website.write",
            kind: ActionKind::Write,
            confirm: false,
            script_safe: false,
            summary: "Change a forum, at the version you read",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let at: At = serde_json::from_value(input.clone())
                        .map_err(|err| AppError::bad_input(&err))?;
                    let change: ForumChange =
                        serde_json::from_value(input).map_err(|err| AppError::bad_input(&err))?;
                    ctx.remember(&forum::forum(ctx.handle(), &at.id).await?);
                    out(forum::update_forum(ctx.handle(), &at.id, change).await?)
                })
            },
        },
        ActionDef {
            name: "website.ask",
            permission: "website.portal",
            kind: ActionKind::Write,
            confirm: false,
            script_safe: false,
            summary: "A portal customer asks a question on a published forum",
            personal: &["title", "body", "author"],
            handler: |ctx, input| {
                Box::pin(async move {
                    let subject = wish::portal_customer(ctx.principal())?;
                    let input: Ask =
                        serde_json::from_value(input).map_err(|err| AppError::bad_input(&err))?;
                    out(forum::ask(
                        ctx.handle(),
                        &subject,
                        &input.forum,
                        &input.title,
                        &input.body,
                        input.slug.as_deref(),
                        &input.tags,
                    )
                    .await?)
                })
            },
        },
        ActionDef {
            name: "website.reply",
            permission: "website.portal",
            kind: ActionKind::Write,
            confirm: false,
            script_safe: false,
            summary: "A portal customer answers a question",
            personal: &["body", "author"],
            handler: |ctx, input| {
                Box::pin(async move {
                    let subject = wish::portal_customer(ctx.principal())?;
                    let input: Reply =
                        serde_json::from_value(input).map_err(|err| AppError::bad_input(&err))?;
                    out(forum::reply(ctx.handle(), &subject, &input.question, &input.body).await?)
                })
            },
        },
        ActionDef {
            name: "website.vote",
            permission: "website.portal",
            kind: ActionKind::Write,
            confirm: false,
            script_safe: false,
            summary: "A portal customer votes once on a question or an answer",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let subject = wish::portal_customer(ctx.principal())?;
                    let input: ForumBallot =
                        serde_json::from_value(input).map_err(|err| AppError::bad_input(&err))?;
                    out(forum::vote(
                        ctx.handle(),
                        &subject,
                        &input.kind,
                        &input.target,
                        input.direction,
                    )
                    .await?)
                })
            },
        },
        ActionDef {
            name: "website.accept_answer",
            permission: "website.portal",
            kind: ActionKind::Write,
            confirm: false,
            script_safe: false,
            summary: "The person who asked accepts one answer",
            personal: &["title", "body", "author"],
            handler: |ctx, input| {
                Box::pin(async move {
                    let subject = wish::portal_customer(ctx.principal())?;
                    let input: AcceptAnswer =
                        serde_json::from_value(input).map_err(|err| AppError::bad_input(&err))?;
                    ctx.remember(&forum::question(ctx.handle(), &input.question).await?);
                    out(forum::accept(
                        ctx.handle(),
                        &subject,
                        &input.question,
                        &input.answer,
                        input.version,
                    )
                    .await?)
                })
            },
        },
        ActionDef {
            name: "website.moderate_question",
            permission: "website.write",
            kind: ActionKind::Write,
            confirm: false,
            script_safe: false,
            summary: "Hide or show a forum question, at the version you read",
            personal: &["title", "body", "author"],
            handler: |ctx, input| {
                Box::pin(async move {
                    let change: ModeratePost =
                        serde_json::from_value(input).map_err(|err| AppError::bad_input(&err))?;
                    ctx.remember(&forum::question(ctx.handle(), &change.id).await?);
                    out(forum::hide_question(
                        ctx.handle(),
                        &change.id,
                        change.version,
                        change.hidden,
                    )
                    .await?)
                })
            },
        },
        ActionDef {
            name: "website.moderate_answer",
            permission: "website.write",
            kind: ActionKind::Write,
            confirm: false,
            script_safe: false,
            summary: "Hide or show a forum answer, at the version you read",
            personal: &["body", "author"],
            handler: |ctx, input| {
                Box::pin(async move {
                    let change: ModeratePost =
                        serde_json::from_value(input).map_err(|err| AppError::bad_input(&err))?;
                    ctx.remember(&forum::answer(ctx.handle(), &change.id).await?);
                    out(
                        forum::hide_answer(ctx.handle(), &change.id, change.version, change.hidden)
                            .await?,
                    )
                })
            },
        },
        ActionDef {
            name: "website.karma",
            permission: "website.portal",
            kind: ActionKind::Read,
            confirm: false,
            script_safe: false,
            summary: "A portal customer's own forum karma",
            personal: &[],
            handler: |ctx, _input| {
                Box::pin(async move {
                    let subject = wish::portal_customer(ctx.principal())?;
                    let karma = forum::karma_of(ctx.handle(), &subject).await?;
                    Ok(serde_json::json!({ "karma": karma }))
                })
            },
        },
    ]
}
