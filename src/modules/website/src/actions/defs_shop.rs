use super::*;

pub(super) fn definitions() -> Vec<ActionDef> {
    vec![
        ActionDef {
            name: "website.create_category",
            permission: "website.write",
            kind: ActionKind::Write,
            confirm: false,
            script_safe: false,
            summary: "Add a web category",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let input: NewCategory =
                        serde_json::from_value(input).map_err(|err| AppError::bad_input(&err))?;
                    out(shop::create_category(ctx.handle(), input).await?)
                })
            },
        },
        ActionDef {
            name: "website.update_category",
            permission: "website.write",
            kind: ActionKind::Write,
            confirm: false,
            script_safe: false,
            summary: "Change a web category, at the version you read",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let at: At = serde_json::from_value(input.clone())
                        .map_err(|err| AppError::bad_input(&err))?;
                    let change: CategoryChange =
                        serde_json::from_value(input).map_err(|err| AppError::bad_input(&err))?;
                    ctx.remember(&shop::category(ctx.handle(), &at.id).await?);
                    out(shop::update_category(ctx.handle(), &at.id, change).await?)
                })
            },
        },
        ActionDef {
            name: "website.create_listing",
            permission: "website.write",
            kind: ActionKind::Write,
            confirm: false,
            script_safe: false,
            summary: "Put a product in the shop",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let input: NewListing =
                        serde_json::from_value(input).map_err(|err| AppError::bad_input(&err))?;
                    out(shop::create_listing(ctx.handle(), input).await?)
                })
            },
        },
        ActionDef {
            name: "website.update_listing",
            permission: "website.write",
            kind: ActionKind::Write,
            confirm: false,
            script_safe: false,
            summary: "Change a shop listing, at the version you read",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let at: At = serde_json::from_value(input.clone())
                        .map_err(|err| AppError::bad_input(&err))?;
                    let change: ListingChange =
                        serde_json::from_value(input).map_err(|err| AppError::bad_input(&err))?;
                    ctx.remember(&shop::listing(ctx.handle(), &at.id).await?);
                    out(shop::update_listing(ctx.handle(), &at.id, change).await?)
                })
            },
        },
        ActionDef {
            name: "website.create_delivery",
            permission: "website.write",
            kind: ActionKind::Write,
            confirm: false,
            script_safe: false,
            summary: "Add a delivery method",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let input: NewDelivery =
                        serde_json::from_value(input).map_err(|err| AppError::bad_input(&err))?;
                    out(delivery::create(ctx.handle(), input).await?)
                })
            },
        },
        ActionDef {
            name: "website.update_delivery",
            permission: "website.write",
            kind: ActionKind::Write,
            confirm: false,
            script_safe: false,
            summary: "Change a delivery method, at the version you read",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let at: At = serde_json::from_value(input.clone())
                        .map_err(|err| AppError::bad_input(&err))?;
                    let change: DeliveryChange =
                        serde_json::from_value(input).map_err(|err| AppError::bad_input(&err))?;
                    ctx.remember(&delivery::get(ctx.handle(), &at.id).await?);
                    out(delivery::update(ctx.handle(), &at.id, change).await?)
                })
            },
        },
        ActionDef {
            name: "website.create_blog",
            permission: "website.write",
            kind: ActionKind::Write,
            confirm: false,
            script_safe: false,
            summary: "Add a blog",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let input: NewBlog =
                        serde_json::from_value(input).map_err(|err| AppError::bad_input(&err))?;
                    out(blog::create_blog(ctx.handle(), input).await?)
                })
            },
        },
        ActionDef {
            name: "website.update_blog",
            permission: "website.write",
            kind: ActionKind::Write,
            confirm: false,
            script_safe: false,
            summary: "Change a blog, at the version you read",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let at: At = serde_json::from_value(input.clone())
                        .map_err(|err| AppError::bad_input(&err))?;
                    let change: BlogChange =
                        serde_json::from_value(input).map_err(|err| AppError::bad_input(&err))?;
                    ctx.remember(&blog::blog(ctx.handle(), &at.id).await?);
                    out(blog::update_blog(ctx.handle(), &at.id, change).await?)
                })
            },
        },
        ActionDef {
            name: "website.create_tag",
            permission: "website.write",
            kind: ActionKind::Write,
            confirm: false,
            script_safe: false,
            summary: "Add a blog tag",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let input: NewTag =
                        serde_json::from_value(input).map_err(|err| AppError::bad_input(&err))?;
                    out(blog::create_tag(ctx.handle(), input).await?)
                })
            },
        },
        ActionDef {
            name: "website.update_tag",
            permission: "website.write",
            kind: ActionKind::Write,
            confirm: false,
            script_safe: false,
            summary: "Change a blog tag, at the version you read",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let at: At = serde_json::from_value(input.clone())
                        .map_err(|err| AppError::bad_input(&err))?;
                    let change: TagChange =
                        serde_json::from_value(input).map_err(|err| AppError::bad_input(&err))?;
                    ctx.remember(&blog::tag(ctx.handle(), &at.id).await?);
                    out(blog::update_tag(ctx.handle(), &at.id, change).await?)
                })
            },
        },
        ActionDef {
            name: "website.create_post",
            permission: "website.write",
            kind: ActionKind::Write,
            confirm: false,
            script_safe: false,
            summary: "Add a blog post",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let input: NewPost =
                        serde_json::from_value(input).map_err(|err| AppError::bad_input(&err))?;
                    out(blog::create_post(ctx.handle(), input).await?)
                })
            },
        },
        ActionDef {
            name: "website.update_post",
            permission: "website.write",
            kind: ActionKind::Write,
            confirm: false,
            script_safe: false,
            summary: "Change a blog post, at the version you read",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let at: At = serde_json::from_value(input.clone())
                        .map_err(|err| AppError::bad_input(&err))?;
                    let change: PostChange =
                        serde_json::from_value(input).map_err(|err| AppError::bad_input(&err))?;
                    ctx.remember(&blog::post(ctx.handle(), &at.id).await?);
                    out(blog::update_post(ctx.handle(), &at.id, change).await?)
                })
            },
        },
        ActionDef {
            name: "website.moderate_comment",
            permission: "website.write",
            kind: ActionKind::Write,
            confirm: false,
            script_safe: false,
            summary: "Approve or reject a blog comment, at the version you read",
            personal: &["author", "body"],
            handler: |ctx, input| {
                Box::pin(async move {
                    let at: At = serde_json::from_value(input.clone())
                        .map_err(|err| AppError::bad_input(&err))?;
                    let change: CommentChange =
                        serde_json::from_value(input).map_err(|err| AppError::bad_input(&err))?;
                    ctx.remember(&blog::comment(ctx.handle(), &at.id).await?);
                    out(
                        blog::moderate(ctx.handle(), &at.id, change.version, &change.status)
                            .await?,
                    )
                })
            },
        },
    ]
}
