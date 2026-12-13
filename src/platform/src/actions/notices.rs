use serde::Deserialize;

use crate::context::Ctx;
use crate::error::{AppError, Result};
use crate::identity::{self, Role};
use crate::notify::{self, NewRule};
use crate::page::Page;
use crate::registry::{ActionDef, ActionKind};

use super::shared::{ById, out, read};

/// A notice a leader writes (spec 037).
#[derive(Deserialize)]
struct Broadcast {
    /// One person, by address; none for everybody.
    #[serde(default)]
    to: Option<String>,
    title: String,
    text: String,
}

/// How long a notice may be: a title a bell can show, and a short paragraph.
const NOTICE_TITLE: usize = 80;
const NOTICE_TEXT: usize = 500;

/// A notice to one person or to everybody here but its writer, as plain text
/// with the writer's name: the words are the writer's and are shown as text,
/// never read as anything else.
async fn broadcast(ctx: &Ctx, args: Broadcast) -> Result<serde_json::Value> {
    if !matches!(ctx.role(), Role::Owner | Role::Manager) {
        return Err(AppError::forbidden("notify.only_leaders_write"));
    }
    let title = args.title.trim().to_string();
    let text = args.text.trim().to_string();
    if title.is_empty() {
        return Err(AppError::new("field.required").on_field("title"));
    }
    if text.is_empty() {
        return Err(AppError::new("field.required").on_field("text"));
    }
    if title.chars().count() > NOTICE_TITLE {
        return Err(AppError::new("notify.title_too_long")
            .with("max", NOTICE_TITLE.to_string())
            .on_field("title"));
    }
    if text.chars().count() > NOTICE_TEXT {
        return Err(AppError::new("notify.text_too_long")
            .with("max", NOTICE_TEXT.to_string())
            .on_field("text"));
    }
    let writer = identity::get_by_id(ctx.handle(), &ctx.principal().user).await?;
    let to = args
        .to
        .as_deref()
        .map(str::trim)
        .filter(|to| !to.is_empty())
        .map(str::to_lowercase);
    let people: Vec<String> = match to.as_deref() {
        Some(email) => {
            let person = identity::get_user(ctx.handle(), email).await?;
            vec![person.id]
        }
        None => identity::list_users(ctx.handle())
            .await?
            .into_iter()
            .filter(|person| person.state == "active" && person.id != writer.id)
            .map(|person| person.id)
            .collect(),
    };
    for person in &people {
        notify::raise(
            ctx.handle(),
            notify::Message::to(notify::To::Person(person.clone()), "notify.broadcast")
                .with(serde_json::json!({ "from": writer.name, "title": title, "text": text }))
                .sent_by(writer.id.clone()),
        )
        .await?;
    }
    // What was sent, said back as it was written, and to how many.
    Ok(serde_json::json!({ "to": to, "title": title, "text": text, "told": people.len() }))
}

/// What names a person on a notice: who sent it, account and name together,
/// and its words' parameters, which carry the sender's name (`from`) and
/// whatever a rule's row said. Masked for an agent like any personal field
/// (spec 075; A28), and cleared from the notices a deleted account sent.
const SENT_BY: &[&str] = &["sender", "params"];

/// What a leader's notice names: the person it is for, by address, and its
/// words, which are about whoever the writer chose. The chain keeps that a
/// notice was written and by whom, never to which address or what it said
/// (spec 029: an account, never an address; Yerly Tech's support console, 2026-10-12).
const BROADCAST: &[&str] = &["to", "title", "text"];

pub(super) fn notifications() -> Vec<ActionDef> {
    vec![
        ActionDef {
            // A notice a leader writes (spec 037): to one person, or to
            // everybody here but the writer. Plain text, said by who wrote it.
            name: "notify.broadcast",
            permission: "notify.admin",
            kind: ActionKind::Write,
            confirm: true,
            script_safe: false,
            summary: "Write a short notice to one person or to everybody in the workspace",
            personal: BROADCAST,
            handler: |ctx, input| {
                Box::pin(async move {
                    let args: Broadcast = read(input)?;
                    out(&broadcast(&ctx, args).await?)
                })
            },
        },
        ActionDef {
            name: "notify.list",
            permission: "notify.read",
            kind: ActionKind::Read,
            confirm: false,
            script_safe: false,
            summary: "What this person has not read yet",
            personal: SENT_BY,
            handler: |ctx, input| {
                Box::pin(async move {
                    let page: Page = read(input)?;
                    out(&notify::unread_page(
                        ctx.handle(),
                        &ctx.principal().user,
                        ctx.role(),
                        &page,
                    )
                    .await?)
                })
            },
        },
        ActionDef {
            name: "notify.read",
            // One's own bell. Somebody who may only look still reads what they
            // were told, and the action marks only what was theirs to read.
            permission: "notify.own",
            kind: ActionKind::Write,
            confirm: false,
            script_safe: false,
            summary: "Mark one notification as read",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let args: ById = read(input)?;
                    notify::mark_read(ctx.handle(), &args.id, &ctx.principal().user, ctx.role())
                        .await?;
                    out(&serde_json::json!({ "id": args.id, "read": true }))
                })
            },
        },
        ActionDef {
            name: "notify.all",
            permission: "notify.read",
            kind: ActionKind::Read,
            confirm: false,
            script_safe: false,
            summary: "Everything this person has been told, read or not, newest first",
            personal: SENT_BY,
            handler: |ctx, input| {
                Box::pin(async move {
                    let page: Page = read(input)?;
                    let listing =
                        notify::all_page(ctx.handle(), &ctx.principal().user, ctx.role(), &page)
                            .await?;
                    // Whether each one has been read, as a word a column can
                    // draw rather than a moment it would have to interpret.
                    let rows: Vec<serde_json::Value> = listing
                        .rows
                        .iter()
                        .map(|notice| {
                            let mut row = serde_json::to_value(notice).unwrap_or_default();
                            row["state"] = serde_json::json!(if notice.read_at.is_some() {
                                "read"
                            } else {
                                "unread"
                            });
                            row
                        })
                        .collect();
                    out(&serde_json::json!({ "rows": rows, "nextCursor": listing.next_cursor }))
                })
            },
        },
        ActionDef {
            name: "notify.messages",
            permission: "notify.read",
            kind: ActionKind::Read,
            confirm: false,
            script_safe: false,
            summary: "What other people sent this person alone, newest first, with who sent it",
            personal: SENT_BY,
            handler: |ctx, input| {
                Box::pin(async move {
                    let page: Page = read(input)?;
                    out(&notify::messages_page(ctx.handle(), &ctx.principal().user, &page).await?)
                })
            },
        },
        ActionDef {
            name: "notify.read_all",
            // One's own bell, like `notify.read`.
            permission: "notify.own",
            kind: ActionKind::Write,
            confirm: false,
            script_safe: false,
            summary: "Mark everything this person has not read as read, saying how many",
            personal: &[],
            handler: |ctx, _input| {
                Box::pin(async move {
                    let marked =
                        notify::mark_all_read(ctx.handle(), &ctx.principal().user, ctx.role())
                            .await?;
                    out(&serde_json::json!({
                        "marked": marked,
                        // What the person is told it did (spec 008).
                        "said": {
                            "code": if marked == 0 { "notify.marked_none" } else { "notify.marked" },
                            "params": { "count": marked.to_string() },
                        },
                    }))
                })
            },
        },
        ActionDef {
            name: "notify.open",
            permission: "notify.own",
            kind: ActionKind::Write,
            confirm: false,
            script_safe: false,
            summary: "Open one notification: marked read, and where it points",
            personal: SENT_BY,
            handler: |ctx, input| {
                Box::pin(async move {
                    let args: ById = read(input)?;
                    let notice =
                        notify::open(ctx.handle(), &args.id, &ctx.principal().user, ctx.role())
                            .await?;
                    // Where to go next: the screen it points at, about the
                    // record it is about; the notifications again when it
                    // points nowhere, now showing it read.
                    let next = match &notice.link {
                        Some(link) if link.starts_with("screen:") => serde_json::json!({
                            "screen": link,
                            "about": notice.about.as_ref().map(|id| serde_json::json!({ "id": id })),
                        }),
                        _ => serde_json::json!({ "screen": "screen:notify.page" }),
                    };
                    out(&serde_json::json!({ "id": notice.id, "read": true, "next": next }))
                })
            },
        },
        ActionDef {
            name: "notify.ticket",
            permission: "notify.read",
            kind: ActionKind::Read,
            confirm: false,
            script_safe: false,
            summary: "A one-minute ticket for listening to this workspace",
            personal: &[],
            handler: |ctx, _input| {
                Box::pin(async move {
                    // The stream it opens lives as long as the session (or
                    // the key) that asked for it.
                    let ticket = identity::issue_stream_ticket(
                        ctx.handle(),
                        &ctx.principal().user,
                        ctx.principal().session.as_deref(),
                    )
                    .await?;
                    out(&serde_json::json!({
                        "ticket": ticket.token,
                        "expiresAt": ticket.expires_at,
                    }))
                })
            },
        },
        ActionDef {
            name: "notify.guest_ticket",
            permission: "notify.guest",
            kind: ActionKind::Read,
            confirm: false,
            script_safe: false,
            summary: "A one-minute ticket for a guest to follow the table their pass is for",
            personal: &[],
            handler: |ctx, _input| {
                Box::pin(async move {
                    let pass = ctx
                        .principal()
                        .session
                        .clone()
                        .ok_or_else(|| AppError::unauthorized("identity.no_session"))?;
                    let (ticket, expires_at) =
                        identity::issue_guest_stream_ticket(ctx.handle(), &pass).await?;
                    out(&serde_json::json!({
                        "ticket": ticket,
                        "expiresAt": expires_at,
                    }))
                })
            },
        },
    ]
}

pub(super) fn alerts() -> Vec<ActionDef> {
    vec![
        ActionDef {
            name: "alerts.rules",
            permission: "alerts.read",
            kind: ActionKind::Read,
            confirm: false,
            script_safe: false,
            summary: "The rules that decide what people are told",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let page: Page = read(input)?;
                    out(&notify::rules_page(ctx.handle(), &page).await?)
                })
            },
        },
        ActionDef {
            name: "alerts.put_rule",
            // A rule is a query the server runs as itself on a timer, and its
            // rows are sent to whichever role it names. Writing one is showing
            // other people what the server can read, so it is administering the
            // workspace itself: the owner's alone. A manager held it until
            // 2026-09-18, and a manager's rule over the account table could
            // send the owner's password hash to the manager — a way from
            // manager to owner. `reaches_no_secret` is the second wall.
            // `define` is a verb nobody has given a meaning to, which is what
            // keeps it the owner's alone (permission.rs, `Verb::Unknown`).
            permission: "alerts.define",
            kind: ActionKind::Write,
            confirm: false,
            script_safe: false,
            summary: "Write a rule, or change the one with this key",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    // `workspace` is not a field of the rule. Set, the rule
                    // sees every company, and only the owner or a manager
                    // may ask. Left out, the rule belongs to the person and
                    // the reader carries only their companies (spec 189).
                    let workspace = input
                        .get("workspace")
                        .and_then(|value| value.as_bool())
                        .unwrap_or(false);
                    let args: NewRule = read(input)?;
                    let rule = if workspace {
                        if !notify::workspace_rule_allowed(ctx.principal().role) {
                            return Err(AppError::forbidden("notify.workspace_rule_closed"));
                        }
                        notify::put_rule(ctx.handle(), args).await?
                    } else {
                        notify::put_owned_rule(ctx.handle(), args, &ctx.principal().user).await?
                    };
                    out(&rule)
                })
            },
        },
        ActionDef {
            name: "alerts.evaluate",
            permission: "alerts.write",
            kind: ActionKind::Write,
            confirm: false,
            script_safe: false,
            summary: "Run every rule now and raise what they find",
            personal: &[],
            handler: |ctx, _input| {
                Box::pin(async move {
                    let found = notify::evaluate(&ctx).await?;
                    let answer = out(&found)?;
                    // A pass that raised nothing and recognised nothing wrote
                    // nothing: `evaluate` reads the rules, runs each one's
                    // SELECT, and `raise` is the only statement in it that can
                    // write — so both counters being zero means no rule
                    // produced a row for it to be called with. This job runs
                    // every five minutes in every served workspace, so saying
                    // so is what keeps the chain a record of what was done
                    // rather than a record of the machine looking.
                    if found.raised == 0 && found.already_known == 0 {
                        return Ok(crate::registry::unchanged(answer));
                    }
                    Ok(answer)
                })
            },
        },
    ]
}
