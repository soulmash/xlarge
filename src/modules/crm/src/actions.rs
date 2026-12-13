//! What this module publishes (spec 091, spec 175): leads and their pipeline,
//! their activities, won to a partner and a quote, the figures, the form's
//! settings, and the owner's WhatsApp switch. The form itself is the server's
//! door (`inquiry_form.rs`).

use serde::Serialize;
use xlarge_platform::error::{AppError, Result};
use xlarge_platform::page::Page;
use xlarge_platform::registry::{ActionDef, ActionKind, SubjectDef};
use xlarge_platform::wire::read;

use crate::deals;
use crate::merge;
use crate::model::{
    At, ById, DealFilter, DealRef, FormChange, LeadChange, LeadFilter, Losing, MergePair, Moving,
    MovingDeal, Naming, NewActivity, NewDeal, NewLead, NewPipeline, NewReason, NewStage, NewTag,
    StageRobot, Winning,
};
use crate::pipeline;
use crate::whatsapp;

fn out<T: Serialize>(value: &T) -> Result<serde_json::Value> {
    serde_json::to_value(value).map_err(|_| AppError::internal("action.bad_output"))
}

/// A lead's personal fields (module.toml's [[personal]]): their values never
/// reach the chain.
const PERSONAL: &[&str] = &["contact", "email", "phone", "message", "referredBy"];

pub const SUBJECTS: &[SubjectDef] = &[
    SubjectDef {
        action: "crm.create",
        kind: "crm_lead",
        id: "id",
    },
    SubjectDef {
        action: "crm.update",
        kind: "crm_lead",
        id: "id",
    },
    SubjectDef {
        action: "crm.move",
        kind: "crm_lead",
        id: "id",
    },
    SubjectDef {
        action: "crm.win",
        kind: "crm_lead",
        id: "id",
    },
    SubjectDef {
        action: "crm.lose",
        kind: "crm_lead",
        id: "id",
    },
    SubjectDef {
        action: "crm.reopen",
        kind: "crm_lead",
        id: "id",
    },
    SubjectDef {
        action: "crm.make_partner",
        kind: "crm_lead",
        id: "id",
    },
    SubjectDef {
        action: "crm.add_pipeline",
        kind: "crm_pipeline",
        id: "id",
    },
    SubjectDef {
        action: "crm.open_deal",
        kind: "crm_deal",
        id: "id",
    },
    SubjectDef {
        action: "crm.schedule_meeting",
        kind: "meeting",
        id: "id",
    },
    SubjectDef {
        action: "crm.move_deal",
        kind: "crm_deal",
        id: "id",
    },
    SubjectDef {
        action: "crm.win_deal",
        kind: "crm_deal",
        id: "id",
    },
    SubjectDef {
        action: "crm.lose_deal",
        kind: "crm_deal",
        id: "id",
    },
    SubjectDef {
        action: "crm.reopen_deal",
        kind: "crm_deal",
        id: "id",
    },
    SubjectDef {
        action: "crm.set_stage_robot",
        kind: "crm_stage",
        id: "id",
    },
    SubjectDef {
        action: "crm.receive_whatsapp",
        kind: "crm_lead",
        id: "lead",
    },
    SubjectDef {
        action: "crm.send_whatsapp",
        kind: "crm_lead",
        id: "lead",
    },
    SubjectDef {
        action: "crm.set_team",
        kind: "crm_team",
        id: "id",
    },
    SubjectDef {
        action: "crm.set_assign_rule",
        kind: "crm_assign_rule",
        id: "id",
    },
    SubjectDef {
        action: "crm.assign_lead",
        kind: "crm_lead",
        id: "id",
    },
    SubjectDef {
        action: "crm.assign_deal",
        kind: "crm_deal",
        id: "id",
    },
    SubjectDef {
        action: "crm.set_recurring",
        kind: "crm_deal",
        id: "id",
    },
    SubjectDef {
        action: "crm.set_recurring_plan",
        kind: "crm_deal",
        id: "id",
    },
    SubjectDef {
        action: "crm.add_recurring_plan",
        kind: "crm_recurring_plan",
        id: "id",
    },
    SubjectDef {
        action: "crm.add_activity_plan",
        kind: "crm_activity_plan",
        id: "id",
    },
    SubjectDef {
        action: "crm.add_plan_step",
        kind: "crm_activity_plan_step",
        id: "id",
    },
    SubjectDef {
        action: "crm.apply_activity_plan",
        kind: "crm_lead",
        id: "lead",
    },
];

fn to_the_lead(mut answer: serde_json::Value) -> serde_json::Value {
    let id = answer["id"].clone();
    answer["next"] = serde_json::json!({ "screen": "screen:crm.lead", "about": { "id": id } });
    answer
}

pub fn definitions() -> Vec<ActionDef> {
    let mut actions = vec![
        ActionDef {
            name: "crm.leads",
            permission: "crm.read",
            kind: ActionKind::Read,
            confirm: false,
            script_safe: true,
            summary: "The leads, newest first, by state, stage and priority",
            personal: PERSONAL,
            handler: |ctx, input| {
                Box::pin(async move {
                    let page: Page = read(input.clone())?;
                    let filter: LeadFilter = read(input)?;
                    out(&pipeline::leads(&ctx, page, filter).await?)
                })
            },
        },
        ActionDef {
            name: "crm.lead",
            permission: "crm.read",
            kind: ActionKind::Read,
            confirm: false,
            script_safe: true,
            summary: "One lead, its activities and what may be done with it",
            personal: PERSONAL,
            handler: |ctx, input| {
                Box::pin(async move {
                    let at: ById = read(input)?;
                    out(&pipeline::lead(&ctx, &at.id).await?)
                })
            },
        },
        ActionDef {
            name: "crm.create",
            permission: "crm.write",
            kind: ActionKind::Write,
            confirm: false,
            script_safe: true,
            summary: "A lead, active, in the pipeline's first stage unless another is named",
            personal: PERSONAL,
            handler: |ctx, input| {
                Box::pin(async move {
                    let lead: NewLead = read(input)?;
                    Ok(to_the_lead(out(&pipeline::create(&ctx, lead).await?)?))
                })
            },
        },
        ActionDef {
            name: "crm.update",
            permission: "crm.write",
            kind: ActionKind::Write,
            confirm: false,
            script_safe: true,
            summary: "Change what a lead's card says, at the version read",
            personal: PERSONAL,
            handler: |ctx, input| {
                Box::pin(async move {
                    let change: LeadChange = read(input)?;
                    ctx.remember(&pipeline::lead_row(ctx.handle(), &change.id).await?);
                    out(&pipeline::update(&ctx, change).await?)
                })
            },
        },
        ActionDef {
            name: "crm.move",
            permission: "crm.write",
            kind: ActionKind::Write,
            confirm: false,
            script_safe: false,
            summary: "Move an active lead into another stage",
            personal: PERSONAL,
            handler: |ctx, input| {
                Box::pin(async move {
                    let moving: Moving = read(input)?;
                    ctx.remember(&pipeline::lead_row(ctx.handle(), &moving.id).await?);
                    out(&pipeline::move_to(&ctx, moving).await?)
                })
            },
        },
        ActionDef {
            name: "crm.win",
            permission: "crm.write",
            kind: ActionKind::Write,
            confirm: false,
            script_safe: false,
            summary: "Mark an active lead won",
            personal: PERSONAL,
            handler: |ctx, input| {
                Box::pin(async move {
                    let winning: Winning = read(input)?;
                    ctx.remember(&pipeline::lead_row(ctx.handle(), &winning.id).await?);
                    out(&pipeline::win(&ctx, winning).await?)
                })
            },
        },
        ActionDef {
            name: "crm.lose",
            permission: "crm.write",
            kind: ActionKind::Write,
            confirm: false,
            script_safe: false,
            summary: "Mark an active lead lost, with one of the reasons or words of its own",
            personal: PERSONAL,
            handler: |ctx, input| {
                Box::pin(async move {
                    let losing: Losing = read(input)?;
                    ctx.remember(&pipeline::lead_row(ctx.handle(), &losing.id).await?);
                    out(&pipeline::lose(&ctx, losing).await?)
                })
            },
        },
        ActionDef {
            name: "crm.reopen",
            permission: "crm.write",
            kind: ActionKind::Write,
            confirm: false,
            script_safe: false,
            summary: "Put a won or lost lead back to active, in the stage it was in",
            personal: PERSONAL,
            handler: |ctx, input| {
                Box::pin(async move {
                    let at: At = read(input)?;
                    ctx.remember(&pipeline::lead_row(ctx.handle(), &at.id).await?);
                    out(&pipeline::reopen(&ctx, at).await?)
                })
            },
        },
        ActionDef {
            name: "crm.make_partner",
            permission: "crm.write",
            kind: ActionKind::Write,
            confirm: true,
            script_safe: false,
            summary: "Make a partner from a won lead's company or contact, its address and phone",
            personal: PERSONAL,
            handler: |ctx, input| {
                Box::pin(async move {
                    let at: At = read(input)?;
                    ctx.remember(&pipeline::lead_row(ctx.handle(), &at.id).await?);
                    out(&pipeline::make_partner(&ctx, at).await?)
                })
            },
        },
        ActionDef {
            name: "crm.quote",
            permission: "crm.write",
            kind: ActionKind::Write,
            confirm: false,
            script_safe: false,
            summary: "A quote draft for a won lead's partner, opened",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let at: At = read(input)?;
                    let quote = pipeline::quote(&ctx, at).await?;
                    Ok(serde_json::json!({
                        "id": quote,
                        "next": { "screen": "screen:sales.quote", "about": { "id": quote } },
                    }))
                })
            },
        },
        ActionDef {
            name: "crm.add_activity",
            permission: "crm.write",
            kind: ActionKind::Write,
            confirm: false,
            script_safe: false,
            summary: "A call, a meeting, an e-mail, a note or a to-do on a lead",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let activity: NewActivity = read(input)?;
                    out(&pipeline::add_activity(&ctx, activity).await?)
                })
            },
        },
        ActionDef {
            name: "crm.done_activity",
            permission: "crm.write",
            kind: ActionKind::Write,
            confirm: false,
            script_safe: false,
            summary: "Mark an activity done",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let at: At = read(input)?;
                    out(&pipeline::done_activity(&ctx, at).await?)
                })
            },
        },
        ActionDef {
            name: "crm.merge",
            permission: "crm.write",
            kind: ActionKind::Write,
            confirm: false,
            script_safe: false,
            summary: "Join two leads into the older one. The other stays, marked as merged, and is not deleted",
            personal: PERSONAL,
            handler: |ctx, input| {
                Box::pin(async move {
                    let pair: MergePair = read(input)?;
                    Ok(to_the_lead(out(&merge::merge(&ctx, pair).await?)?))
                })
            },
        },
        ActionDef {
            name: "crm.tag",
            permission: "crm.write",
            kind: ActionKind::Write,
            confirm: false,
            script_safe: true,
            summary: "Put a tag on a lead. The same name again changes nothing",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let tag: NewTag = read(input)?;
                    out(&merge::tag(&ctx, tag).await?)
                })
            },
        },
        ActionDef {
            name: "crm.activities_due",
            permission: "crm.admin",
            kind: ActionKind::Write,
            confirm: false,
            script_safe: false,
            summary: "Tell each person of the activities due today, once: the morning's run",
            personal: &[],
            handler: |ctx, _input| {
                Box::pin(async move {
                    Ok(serde_json::json!({ "told": pipeline::due_today(&ctx).await? }))
                })
            },
        },
        ActionDef {
            name: "crm.stages",
            permission: "crm.read",
            kind: ActionKind::Read,
            confirm: false,
            script_safe: true,
            summary: "The pipeline's stages in their order, archived ones last",
            personal: &[],
            handler: |ctx, _input| {
                Box::pin(async move { out(&pipeline::stages(ctx.handle()).await?) })
            },
        },
        ActionDef {
            name: "crm.stage",
            permission: "crm.read",
            kind: ActionKind::Read,
            confirm: false,
            script_safe: true,
            summary: "One stage of the pipeline",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let at: ById = read(input)?;
                    out(&pipeline::stage(ctx.handle(), &at.id).await?)
                })
            },
        },
        ActionDef {
            name: "crm.open_stages",
            permission: "crm.read",
            kind: ActionKind::Read,
            confirm: false,
            script_safe: true,
            summary: "The open stages, in their order, for a lead to be moved to",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let page: Page = read(input)?;
                    out(&pipeline::open_stages(ctx.handle(), &page).await?)
                })
            },
        },
        ActionDef {
            name: "crm.add_stage",
            permission: "crm.admin",
            kind: ActionKind::Write,
            confirm: false,
            script_safe: false,
            summary: "A stage after another, or last",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let stage: NewStage = read(input)?;
                    out(&pipeline::add_stage(ctx.handle(), stage).await?)
                })
            },
        },
        ActionDef {
            name: "crm.rename_stage",
            permission: "crm.admin",
            kind: ActionKind::Write,
            confirm: false,
            script_safe: true,
            summary: "Rename a stage, at the version read",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let naming: Naming = read(input)?;
                    out(&pipeline::rename_stage(ctx.handle(), naming).await?)
                })
            },
        },
        ActionDef {
            name: "crm.archive_stage",
            permission: "crm.admin",
            kind: ActionKind::Write,
            confirm: true,
            script_safe: false,
            summary: "Archive a stage: it takes no new lead",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let at: At = read(input)?;
                    out(&pipeline::archive_stage(ctx.handle(), at, true).await?)
                })
            },
        },
        ActionDef {
            name: "crm.restore_stage",
            permission: "crm.admin",
            kind: ActionKind::Write,
            confirm: false,
            script_safe: false,
            summary: "Bring an archived stage back",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let at: At = read(input)?;
                    out(&pipeline::archive_stage(ctx.handle(), at, false).await?)
                })
            },
        },
        ActionDef {
            name: "crm.remove_stage",
            permission: "crm.admin",
            kind: ActionKind::Write,
            confirm: true,
            script_safe: false,
            summary: "Take away a stage no lead was ever in; one with leads is archived instead",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let at: At = read(input)?;
                    pipeline::remove_stage(ctx.handle(), at).await?;
                    Ok(serde_json::json!({ "removed": true }))
                })
            },
        },
        ActionDef {
            name: "crm.reasons",
            permission: "crm.read",
            kind: ActionKind::Read,
            confirm: false,
            script_safe: true,
            summary: "The reasons a lead is lost, for a picker",
            personal: &[],
            handler: |ctx, _input| {
                Box::pin(async move { out(&pipeline::open_reasons(ctx.handle()).await?) })
            },
        },
        ActionDef {
            name: "crm.add_reason",
            permission: "crm.admin",
            kind: ActionKind::Write,
            confirm: false,
            script_safe: false,
            summary: "A reason a lead is lost",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let reason: NewReason = read(input)?;
                    out(&pipeline::add_reason(ctx.handle(), reason).await?)
                })
            },
        },
        ActionDef {
            name: "crm.archive_reason",
            permission: "crm.admin",
            kind: ActionKind::Write,
            confirm: true,
            script_safe: false,
            summary: "Archive a reason: it is offered no more",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let at: At = read(input)?;
                    pipeline::archive_reason(ctx.handle(), at).await?;
                    Ok(serde_json::json!({ "archived": true }))
                })
            },
        },
        ActionDef {
            name: "crm.pipeline",
            permission: "crm.read",
            kind: ActionKind::Read,
            confirm: false,
            script_safe: true,
            summary: "The pipeline's figures: by stage, by month, and why leads were lost",
            personal: &[],
            handler: |ctx, _input| Box::pin(async move { out(&pipeline::pipeline(&ctx).await?) }),
        },
        ActionDef {
            name: "crm.form",
            permission: "crm.admin",
            kind: ActionKind::Read,
            confirm: false,
            script_safe: true,
            summary: "The website's form as the owner set it",
            personal: &[],
            handler: |ctx, _input| {
                Box::pin(async move { out(&pipeline::form(ctx.handle()).await?) })
            },
        },
        ActionDef {
            name: "crm.set_form",
            permission: "crm.admin",
            kind: ActionKind::Write,
            confirm: false,
            script_safe: false,
            summary: "Switch the website's form on or off, its sentence and what it asks",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let change: FormChange = read(input)?;
                    out(&pipeline::set_form(ctx.handle(), change).await?)
                })
            },
        },
        ActionDef {
            name: "crm.people",
            permission: "crm.write",
            kind: ActionKind::Read,
            confirm: false,
            script_safe: true,
            summary: "Everybody who may sign in, to own a lead or an activity",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let page: Page = read(input)?;
                    out(&pipeline::people(ctx.handle(), &page).await?)
                })
            },
        },
        ActionDef {
            name: "crm.partner_leads",
            permission: "crm.read",
            kind: ActionKind::Read,
            confirm: false,
            script_safe: true,
            summary: "A partner's leads, for the partner's screen",
            personal: PERSONAL,
            handler: |ctx, input| {
                Box::pin(async move {
                    let at: ById = read(input)?;
                    pipeline::of_partner(ctx.handle(), &at.id).await
                })
            },
        },
        ActionDef {
            name: "crm.pipelines",
            permission: "crm.read",
            kind: ActionKind::Read,
            confirm: false,
            script_safe: true,
            summary: "The pipelines, Sales first",
            personal: &[],
            handler: |ctx, _input| {
                Box::pin(async move { out(&deals::pipelines(ctx.handle()).await?) })
            },
        },
        ActionDef {
            name: "crm.add_pipeline",
            permission: "crm.admin",
            kind: ActionKind::Write,
            confirm: false,
            script_safe: false,
            summary: "Another pipeline, with none of Sales' stages",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let pipeline: NewPipeline = read(input)?;
                    out(&deals::add_pipeline(ctx.handle(), pipeline).await?)
                })
            },
        },
        ActionDef {
            name: "crm.deals",
            permission: "crm.read",
            kind: ActionKind::Read,
            confirm: false,
            script_safe: true,
            summary: "The deals, newest first; active unless won or lost is asked",
            personal: PERSONAL,
            handler: |ctx, input| {
                Box::pin(async move {
                    let page: Page = read(input.clone())?;
                    let filter: DealFilter = read(input)?;
                    out(&deals::deals(&ctx, page, filter).await?)
                })
            },
        },
        ActionDef {
            name: "crm.schedule_meeting",
            permission: "crm.write",
            kind: ActionKind::Write,
            confirm: false,
            script_safe: false,
            summary: "Plan a meeting from a deal: its title, its time and who attends",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let mut asked: crate::meetings::NewDealMeeting = read(input)?;
                    // The deal must be this workspace's; its own row answers.
                    let deal = deals::deal_row(ctx.handle(), &asked.deal).await?;
                    asked.deal = crate::meetings::reference(&deal.id);
                    out(&crate::meetings::schedule(&ctx, asked).await?)
                })
            },
        },
        ActionDef {
            name: "crm.deal",
            permission: "crm.read",
            kind: ActionKind::Read,
            confirm: false,
            script_safe: true,
            summary: "One deal and the to-dos written on it",
            personal: PERSONAL,
            handler: |ctx, input| {
                Box::pin(async move {
                    let at: ById = read(input)?;
                    out(&deals::deal(&ctx, &at.id).await?)
                })
            },
        },
        ActionDef {
            name: "crm.open_deal",
            permission: "crm.write",
            kind: ActionKind::Write,
            confirm: false,
            script_safe: false,
            summary: "A deal for a customer the workspace already has, with no lead",
            personal: PERSONAL,
            handler: |ctx, input| {
                Box::pin(async move {
                    let deal: NewDeal = read(input)?;
                    let row = deals::open_deal(&ctx, deal).await?;
                    let mut answer = out(&row)?;
                    answer["next"] = serde_json::json!({
                        "screen": "screen:crm.deal",
                        "about": { "id": row.id }
                    });
                    Ok(answer)
                })
            },
        },
        ActionDef {
            name: "crm.move_deal",
            permission: "crm.write",
            kind: ActionKind::Write,
            confirm: false,
            script_safe: false,
            summary: "Move a deal to another stage of its own pipeline",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let moving: MovingDeal = read(input)?;
                    out(&deals::move_deal(&ctx, moving).await?)
                })
            },
        },
        ActionDef {
            name: "crm.win_deal",
            permission: "crm.write",
            kind: ActionKind::Write,
            confirm: false,
            script_safe: false,
            summary: "Mark an active deal won; its stage stays",
            personal: PERSONAL,
            handler: |ctx, input| {
                Box::pin(async move {
                    let at: At = read(input)?;
                    ctx.remember(&deals::deal_row(ctx.handle(), &at.id).await?);
                    out(&deals::win_deal(&ctx, at).await?)
                })
            },
        },
        ActionDef {
            name: "crm.lose_deal",
            permission: "crm.write",
            kind: ActionKind::Write,
            confirm: false,
            script_safe: false,
            summary: "Mark an active deal lost, with one of the reasons and an optional note",
            personal: PERSONAL,
            handler: |ctx, input| {
                Box::pin(async move {
                    let losing: Losing = read(input)?;
                    ctx.remember(&deals::deal_row(ctx.handle(), &losing.id).await?);
                    out(&deals::lose_deal(&ctx, losing).await?)
                })
            },
        },
        ActionDef {
            name: "crm.reopen_deal",
            permission: "crm.write",
            kind: ActionKind::Write,
            confirm: false,
            script_safe: false,
            summary: "Put a won or lost deal back to active, in the stage it was in",
            personal: PERSONAL,
            handler: |ctx, input| {
                Box::pin(async move {
                    let at: At = read(input)?;
                    ctx.remember(&deals::deal_row(ctx.handle(), &at.id).await?);
                    out(&deals::reopen_deal(&ctx, at).await?)
                })
            },
        },
        ActionDef {
            name: "crm.open_deal_stages",
            permission: "crm.read",
            kind: ActionKind::Read,
            confirm: false,
            script_safe: true,
            summary: "The open stages of one deal's pipeline",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let at: ById = read(input)?;
                    out(&deals::open_deal_stages(ctx.handle(), &at.id).await?)
                })
            },
        },
        ActionDef {
            name: "crm.figures",
            permission: "crm.read",
            kind: ActionKind::Read,
            confirm: false,
            script_safe: true,
            summary: "Active deals by pipeline and stage, and won and lost apart",
            personal: &[],
            handler: |ctx, _input| {
                Box::pin(async move { out(&deals::figures(ctx.handle()).await?) })
            },
        },
        ActionDef {
            name: "crm.set_stage_robot",
            permission: "crm.admin",
            kind: ActionKind::Write,
            confirm: false,
            script_safe: false,
            summary: "How many days a deal may sit in a stage, and the one action then",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let robot: StageRobot = read(input)?;
                    out(&deals::set_stage_robot(ctx.handle(), robot).await?)
                })
            },
        },
        ActionDef {
            name: "crm.stage_robot",
            permission: "crm.admin",
            kind: ActionKind::Write,
            confirm: false,
            script_safe: false,
            summary: "The night's run: one action per overdue deal, then quiet",
            personal: &[],
            handler: |ctx, _input| {
                Box::pin(async move {
                    Ok(serde_json::json!({ "acted": deals::stage_robot(&ctx).await? }))
                })
            },
        },
        ActionDef {
            name: "crm.robot_remind",
            permission: "crm.write",
            kind: ActionKind::Write,
            confirm: false,
            script_safe: true,
            summary: "Tell the deal's salesperson, once for this stay",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let asked: DealRef = read(input)?;
                    deals::robot_remind(&ctx, asked).await?;
                    Ok(serde_json::json!({ "reminded": true }))
                })
            },
        },
        ActionDef {
            name: "crm.robot_todo",
            permission: "crm.write",
            kind: ActionKind::Write,
            confirm: false,
            script_safe: true,
            summary: "A to-do on the deal, due today, for its salesperson",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let asked: DealRef = read(input)?;
                    deals::robot_todo(&ctx, asked).await?;
                    Ok(serde_json::json!({ "written": true }))
                })
            },
        },
        ActionDef {
            name: "crm.robot_quote",
            permission: "crm.write",
            kind: ActionKind::Write,
            confirm: false,
            script_safe: true,
            summary: "A quote draft for the deal's customer, left unsent",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let asked: DealRef = read(input)?;
                    deals::robot_quote(&ctx, asked).await?;
                    Ok(serde_json::json!({ "drafted": true }))
                })
            },
        },
        ActionDef {
            name: "crm.whatsapp",
            permission: "crm.admin",
            kind: ActionKind::Read,
            confirm: false,
            script_safe: false,
            summary: "The workspace's WhatsApp channel as the owner set it: the switch, this server's public address and the phone number id; never the tokens or the App Secret",
            personal: &[],
            handler: |ctx, _input| {
                Box::pin(async move { out(&whatsapp::shown(ctx.handle()).await?) })
            },
        },
        ActionDef {
            name: "crm.set_whatsapp",
            permission: "crm.admin",
            kind: ActionKind::Write,
            confirm: false,
            script_safe: false,
            summary: "Turn the WhatsApp channel on or off, name this server's public https address, and give the phone number id, the access token, the App Secret and the verify token; the tokens and the secret are sealed and never shown again",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let before = whatsapp::shown(ctx.handle()).await?;
                    ctx.remember(&before);
                    out(&whatsapp::set(ctx.handle(), read(input)?).await?)
                })
            },
        },
        ActionDef {
            name: "crm.receive_whatsapp",
            permission: "crm.write",
            kind: ActionKind::Write,
            confirm: false,
            script_safe: false,
            summary: "Keep one inbound WhatsApp call: a message on its lead, or the state of a reply. The words stay out of the chain",
            personal: &["userId", "phone", "profileName", "body"],
            handler: |ctx, input| {
                Box::pin(async move { out(&crate::inbound::keep(&ctx, input).await?) })
            },
        },
        ActionDef {
            name: "crm.whatsapp_thread",
            permission: "crm.read",
            kind: ActionKind::Read,
            confirm: false,
            script_safe: true,
            summary: "The WhatsApp thread on a lead, or on the deal that lead opened, oldest first",
            personal: &["body", "phone", "userId", "profileName"],
            handler: |ctx, input| Box::pin(async move { crate::thread::show(&ctx, input).await }),
        },
        ActionDef {
            name: "crm.whatsapp_status",
            permission: "crm.read",
            kind: ActionKind::Read,
            confirm: false,
            script_safe: true,
            summary: "The WhatsApp window and the old link on a lead, or on the deal that lead opened",
            personal: &["phone", "profileName"],
            handler: |ctx, input| Box::pin(async move { crate::thread::status(&ctx, input).await }),
        },
        ActionDef {
            name: "crm.send_whatsapp",
            permission: "crm.write",
            kind: ActionKind::Write,
            confirm: false,
            script_safe: false,
            summary: "Send one WhatsApp reply on a lead or its deal. Only a person, and only inside 24 hours of the customer's last message",
            personal: &["text"],
            handler: |ctx, input| {
                Box::pin(async move { out(&crate::thread::send(&ctx, input).await?) })
            },
        },
        ActionDef {
            name: "crm.mine",
            permission: "crm.admin",
            kind: ActionKind::Write,
            confirm: false,
            script_safe: false,
            summary: "Ask the lead-data provider for companies by country, sector, size and role, and write each new one as a lead",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let filters: crate::mine::Filters = read(input)?;
                    out(&crate::mine::run(&ctx, filters).await?)
                })
            },
        },
        ActionDef {
            name: "crm.reveal",
            permission: "crm.read",
            kind: ActionKind::Read,
            confirm: false,
            script_safe: true,
            summary: "The website reveal switch and its rules",
            personal: &[],
            handler: |ctx, _input| {
                Box::pin(async move { out(&crate::reveal::settings(ctx.handle()).await?) })
            },
        },
        ActionDef {
            name: "crm.set_reveal",
            permission: "crm.admin",
            kind: ActionKind::Write,
            confirm: false,
            script_safe: false,
            summary: "Turn the website reveal channel on or off",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let change: crate::reveal::Change = read(input)?;
                    out(&crate::reveal::save(ctx.handle(), change).await?)
                })
            },
        },
        ActionDef {
            name: "crm.add_reveal_rule",
            permission: "crm.admin",
            kind: ActionKind::Write,
            confirm: false,
            script_safe: false,
            summary: "Add a country-and-page rule for revealing a website visitor's company",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let rule: crate::reveal::NewRule = read(input)?;
                    out(&crate::reveal::add_rule(ctx.handle(), rule).await?)
                })
            },
        },
        ActionDef {
            name: "crm.archive_reveal_rule",
            permission: "crm.admin",
            kind: ActionKind::Write,
            confirm: false,
            script_safe: false,
            summary: "Switch off one website reveal rule",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let at: crate::reveal::At = read(input)?;
                    out(&crate::reveal::archive_rule(ctx.handle(), at).await?)
                })
            },
        },
        ActionDef {
            name: "crm.reveal_visitor",
            permission: "crm.write",
            kind: ActionKind::Write,
            confirm: false,
            script_safe: false,
            summary: "Look a website visitor's address up once and write the company as a lead when a rule allows it",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let asking: crate::reveal::Asking = read(input)?;
                    out(&crate::reveal::ask(&ctx, asking).await?)
                })
            },
        },
        ActionDef {
            name: "crm.forecast",
            permission: "crm.read",
            kind: ActionKind::Read,
            confirm: false,
            script_safe: true,
            summary: "Expected revenue by expected closing month, per salesperson and team, and its weighted value",
            personal: &[],
            handler: |ctx, _| Box::pin(async move { out(&crate::forecast::forecast(&ctx).await?) }),
        },
        ActionDef {
            name: "crm.duplicates",
            permission: "crm.read",
            kind: ActionKind::Read,
            confirm: false,
            script_safe: true,
            summary: "The leads and partners that share a lead's e-mail, phone or company name",
            personal: &["email", "phone"],
            handler: |ctx, input| {
                Box::pin(async move { crate::duplicates::show(ctx.handle(), input).await })
            },
        },
    ];
    actions.extend(crate::depth::definitions());
    actions.extend(crate::plans::definitions());
    actions
}
