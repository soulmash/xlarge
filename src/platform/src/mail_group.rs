//! A mailing list (spec 178). Its members each receive every post.
//!
//! A moderated list holds a post until a named moderator approves or rejects
//! it, with an optional note, and the sender is told. A list that accepts
//! posts from outside its members still holds a non-member's post for that
//! decision. A banned address is refused, and it is not sent the post.

use serde::{Deserialize, Serialize};
use surrealdb::types::SurrealValue;

use crate::context::Ctx;
use crate::db::Handle;
use crate::error::{AppError, Result};
use crate::outgoing::{self, Outgoing};

/// A manager runs a list. Sending mail is not a script's to do.
const MAIL: &str = "mail.admin";

const NAME_MOST: usize = 120;
const ADDRESSES_MOST: usize = 200;
const SUBJECT_MOST: usize = 200;
const BODY_MOST: usize = 8_000;
const NOTE_MOST: usize = 500;

/// A list, as a screen reads it.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Group {
    pub id: String,
    pub name: String,
    pub members: Vec<String>,
    /// Every post waits for a moderator.
    pub moderated: bool,
    /// A non-member may post, and that post always waits.
    pub accepts_outside: bool,
    pub moderators: Vec<String>,
    pub banned: Vec<String>,
}

/// What was posted: sent at once, or waiting for a moderator.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Posted {
    pub id: String,
    pub queued: i64,
    pub waiting: bool,
}

/// One post, as a moderator reads it.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Post {
    pub id: String,
    pub group: String,
    pub sender: String,
    pub subject: String,
    pub body: String,
    pub state: String,
    pub note: String,
}

/// What `save` writes. An empty moderator list is only allowed when nothing
/// has to wait.
pub struct Writing<'a> {
    pub id: Option<&'a str>,
    pub name: &'a str,
    pub members: &'a [String],
    pub moderated: bool,
    pub accepts_outside: bool,
    pub moderators: &'a [String],
    pub banned: &'a [String],
}

#[derive(Debug, Clone, SurrealValue)]
struct GroupRow {
    id: String,
    name: String,
    moderated: bool,
    accepts_outside: bool,
}

#[derive(Debug, Clone, SurrealValue)]
struct AddressRow {
    group: String,
    address: String,
}

#[derive(Debug, Clone, SurrealValue, Serialize)]
#[serde(rename_all = "camelCase")]
struct PostRow {
    id: String,
    group: String,
    sender: Option<String>,
    subject: String,
    body: String,
    state: String,
    note: Option<String>,
    decided_by: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct SaveGroup {
    #[serde(default)]
    id: Option<String>,
    name: String,
    #[serde(default)]
    members: Vec<String>,
    #[serde(default)]
    moderated: bool,
    #[serde(default)]
    accepts_outside: bool,
    #[serde(default)]
    moderators: Vec<String>,
    #[serde(default)]
    banned: Vec<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct PostGroup {
    id: String,
    subject: String,
    #[serde(default)]
    body: String,
    /// Absent when the list itself posts, which an unmoderated list allows.
    #[serde(default)]
    sender: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct DecideGroup {
    id: String,
    approve: bool,
    #[serde(default)]
    note: String,
}

#[derive(Debug, Deserialize)]
struct OnlyId {
    id: String,
}

fn a_name(raw: &str) -> Result<String> {
    let name = raw.trim();
    if name.is_empty() || name.chars().count() > NAME_MOST {
        return Err(AppError::new("mail.group_bad_name").on_field("name"));
    }
    Ok(name.to_string())
}

fn addresses(raw: &[String], field: &str) -> Result<Vec<String>> {
    let mut out = Vec::new();
    for one in raw {
        let address = one.trim().to_lowercase();
        if address.is_empty() {
            continue;
        }
        if address.parse::<lettre::Address>().is_err() {
            return Err(AppError::new("mail.group_bad_address").on_field(field));
        }
        if !out.contains(&address) {
            out.push(address);
        }
    }
    if out.len() > ADDRESSES_MOST {
        return Err(AppError::new("mail.group_too_many").on_field(field));
    }
    Ok(out)
}

fn listed(list: &[String], address: &str) -> bool {
    list.iter().any(|one| one == address)
}

fn deliverable(group: &Group) -> Vec<String> {
    group
        .members
        .iter()
        .filter(|address| !listed(&group.banned, address))
        .cloned()
        .collect()
}

async fn rows(handle: &Handle) -> Result<Vec<GroupRow>> {
    let mut response = handle
        .conn()
        .query(
            "SELECT record::id(id) AS id, name, moderated, accepts_outside
             FROM mail_group ORDER BY name",
        )
        .await
        .map_err(AppError::from)?;
    response.take(0).map_err(AppError::from)
}

async fn address_rows(handle: &Handle, table: &str) -> Result<Vec<AddressRow>> {
    // Each statement is this file's own. The name only chooses which one.
    let mut response = match table {
        "mail_group_member" => {
            handle
                .conn()
                .query(
                    "SELECT record::id(group) AS group, address FROM mail_group_member ORDER BY address",
                )
                .await
        }
        "mail_group_moderator" => {
            handle
                .conn()
                .query(
                    "SELECT record::id(group) AS group, address FROM mail_group_moderator ORDER BY address",
                )
                .await
        }
        "mail_group_ban" => {
            handle
                .conn()
                .query(
                    "SELECT record::id(group) AS group, address FROM mail_group_ban ORDER BY address",
                )
                .await
        }
        _ => return Err(AppError::internal("mail.group_no_such")),
    }
    .map_err(AppError::from)?;
    response.take(0).map_err(AppError::from)
}

fn assemble(
    groups: Vec<GroupRow>,
    members: Vec<AddressRow>,
    moderators: Vec<AddressRow>,
    banned: Vec<AddressRow>,
) -> Vec<Group> {
    let take = |rows: &[AddressRow], id: &str| -> Vec<String> {
        rows.iter()
            .filter(|row| row.group == id)
            .map(|row| row.address.clone())
            .collect()
    };
    groups
        .into_iter()
        .map(|group| Group {
            members: take(&members, &group.id),
            moderators: take(&moderators, &group.id),
            banned: take(&banned, &group.id),
            id: group.id,
            name: group.name,
            moderated: group.moderated,
            accepts_outside: group.accepts_outside,
        })
        .collect()
}

/// Every list, who is on it, who moderates it and who is banned.
pub async fn list(handle: &Handle) -> Result<Vec<Group>> {
    Ok(assemble(
        rows(handle).await?,
        address_rows(handle, "mail_group_member").await?,
        address_rows(handle, "mail_group_moderator").await?,
        address_rows(handle, "mail_group_ban").await?,
    ))
}

/// One list, or `mail.group_no_such`.
pub async fn one(handle: &Handle, id: &str) -> Result<Group> {
    list(handle)
        .await?
        .into_iter()
        .find(|group| group.id == id)
        .ok_or_else(|| AppError::not_found("mail.group_no_such"))
}

/// Save a list. A new one is made when no id is given. Members, moderators
/// and banned addresses replace whoever was named, in the same transaction
/// as that delete: a failure leaves the previous addresses.
pub async fn save(handle: &Handle, writing: Writing<'_>) -> Result<Group> {
    let name = a_name(writing.name)?;
    let members = addresses(writing.members, "members")?;
    let moderators = addresses(writing.moderators, "moderators")?;
    let banned = addresses(writing.banned, "banned")?;
    if (writing.moderated || writing.accepts_outside) && moderators.is_empty() {
        return Err(AppError::new("mail.group_no_moderator").on_field("moderators"));
    }
    let id = match writing.id.map(str::trim).filter(|id| !id.is_empty()) {
        Some(id) => {
            if one(handle, id).await.is_err() {
                return Err(AppError::not_found("mail.group_no_such"));
            }
            id.to_string()
        }
        None => crate::ids::new_id(),
    };
    handle
        .guarded(
            "UPSERT type::record('mail_group', $id) SET
                 name = $name, moderated = $moderated, accepts_outside = $outside;
             DELETE mail_group_member WHERE group = type::record('mail_group', $id);
             DELETE mail_group_moderator WHERE group = type::record('mail_group', $id);
             DELETE mail_group_ban WHERE group = type::record('mail_group', $id);
             FOR $address IN $members {
                 CREATE mail_group_member SET
                     group = type::record('mail_group', $id), address = $address;
             };
             FOR $address IN $moderators {
                 CREATE mail_group_moderator SET
                     group = type::record('mail_group', $id), address = $address;
             };
             FOR $address IN $banned {
                 CREATE mail_group_ban SET
                     group = type::record('mail_group', $id), address = $address;
             };",
        )
        .bind("id", id.clone())
        .bind("name", name.clone())
        .bind("moderated", writing.moderated)
        .bind("outside", writing.accepts_outside)
        .bind("members", &members)
        .bind("moderators", &moderators)
        .bind("banned", &banned)
        .run()
        .await?;
    Ok(Group {
        id,
        name,
        members,
        moderated: writing.moderated,
        accepts_outside: writing.accepts_outside,
        moderators,
        banned,
    })
}

fn post_of(row: PostRow) -> Post {
    Post {
        id: row.id,
        group: row.group,
        sender: row.sender.unwrap_or_default(),
        subject: row.subject,
        body: row.body,
        state: row.state,
        note: row.note.unwrap_or_default(),
    }
}

const POST_FIELDS: &str = "record::id(id) AS id, record::id(group) AS group, sender, subject, \
     body, state, note, decided_by";

async fn post_row(handle: &Handle, id: &str) -> Result<PostRow> {
    let found: Option<PostRow> = handle
        .conn()
        .query(format!(
            "SELECT {POST_FIELDS} FROM type::record('mail_group_post', $id)"
        ))
        .bind(("id", id.to_string()))
        .await
        .map_err(AppError::from)?
        .take(0)
        .map_err(AppError::from)?;
    found.ok_or_else(|| AppError::not_found("mail.group_no_such_post"))
}

/// Posts still waiting for a moderator.
pub async fn waiting(handle: &Handle) -> Result<Vec<Post>> {
    let rows: Vec<PostRow> = handle
        .conn()
        .query(format!(
            "SELECT {POST_FIELDS} FROM mail_group_post WHERE state = 'waiting' ORDER BY id"
        ))
        .await
        .map_err(AppError::from)?
        .take(0)
        .map_err(AppError::from)?;
    Ok(rows.into_iter().map(post_of).collect())
}

async fn insert_post(
    handle: &Handle,
    group: &str,
    sender: Option<&str>,
    subject: &str,
    body: &str,
    state: &str,
) -> Result<String> {
    let id = crate::ids::new_id();
    handle
        .guarded(
            "CREATE type::record('mail_group_post', $id) SET
                 group = type::record('mail_group', $group),
                 sender = $sender ?? NONE,
                 subject = $subject,
                 body = $body,
                 state = $state,
                 note = NONE,
                 decided_by = NONE;",
        )
        .bind("id", id.clone())
        .bind("group", group.to_string())
        .bind("sender", sender.map(str::to_string))
        .bind("subject", subject.to_string())
        .bind("body", body.to_string())
        .bind("state", state.to_string())
        .run()
        .await?;
    Ok(id)
}

async fn queue_one(
    ctx: &Ctx,
    kind: &str,
    about: &str,
    address: &str,
    subject: &str,
    body: &str,
) -> Result<bool> {
    Ok(outgoing::queue(
        ctx,
        Outgoing {
            kind: kind.to_string(),
            about: about.to_string(),
            address: address.to_string(),
            subject: subject.to_string(),
            body: body.to_string(),
            files: Vec::new(),
            draft: false,
            for_whom: None,
        },
    )
    .await?
    .is_some())
}

async fn queue_members(
    ctx: &Ctx,
    about: &str,
    members: &[String],
    subject: &str,
    body: &str,
) -> Result<i64> {
    let mut queued = 0_i64;
    for address in members {
        if queue_one(ctx, "mail_group", about, address, subject, body).await? {
            queued += 1;
        }
    }
    Ok(queued)
}

fn told(group: &str, subject: &str, note: &str, approved: bool) -> (String, String) {
    let subject_code = if approved {
        "mail.group_approved_subject"
    } else {
        "mail.group_rejected_subject"
    };
    let body_code = if approved {
        "mail.group_approved_body"
    } else {
        "mail.group_rejected_body"
    };
    let params = [("name", group), ("subject", subject)];
    let mut body = crate::i18n::in_every_language(body_code, &params);
    if !note.is_empty() {
        body.push_str("\n\n");
        body.push_str(&crate::i18n::in_every_language(
            "mail.group_decision_note",
            &[("note", note)],
        ));
    }
    (
        crate::i18n::in_every_language(subject_code, &[("subject", subject)]),
        body,
    )
}

/// Queue one mail to each member who is not banned, or hold the post.
///
/// `sender` absent is the list posting to itself, which only an unmoderated
/// list allows. The post's id is new every time, so a second post is not
/// collapsed into the first by the outbox's once-rule.
pub async fn post(
    ctx: &Ctx,
    id: &str,
    sender: Option<&str>,
    subject: &str,
    body: &str,
) -> Result<Posted> {
    let subject = subject.trim();
    if subject.is_empty() {
        return Err(AppError::new("field.required").on_field("subject"));
    }
    if subject.chars().count() > SUBJECT_MOST || body.chars().count() > BODY_MOST {
        let field = if subject.chars().count() > SUBJECT_MOST {
            "subject"
        } else {
            "body"
        };
        return Err(AppError::new("mail.group_too_long").on_field(field));
    }
    let group = one(ctx.handle(), id).await?;
    let sender = match sender.map(str::trim).filter(|address| !address.is_empty()) {
        Some(address) => {
            let address = address.to_lowercase();
            if address.parse::<lettre::Address>().is_err() {
                return Err(AppError::new("mail.group_bad_address").on_field("sender"));
            }
            Some(address)
        }
        None => None,
    };
    if let Some(address) = sender.as_deref()
        && listed(&group.banned, address)
    {
        return Err(AppError::new("mail.group_banned").on_field("sender"));
    }
    let members = deliverable(&group);
    if members.is_empty() {
        return Err(AppError::new("mail.group_empty").on_field("members"));
    }
    let from_outside = sender
        .as_deref()
        .is_some_and(|address| !listed(&group.members, address));
    if from_outside && !group.accepts_outside {
        return Err(AppError::new("mail.group_outsider").on_field("sender"));
    }
    let holds = group.moderated || from_outside;
    if holds && sender.is_none() {
        return Err(AppError::new("field.required").on_field("sender"));
    }
    if holds {
        let id = insert_post(
            ctx.handle(),
            &group.id,
            sender.as_deref(),
            subject,
            body,
            "waiting",
        )
        .await?;
        return Ok(Posted {
            id,
            queued: 0,
            waiting: true,
        });
    }
    let id = insert_post(
        ctx.handle(),
        &group.id,
        sender.as_deref(),
        subject,
        body,
        "approved",
    )
    .await?;
    let queued = queue_members(ctx, &id, &members, subject, body).await?;
    Ok(Posted {
        id,
        queued,
        waiting: false,
    })
}

/// The address of the account that is signed in, read when the decision is
/// made. The row names the account; the address is `fn::who`.
async fn who_signs(ctx: &Ctx) -> Result<String> {
    let found: Option<String> = ctx
        .handle()
        .conn()
        .query("RETURN fn::who($id)")
        .bind(("id", ctx.principal().user.clone()))
        .await
        .map_err(AppError::from)?
        .take(0)
        .map_err(AppError::from)?;
    found
        .filter(|text| text.parse::<lettre::Address>().is_ok())
        .ok_or_else(|| AppError::new("mail.group_not_moderator").on_field("moderator"))
}

/// A named moderator approves or rejects a waiting post. The sender is told,
/// and an approval is what the members receive.
pub async fn decide(ctx: &Ctx, id: &str, decider: &str, approve: bool, note: &str) -> Result<Post> {
    let note = note.trim();
    if note.chars().count() > NOTE_MOST {
        return Err(AppError::new("mail.group_too_long").on_field("note"));
    }
    let decider = decider.trim().to_lowercase();
    if decider.parse::<lettre::Address>().is_err() {
        return Err(AppError::new("mail.group_bad_address").on_field("moderator"));
    }
    let existing = post_row(ctx.handle(), id).await?;
    if existing.state != "waiting" {
        return Err(AppError::new("mail.group_not_waiting").on_field("state"));
    }
    let group = one(ctx.handle(), &existing.group).await?;
    if listed(&group.banned, &decider) {
        return Err(AppError::new("mail.group_banned").on_field("moderator"));
    }
    if !listed(&group.moderators, &decider) {
        return Err(AppError::new("mail.group_not_moderator").on_field("moderator"));
    }
    let Some(sender) = existing.sender.clone() else {
        return Err(AppError::new("field.required").on_field("sender"));
    };
    let state = if approve { "approved" } else { "rejected" };
    let updated: Vec<PostRow> = ctx
        .handle()
        .guarded(format!(
            "UPDATE type::record('mail_group_post', $id) SET
                 state = $state, note = $note ?? NONE, decided_by = $by
             WHERE state = 'waiting'
             RETURN {POST_FIELDS}"
        ))
        .bind("id", id.to_string())
        .bind("state", state.to_string())
        .bind("note", (!note.is_empty()).then_some(note.to_string()))
        .bind("by", decider)
        .run()
        .await?
        .answer()?;
    let Some(row) = updated.into_iter().next() else {
        return Err(AppError::new("mail.group_not_waiting").on_field("state"));
    };
    if approve {
        let members = deliverable(&group);
        if let Err(err) = queue_members(ctx, &row.id, &members, &row.subject, &row.body).await {
            // The decision and the queue are two writes. A queue that fails
            // puts the post back to waiting, so the same decision can be tried
            // again. Mail already queued stays; the outbox sends that address
            // once.
            ctx.handle()
                .guarded(
                    "UPDATE type::record('mail_group_post', $id) SET
                         state = 'waiting', note = NONE, decided_by = NONE
                     WHERE state = 'approved';",
                )
                .bind("id", id.to_string())
                .run()
                .await?;
            return Err(err);
        }
    }
    let (subject, body) = told(&group.name, &row.subject, note, approve);
    queue_one(ctx, "mail_group_notice", &row.id, &sender, &subject, &body).await?;
    Ok(post_of(row))
}

/// Remove a list, everyone named on it, and its posts.
pub async fn remove(handle: &Handle, id: &str) -> Result<()> {
    let _group = one(handle, id).await?;
    handle
        .guarded(
            "DELETE mail_group_post WHERE group = type::record('mail_group', $id);
             DELETE mail_group_moderator WHERE group = type::record('mail_group', $id);
             DELETE mail_group_ban WHERE group = type::record('mail_group', $id);
             DELETE mail_group_member WHERE group = type::record('mail_group', $id);
             DELETE type::record('mail_group', $id);",
        )
        .bind("id", id.to_string())
        .run()
        .await?;
    Ok(())
}

pub fn definitions() -> Vec<crate::registry::ActionDef> {
    use crate::registry::{ActionDef, ActionKind};
    vec![
        ActionDef {
            name: "mail.groups",
            permission: MAIL,
            kind: ActionKind::Read,
            confirm: false,
            script_safe: false,
            summary: "The mailing lists, who receives them, who moderates them and who is banned",
            personal: &["members", "moderators", "banned"],
            handler: |ctx, _input| {
                Box::pin(
                    async move { Ok(serde_json::json!({ "items": list(ctx.handle()).await? })) },
                )
            },
        },
        ActionDef {
            name: "mail.save_group",
            permission: MAIL,
            kind: ActionKind::Write,
            confirm: false,
            script_safe: false,
            summary: "Save a mailing list, its members, its moderators and its banned addresses",
            personal: &["members", "moderators", "banned"],
            handler: |ctx, input| {
                Box::pin(async move {
                    let asked: SaveGroup = crate::wire::read(input)?;
                    if let Some(id) = asked.id.as_deref()
                        && let Ok(before) = one(ctx.handle(), id).await
                    {
                        ctx.remember(&before);
                    }
                    serde_json::to_value(
                        save(
                            ctx.handle(),
                            Writing {
                                id: asked.id.as_deref(),
                                name: &asked.name,
                                members: &asked.members,
                                moderated: asked.moderated,
                                accepts_outside: asked.accepts_outside,
                                moderators: &asked.moderators,
                                banned: &asked.banned,
                            },
                        )
                        .await?,
                    )
                    .map_err(|_| AppError::internal("action.bad_output"))
                })
            },
        },
        ActionDef {
            name: "mail.post_group",
            permission: MAIL,
            kind: ActionKind::Write,
            confirm: false,
            script_safe: false,
            summary: "Post to a mailing list. A moderated post waits, and so does one from outside",
            personal: &["sender"],
            handler: |ctx, input| {
                Box::pin(async move {
                    let asked: PostGroup = crate::wire::read(input)?;
                    let sender = {
                        let trimmed = asked.sender.trim();
                        if trimmed.is_empty() {
                            None
                        } else {
                            Some(trimmed.to_string())
                        }
                    };
                    let posted = post(
                        &ctx,
                        &asked.id,
                        sender.as_deref(),
                        &asked.subject,
                        &asked.body,
                    )
                    .await?;
                    Ok(serde_json::json!({
                        "id": posted.id,
                        "queued": posted.queued,
                        "waiting": posted.waiting,
                    }))
                })
            },
        },
        ActionDef {
            name: "mail.group_posts",
            permission: MAIL,
            kind: ActionKind::Read,
            confirm: false,
            script_safe: false,
            summary: "Posts on mailing lists that are waiting for a moderator",
            personal: &["sender"],
            handler: |ctx, _input| {
                Box::pin(
                    async move { Ok(serde_json::json!({ "items": waiting(ctx.handle()).await? })) },
                )
            },
        },
        ActionDef {
            name: "mail.decide_group",
            permission: MAIL,
            kind: ActionKind::Write,
            confirm: false,
            script_safe: false,
            summary: "Approve or reject a mailing-list post that is waiting, and tell the sender",
            personal: &["sender"],
            handler: |ctx, input| {
                Box::pin(async move {
                    let asked: DecideGroup = crate::wire::read(input)?;
                    if let Ok(before) = post_row(ctx.handle(), &asked.id).await {
                        ctx.remember(&post_of(before));
                    }
                    let decider = who_signs(&ctx).await?;
                    let decided =
                        decide(&ctx, &asked.id, &decider, asked.approve, &asked.note).await?;
                    serde_json::to_value(decided)
                        .map_err(|_| AppError::internal("action.bad_output"))
                })
            },
        },
        ActionDef {
            name: "mail.remove_group",
            permission: MAIL,
            kind: ActionKind::Write,
            confirm: true,
            script_safe: false,
            summary: "Remove a mailing list",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let asked: OnlyId = crate::wire::read(input)?;
                    if let Ok(before) = one(ctx.handle(), &asked.id).await {
                        ctx.remember(&before);
                    }
                    remove(ctx.handle(), &asked.id).await?;
                    Ok(serde_json::json!({ "id": asked.id }))
                })
            },
        },
    ]
}
