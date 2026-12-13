use super::*;

pub(super) fn definitions() -> Vec<ActionDef> {
    vec![
        ActionDef {
            name: "website.create_posting",
            permission: "website.write",
            kind: ActionKind::Write,
            confirm: false,
            script_safe: false,
            summary: "Add a job posting",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let input: NewPosting =
                        serde_json::from_value(input).map_err(|err| AppError::bad_input(&err))?;
                    out(jobs::create_posting(ctx.handle(), input).await?)
                })
            },
        },
        ActionDef {
            name: "website.update_posting",
            permission: "website.write",
            kind: ActionKind::Write,
            confirm: false,
            script_safe: false,
            summary: "Change a job posting, at the version you read",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let at: At = serde_json::from_value(input.clone())
                        .map_err(|err| AppError::bad_input(&err))?;
                    let change: PostingChange =
                        serde_json::from_value(input).map_err(|err| AppError::bad_input(&err))?;
                    ctx.remember(&jobs::posting(ctx.handle(), &at.id).await?);
                    out(jobs::update_posting(ctx.handle(), &at.id, change).await?)
                })
            },
        },
        ActionDef {
            name: "website.create_pickup",
            permission: "website.write",
            kind: ActionKind::Write,
            confirm: false,
            script_safe: false,
            summary: "Add a pickup point on a delivery method",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let input: NewPickup =
                        serde_json::from_value(input).map_err(|err| AppError::bad_input(&err))?;
                    out(collect::create(ctx.handle(), input).await?)
                })
            },
        },
        ActionDef {
            name: "website.update_pickup",
            permission: "website.write",
            kind: ActionKind::Write,
            confirm: false,
            script_safe: false,
            summary: "Change a pickup point, at the version you read",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let at: At = serde_json::from_value(input.clone())
                        .map_err(|err| AppError::bad_input(&err))?;
                    let change: PickupChange =
                        serde_json::from_value(input).map_err(|err| AppError::bad_input(&err))?;
                    ctx.remember(&collect::get(ctx.handle(), &at.id).await?);
                    out(collect::update(ctx.handle(), &at.id, change).await?)
                })
            },
        },
        ActionDef {
            name: "website.choose_collect",
            permission: "website.write",
            kind: ActionKind::Write,
            confirm: false,
            script_safe: false,
            summary: "Choose a pickup point for an order, from the product page",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let input: CollectChoiceInput =
                        serde_json::from_value(input).map_err(|err| AppError::bad_input(&err))?;
                    out(
                        collect::choose(ctx.handle(), &input.listing, &input.point, &input.order)
                            .await?,
                    )
                })
            },
        },
        ActionDef {
            name: "website.order_collect",
            permission: "website.read",
            kind: ActionKind::Read,
            confirm: false,
            script_safe: false,
            summary: "The pickup point an order shows",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let of: OfOrder =
                        serde_json::from_value(input).map_err(|err| AppError::bad_input(&err))?;
                    out(collect::on_order(ctx.handle(), of).await?)
                })
            },
        },
        ActionDef {
            name: "website.partners",
            permission: "website.read",
            kind: ActionKind::Read,
            confirm: false,
            script_safe: true,
            summary: "The partners the workspace may show on its site",
            personal: &[],
            handler: |ctx, _input| {
                Box::pin(async move {
                    out(serde_json::json!({
                        "rows": showcase::partners(ctx.handle()).await?,
                        "nextCursor": null,
                    }))
                })
            },
        },
        ActionDef {
            name: "website.save_partner",
            permission: "website.write",
            kind: ActionKind::Write,
            confirm: false,
            script_safe: false,
            summary: "Write or change a partner's public page, and whether it is published",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let save: PartnerSave =
                        serde_json::from_value(input).map_err(|err| AppError::bad_input(&err))?;
                    out(&showcase::save_partner(ctx.handle(), save).await?)
                })
            },
        },
        ActionDef {
            name: "website.references",
            permission: "website.read",
            kind: ActionKind::Read,
            confirm: false,
            script_safe: true,
            summary: "The customer references the workspace may show",
            personal: &[],
            handler: |ctx, _input| {
                Box::pin(async move {
                    out(serde_json::json!({
                        "rows": showcase::references(ctx.handle()).await?,
                        "nextCursor": null,
                    }))
                })
            },
        },
        ActionDef {
            name: "website.save_reference",
            permission: "website.write",
            kind: ActionKind::Write,
            confirm: false,
            script_safe: false,
            summary: "Write or change a customer reference, and whether it is published",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let save: ReferenceSave =
                        serde_json::from_value(input).map_err(|err| AppError::bad_input(&err))?;
                    out(&showcase::save_reference(ctx.handle(), save).await?)
                })
            },
        },
    ]
}
