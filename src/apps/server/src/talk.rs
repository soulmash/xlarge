//! People talking (spec 077), the server's part: the actions a screen, the
//! bubble and the follow stream call.
//!
//! The server's rather than the platform's, like the chain read back: a
//! record's conversation is for whoever may read the record's history, and
//! which modules a kind of record belongs to is known only to the registry
//! this build was put together from (`chain::may_read_kind`). Two people's is
//! for the two of them. A person's alone, every one: an agent neither reads
//! nor writes a message for anybody (A28), and a customer's portal session
//! never reaches one.

use serde::Deserialize;
use xlarge_platform::company;
use xlarge_platform::context::Ctx;
use xlarge_platform::error::{AppError, Result};
use xlarge_platform::identity::{self, User};
use xlarge_platform::page::Page;
use xlarge_platform::permission;
use xlarge_platform::registry::{ActionDef, ActionKind};
use xlarge_platform::talk::{self, About, Id};
use xlarge_platform::wire::read;

use crate::chain;

/// Everything a person may do here is their own: every role holds it.
const OWN: &str = "talk.own";

/// What names a person, or what they wrote: masked for an agent, a marker in
/// the chain (spec 023).
const PERSONAL: &[&str] = &["text", "by", "name", "label", "mentions"];

/// The read a follow stream asks, as the person following, before it listens
/// to a conversation (spec 032).
pub const FOLLOWED_BY: &str = xlarge_platform::follow::TALK_READ;

pub fn definitions() -> Vec<ActionDef> {
    vec![
        ActionDef {
            name: "talk.on",
            permission: OWN,
            kind: ActionKind::Read,
            confirm: false,
            script_safe: true,
            summary: "A record's conversation: its messages, newest first, by page",
            personal: PERSONAL,
            handler: |ctx, input| {
                Box::pin(async move {
                    let asked: OnRecord = read(input.clone())?;
                    let page: Page = read(input)?;
                    person_only(&ctx)?;
                    record_readable(&ctx, &asked.kind, &asked.id).await?;
                    listed(&ctx, &talk::on_record(&asked.kind, &asked.id), &page).await
                })
            },
        },
        ActionDef {
            name: "talk.about",
            permission: OWN,
            kind: ActionKind::Read,
            confirm: false,
            script_safe: true,
            summary: "Around a record's conversation: who may be told, whether it is read, and what to follow",
            personal: PERSONAL,
            handler: |ctx, input| {
                Box::pin(async move {
                    let asked: OnRecord = read(input)?;
                    around(&ctx, &asked).await
                })
            },
        },
        ActionDef {
            name: FOLLOWED_BY,
            permission: OWN,
            kind: ActionKind::Read,
            confirm: false,
            script_safe: true,
            summary: "One conversation, by its id: its messages newest first",
            personal: PERSONAL,
            handler: |ctx, input| {
                Box::pin(async move {
                    let asked: ById = read(input.clone())?;
                    let page: Page = read(input)?;
                    one(&ctx, &asked.id, &page).await
                })
            },
        },
        ActionDef {
            name: "talk.write",
            permission: OWN,
            kind: ActionKind::Write,
            confirm: false,
            script_safe: true,
            summary: "Write on a record's conversation, naming colleagues to tell",
            personal: PERSONAL,
            handler: |ctx, input| {
                Box::pin(async move {
                    let asked: Write = read(input)?;
                    write_on(&ctx, asked).await
                })
            },
        },
        ActionDef {
            name: "talk.write_to",
            permission: OWN,
            kind: ActionKind::Write,
            confirm: false,
            script_safe: false,
            summary: "Write to one colleague: the conversation between the two of you",
            personal: PERSONAL,
            handler: |ctx, input| {
                Box::pin(async move {
                    let asked: WriteTo = read(input)?;
                    write_to(&ctx, asked).await
                })
            },
        },
        ActionDef {
            name: "talk.take_back",
            permission: OWN,
            kind: ActionKind::Write,
            confirm: false,
            script_safe: false,
            summary: "Take back a message of one's own: its words go, its line says so",
            personal: PERSONAL,
            handler: |ctx, input| {
                Box::pin(async move {
                    person_only(&ctx)?;
                    let asked: ById = read(input)?;
                    let talk = talk::take_back(ctx.handle(), ctx.actor(), &asked.id).await?;
                    Ok(serde_json::json!({
                        "id": asked.id,
                        "talk": talk,
                        "said": { "code": "talk.taken_back" },
                    }))
                })
            },
        },
        ActionDef {
            name: "talk.seen",
            permission: OWN,
            kind: ActionKind::Write,
            confirm: false,
            script_safe: false,
            summary: "Mark a conversation read up to now, and its notice with it",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let asked: ById = read(input)?;
                    may_open(&ctx, &asked.id).await?;
                    if let Some(found) = talk::find(ctx.handle(), &asked.id).await? {
                        talk::seen(ctx.handle(), &found, ctx.actor()).await?;
                    }
                    Ok(serde_json::json!({ "id": asked.id, "read": true }))
                })
            },
        },
        ActionDef {
            name: "talk.mine",
            permission: OWN,
            kind: ActionKind::Read,
            confirm: false,
            script_safe: true,
            summary: "One's conversations with colleagues, the one moved last first",
            personal: PERSONAL,
            handler: |ctx, _input| {
                Box::pin(async move {
                    person_only(&ctx)?;
                    let rows = talk::mine(ctx.handle(), ctx.actor()).await?;
                    Ok(serde_json::json!({ "rows": rows, "rule": rule(&ctx).await? }))
                })
            },
        },
        ActionDef {
            name: "talk.accept_rule",
            permission: OWN,
            kind: ActionKind::Write,
            confirm: false,
            script_safe: false,
            summary: "Accept the rule before writing to a colleague: one-to-one messages are for work alone",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    person_only(&ctx)?;
                    let asked: Rule = read(input)?;
                    talk::accept_rule(ctx.handle(), ctx.actor(), asked.version).await?;
                    Ok(serde_json::json!({ "rule": rule(&ctx).await? }))
                })
            },
        },
        ActionDef {
            name: "talk.people",
            permission: OWN,
            kind: ActionKind::Read,
            confirm: false,
            script_safe: true,
            summary: "The colleagues one may write to: everybody with an open account here",
            personal: PERSONAL,
            handler: |ctx, _input| {
                Box::pin(async move {
                    person_only(&ctx)?;
                    let people: Vec<serde_json::Value> = open_accounts(&ctx)
                        .await?
                        .into_iter()
                        .filter(|user| user.id != ctx.actor())
                        .map(|user| serde_json::json!({ "id": user.id, "name": user.name }))
                        .collect();
                    Ok(serde_json::json!({ "people": people }))
                })
            },
        },
        ActionDef {
            name: "talk.years",
            permission: "erasure.admin",
            kind: ActionKind::Read,
            confirm: false,
            script_safe: true,
            summary: "How many years a message is kept",
            personal: &[],
            handler: |ctx, _input| {
                Box::pin(async move {
                    let floor = records_floor(&ctx).await?;
                    Ok(serde_json::json!({
                        "pairs": talk::pair_years(ctx.handle()).await?,
                        "pairsMost": talk::PAIR_YEARS,
                        "records": talk::record_years(ctx.handle(), floor).await?,
                        "recordsLeast": floor,
                        "recordsMost": talk::RECORD_YEARS.max(floor),
                    }))
                })
            },
        },
        ActionDef {
            name: "talk.set_years",
            permission: "platform.admin",
            kind: ActionKind::Write,
            confirm: false,
            script_safe: false,
            summary: "Say how many years each kind of conversation is kept: one to two between people, a record's never fewer than its records'",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let asked: Years = read(input)?;
                    let floor = records_floor(&ctx).await?;
                    let (pairs, records) =
                        talk::set_years(ctx.handle(), asked.pairs, asked.records, floor).await?;
                    Ok(serde_json::json!({
                        "pairs": pairs,
                        "records": records,
                        "said": { "code": "talk.years_set" },
                    }))
                })
            },
        },
        ActionDef {
            name: "talk.forget",
            permission: "platform.admin",
            kind: ActionKind::Write,
            confirm: false,
            script_safe: false,
            summary: "Delete every message older than the workspace's years, and every conversation left empty",
            personal: &[],
            handler: |ctx, _input| {
                Box::pin(async move {
                    let floor = records_floor(&ctx).await?;
                    let forgotten = talk::forget(ctx.handle(), ctx.now(), floor).await?;
                    Ok(serde_json::to_value(forgotten).unwrap_or_default())
                })
            },
        },
        ActionDef {
            name: "talk.channels",
            permission: OWN,
            kind: ActionKind::Read,
            confirm: false,
            script_safe: true,
            summary: "The team and topic channels one may open, the one moved last first, with unread counts",
            personal: PERSONAL,
            handler: |ctx, _input| {
                Box::pin(async move {
                    person_only(&ctx)?;
                    let rows = talk::channels(ctx.handle(), ctx.actor()).await?;
                    Ok(serde_json::json!({
                        "rows": rows,
                        "years": talk::channel_years(ctx.handle()).await?,
                        "mostYears": talk::MOST_CHANNEL_YEARS,
                    }))
                })
            },
        },
        ActionDef {
            name: "talk.channel",
            permission: OWN,
            kind: ActionKind::Read,
            confirm: false,
            script_safe: true,
            summary: "One channel: its members, its messages newest first, and what this person has not read",
            personal: PERSONAL,
            handler: |ctx, input| {
                Box::pin(async move {
                    let asked: ById = read(input.clone())?;
                    let page: Page = read(input)?;
                    one_channel(&ctx, &asked.id, &page).await
                })
            },
        },
        ActionDef {
            name: "talk.create_channel",
            permission: OWN,
            kind: ActionKind::Write,
            confirm: false,
            script_safe: false,
            summary: "Make a team channel everybody may join, or a topic channel by invitation",
            personal: PERSONAL,
            handler: |ctx, input| {
                Box::pin(async move {
                    person_only(&ctx)?;
                    let asked: NewChannel = read(input)?;
                    let made = talk::create_channel(
                        ctx.handle(),
                        ctx.actor(),
                        &asked.name,
                        asked.topic.as_deref(),
                        &asked.kind,
                    )
                    .await?;
                    Ok(serde_json::json!({ "channel": made }))
                })
            },
        },
        ActionDef {
            name: "talk.join_channel",
            permission: OWN,
            kind: ActionKind::Write,
            confirm: false,
            script_safe: false,
            summary: "Join a team channel",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    person_only(&ctx)?;
                    let asked: ById = read(input)?;
                    talk::join(ctx.handle(), &asked.id, ctx.actor()).await?;
                    Ok(serde_json::json!({ "id": asked.id, "joined": true }))
                })
            },
        },
        ActionDef {
            name: "talk.add_to_channel",
            permission: OWN,
            kind: ActionKind::Write,
            confirm: false,
            script_safe: false,
            summary: "Add a colleague to a channel one belongs to",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    person_only(&ctx)?;
                    let asked: AddMember = read(input)?;
                    let channel = channel_open(&ctx, &asked.id).await?;
                    if !talk::is_member(ctx.handle(), &channel.id, ctx.actor()).await? {
                        return Err(AppError::forbidden("talk.channel_not_a_member"));
                    }
                    let open = open_accounts(&ctx)
                        .await?
                        .into_iter()
                        .any(|user| user.id == asked.person);
                    if !open {
                        return Err(AppError::new("talk.not_open").on_field("person"));
                    }
                    talk::add_member(ctx.handle(), &channel.id, &asked.person).await?;
                    Ok(serde_json::json!({ "id": channel.id, "person": asked.person }))
                })
            },
        },
        ActionDef {
            name: "talk.leave_channel",
            permission: OWN,
            kind: ActionKind::Write,
            confirm: false,
            script_safe: false,
            summary: "Leave a channel: its messages stay",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    person_only(&ctx)?;
                    let asked: ById = read(input)?;
                    talk::leave(ctx.handle(), &asked.id, ctx.actor()).await?;
                    Ok(serde_json::json!({ "id": asked.id, "joined": false }))
                })
            },
        },
        ActionDef {
            name: "talk.channel_write",
            permission: OWN,
            kind: ActionKind::Write,
            confirm: false,
            script_safe: false,
            summary: "Write in a channel, naming members it mentions",
            personal: PERSONAL,
            handler: |ctx, input| {
                Box::pin(async move {
                    person_only(&ctx)?;
                    let asked: WriteChannel = read(input)?;
                    let written = talk::write_channel(
                        ctx.handle(),
                        ctx.actor(),
                        &asked.id,
                        &asked.text,
                        &asked.mentions,
                    )
                    .await?;
                    talk::tell_mentions(
                        ctx.handle(),
                        ctx.actor(),
                        &name_of(&ctx).await?,
                        &asked.id,
                        &written.told,
                    )
                    .await;
                    Ok(serde_json::json!({
                        "id": asked.id,
                        "message": written.said,
                        "mentions": written.told,
                    }))
                })
            },
        },
        ActionDef {
            name: "talk.react",
            permission: OWN,
            kind: ActionKind::Write,
            confirm: false,
            script_safe: false,
            summary: "Put one emoji on a channel message, or clear that emoji by putting it again",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    person_only(&ctx)?;
                    let asked: React = read(input)?;
                    let view = talk::react(
                        ctx.handle(),
                        &asked.id,
                        &asked.message,
                        ctx.actor(),
                        &asked.emoji,
                    )
                    .await?;
                    serde_json::to_value(view).map_err(|_| AppError::internal("action.bad_output"))
                })
            },
        },
        ActionDef {
            name: "talk.react_on",
            permission: OWN,
            kind: ActionKind::Write,
            confirm: false,
            script_safe: false,
            summary: "Put one emoji on a record's message, or clear that emoji by putting it again",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    person_only(&ctx)?;
                    let asked: ReactOn = read(input)?;
                    record_readable(&ctx, &asked.kind, &asked.id).await?;
                    let view = talk::react_on(
                        ctx.handle(),
                        &asked.kind,
                        &asked.id,
                        &asked.message,
                        ctx.actor(),
                        &asked.emoji,
                    )
                    .await?;
                    serde_json::to_value(view).map_err(|_| AppError::internal("action.bad_output"))
                })
            },
        },
        ActionDef {
            name: "talk.channel_seen",
            permission: OWN,
            kind: ActionKind::Write,
            confirm: false,
            script_safe: false,
            summary: "Mark a channel read up to now, and its mention notice with it",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    person_only(&ctx)?;
                    let asked: ById = read(input)?;
                    channel_open(&ctx, &asked.id).await?;
                    talk::channel_seen(ctx.handle(), &asked.id, ctx.actor()).await?;
                    Ok(serde_json::json!({ "id": asked.id, "read": true }))
                })
            },
        },
        ActionDef {
            name: "talk.channel_years",
            permission: "platform.admin",
            kind: ActionKind::Read,
            confirm: false,
            script_safe: true,
            summary: "How long a channel's messages are kept: no end until an admin sets one",
            personal: &[],
            handler: |ctx, _input| {
                Box::pin(async move {
                    Ok(serde_json::json!({
                        "years": talk::channel_years(ctx.handle()).await?,
                        "most": talk::MOST_CHANNEL_YEARS,
                    }))
                })
            },
        },
        ActionDef {
            name: "talk.set_channel_years",
            permission: "platform.admin",
            kind: ActionKind::Write,
            confirm: false,
            script_safe: false,
            summary: "Set how many years a channel's messages are kept, or clear it to keep them with no end",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let asked: ChannelYears = read(input)?;
                    let asked = asked.years.filter(|years| *years != 0);
                    let years = talk::set_channel_years(ctx.handle(), asked).await?;
                    Ok(serde_json::json!({ "years": years }))
                })
            },
        },
    ]
}

#[derive(Debug, Deserialize)]
struct ById {
    id: String,
}

/// Which record's conversation.
#[derive(Debug, Deserialize)]
struct OnRecord {
    kind: String,
    id: String,
}

#[derive(Debug, Deserialize)]
struct Write {
    kind: String,
    id: String,
    /// The screen the record is shown on, for the notice to open.
    screen: String,
    /// What that screen calls the record: "S-0012".
    #[serde(default)]
    label: Option<String>,
    text: String,
    /// The colleagues to tell, by account.
    #[serde(default)]
    tell: Vec<String>,
}

#[derive(Debug, Deserialize)]
struct WriteTo {
    to: String,
    text: String,
}

#[derive(Debug, Deserialize)]
struct Years {
    // A screen's number box sends what was typed, as text.
    #[serde(deserialize_with = "xlarge_platform::wire::whole")]
    pairs: i64,
    #[serde(deserialize_with = "xlarge_platform::wire::whole")]
    records: i64,
}

#[derive(Debug, Deserialize)]
struct Rule {
    version: i64,
}

#[derive(Debug, Deserialize)]
struct NewChannel {
    name: String,
    #[serde(default)]
    topic: Option<String>,
    #[serde(default = "team")]
    kind: String,
}

fn team() -> String {
    "team".into()
}

#[derive(Debug, Deserialize)]
struct AddMember {
    id: String,
    person: String,
}

#[derive(Debug, Deserialize)]
struct WriteChannel {
    id: String,
    text: String,
    #[serde(default)]
    mentions: Vec<String>,
}

#[derive(Debug, Deserialize)]
struct React {
    id: String,
    message: String,
    emoji: String,
}

#[derive(Debug, Deserialize)]
struct ReactOn {
    kind: String,
    id: String,
    message: String,
    emoji: String,
}

#[derive(Debug, Deserialize)]
struct ChannelYears {
    /// A number of years, or nothing to keep messages with no end.
    #[serde(default)]
    years: Option<i64>,
}

/// A channel this person may open: a team channel to anybody here, a topic
/// channel to its members alone. Read from the channel's row.
async fn channel_open(ctx: &Ctx, id: &str) -> Result<talk::Channel> {
    person_only(ctx)?;
    let channel = talk::channel(ctx.handle(), id).await?;
    if channel.kind == "topic" && !talk::is_member(ctx.handle(), &channel.id, ctx.actor()).await? {
        return Err(AppError::not_found("talk.no_such_channel"));
    }
    Ok(channel)
}

/// One channel's screen: its members, its messages, and what this person has
/// not read. A non-member of a team channel may look before joining.
async fn one_channel(ctx: &Ctx, id: &str, page: &Page) -> Result<serde_json::Value> {
    let channel = channel_open(ctx, id).await?;
    let listing = talk::page(ctx.handle(), &channel.id, page).await?;
    let me = ctx.actor();
    let ids: Vec<String> = listing.rows.iter().map(|said| said.id.clone()).collect();
    let reactions = talk::reactions(ctx.handle(), &ids, me).await?;
    let rows: Vec<serde_json::Value> = listing
        .rows
        .iter()
        .map(|said| {
            let mut row = serde_json::to_value(said).unwrap_or_default();
            row["mine"] = serde_json::json!(said.by.as_ref().is_some_and(|by| by.id == me));
            let view = reactions.get(&said.id).cloned().unwrap_or_default();
            row["reactions"] = serde_json::to_value(&view.counts).unwrap_or_default();
            row["myReaction"] = serde_json::json!(view.mine);
            row
        })
        .collect();
    let joined = talk::is_member(ctx.handle(), &channel.id, me).await?;
    let members = talk::members(ctx.handle(), &channel.id).await?;
    let members: Vec<serde_json::Value> = members
        .into_iter()
        .map(|member| {
            serde_json::json!({
                "id": member.id,
                "name": member.name,
                "presence": xlarge_platform::presence::state(
                    ctx.tenant().as_str(),
                    &member.id,
                    ctx.now(),
                ),
            })
        })
        .collect();
    Ok(serde_json::json!({
        "channel": { "id": channel.id, "name": channel.name, "topic": channel.topic,
                     "kind": channel.kind },
        "rows": rows,
        "nextCursor": listing.next_cursor,
        "members": members,
        "joined": joined,
        "unread": joined && talk::unread(ctx.handle(), &channel.id, me).await?,
        "follow": { "record": format!("channel:{}", talk::channel_ref(&channel.id)),
                    "read": FOLLOWED_BY },
    }))
}

/// The rule as it is worded now, and what this person accepted of it.
async fn rule(ctx: &Ctx) -> Result<serde_json::Value> {
    let accepted = talk::rule_accepted(ctx.handle(), ctx.actor()).await?;
    Ok(serde_json::json!({
        "version": talk::RULE_VERSION,
        "accepted": accepted.as_ref().is_some_and(|a| a.version == talk::RULE_VERSION),
        "acceptedAt": accepted.map(|a| a.accepted_at),
    }))
}

/// The longest this workspace keeps any record's people (spec 030): a
/// record's conversation is kept no shorter (A33).
async fn records_floor(ctx: &Ctx) -> Result<i64> {
    let catalog = crate::modules::personal()?;
    Ok(xlarge_platform::erasure::retention(ctx.handle(), catalog)
        .await?
        .iter()
        .map(|kept| kept.years)
        .max()
        .unwrap_or(talk::RECORD_YEARS))
}

/// A person's own, and a person's alone: signed in, or listening on the
/// one-minute ticket their own session took for a stream (the follow
/// stream asks `talk.one` that way before it listens). Never an agent, the
/// console, a customer's portal or a guest.
fn person_only(ctx: &Ctx) -> Result<()> {
    let principal = ctx.principal();
    let a_person = matches!(principal.kind.as_str(), "person" | "stream" | "script");
    if !a_person || principal.portal.is_some() || principal.guest.is_some() {
        return Err(AppError::forbidden("talk.person_only"));
    }
    Ok(())
}

fn id_of_talk(talk_id: &str) -> &str {
    talk_id.strip_prefix("channel:").unwrap_or(talk_id)
}

/// May this person open this conversation: a record's when they may read the
/// record's history and the record exists, two people's when they are one of
/// the two. Read from the id alone, so it is asked the same way before the
/// first message as after it. Answers what the id says.
async fn may_open(ctx: &Ctx, talk_id: &str) -> Result<Id> {
    person_only(ctx)?;
    let id = Id::parse(talk_id).ok_or_else(|| AppError::not_found("talk.not_found"))?;
    match &id {
        Id::Record { kind, id: key } => {
            record_readable(ctx, kind, key).await?;
        }
        Id::Pair { one, other } => {
            if ctx.actor() != one && ctx.actor() != other {
                return Err(AppError::not_found("talk.not_found"));
            }
        }
        Id::Channel { .. } => {
            channel_open(ctx, id_of_talk(talk_id)).await?;
        }
    }
    Ok(id)
}

/// The record's history is this person's to read, and the record is there:
/// the modules it belongs to. A person who may not read the kind is refused
/// before anything is looked up, so a record that does not exist and one that
/// does are refused the same way.
async fn record_readable(ctx: &Ctx, kind: &str, id: &str) -> Result<Vec<&'static str>> {
    let owners = chain::may_read_kind(ctx, kind)?;
    if Id::parse(&talk::on_record(kind, id)).is_none() {
        return Err(AppError::not_found("talk.no_such_record").with("kind", kind));
    }
    let mut response = ctx
        .handle()
        .conn()
        .query("RETURN record::exists(type::record($kind, $id))")
        .bind(("kind", kind.to_string()))
        .bind(("id", id.to_string()))
        .await
        .map_err(AppError::from)?;
    let exists: Option<bool> = response.take(0).map_err(AppError::from)?;
    // A record of a company they are not in is answered as one that is not
    // there (specs 189, 199).
    if exists != Some(true) || !company::may_read_record(ctx.handle(), kind, id).await? {
        return Err(AppError::not_found("talk.no_such_record").with("kind", kind));
    }
    Ok(owners)
}

/// The people of the company a record belongs to, by id. None is everybody:
/// the record is every company's, or the workspace has one company.
async fn people_of_record(ctx: &Ctx, kind: &str, id: &str) -> Result<Option<Vec<String>>> {
    match company::reads_record(ctx.handle(), kind, id).await? {
        Some(Some(company)) => identity::people_of_company(ctx.handle(), &company).await,
        _ => Ok(None),
    }
}

/// The colleagues who may read this record: [`readers`] of its kind who are in
/// its company.
async fn readers_of_record(
    ctx: &Ctx,
    owners: &[&str],
    people: Option<&Vec<String>>,
) -> Result<Vec<User>> {
    let mut found = readers(ctx, owners).await?;
    found.retain(|user| people.is_none_or(|ids| ids.contains(&user.id)));
    Ok(found)
}

/// Everybody with an open account here: working, or invited and not yet
/// signed in.
async fn open_accounts(ctx: &Ctx) -> Result<Vec<User>> {
    Ok(identity::list_users(ctx.handle())
        .await?
        .into_iter()
        .filter(|user| matches!(user.state.as_str(), "active" | "invited"))
        .collect())
}

/// Whether another person may read a record whose kind these modules own: the
/// rule `chain::may_read_kind` applies to the caller, read for them. Their
/// account, not the caller's: the role, the added list and the delegation
/// (spec 149). A module they were narrowed away from stays closed.
pub(crate) fn reads(ctx: &Ctx, user: &User, owners: &[&str]) -> bool {
    let Ok(principal) = identity::Principal::of_account(user, ctx.now()) else {
        return false;
    };
    owners.iter().all(|module| {
        ctx.workspace_has(module)
            && permission::allows_for(&principal, &format!("{module}.read"))
            && principal.reaches(module)
    })
}

/// The colleagues who may read a record of this kind, the caller left out:
/// the people a writer may name to tell.
pub(crate) async fn readers(ctx: &Ctx, owners: &[&str]) -> Result<Vec<User>> {
    Ok(open_accounts(ctx)
        .await?
        .into_iter()
        .filter(|user| user.id != ctx.actor() && reads(ctx, user, owners))
        .collect())
}

/// What a conversation answers with: its messages, newest first, each saying
/// whether it is the reader's own.
async fn listed(ctx: &Ctx, talk_id: &str, page: &Page) -> Result<serde_json::Value> {
    let listing = talk::page(ctx.handle(), talk_id, page).await?;
    let me = ctx.actor();
    // A record's conversation shows reactions under each message. Two people's
    // chat does not: that table is messaging, and reactions stay on the work.
    let record = talk_id.starts_with("r_");
    let reactions = if record {
        let ids: Vec<String> = listing.rows.iter().map(|said| said.id.clone()).collect();
        talk::record_reactions(ctx.handle(), &ids, me).await?
    } else {
        std::collections::BTreeMap::new()
    };
    let rows: Vec<serde_json::Value> = listing
        .rows
        .iter()
        .map(|said| {
            let mut row = serde_json::to_value(said).unwrap_or_default();
            row["mine"] = serde_json::json!(said.by.as_ref().is_some_and(|by| by.id == me));
            if record {
                let view = reactions.get(&said.id).cloned().unwrap_or_default();
                row["reactions"] = serde_json::to_value(&view.counts).unwrap_or_default();
                row["myReaction"] = serde_json::json!(view.mine);
            }
            row
        })
        .collect();
    Ok(serde_json::json!({
        "talk": talk_id,
        "rows": rows,
        "nextCursor": listing.next_cursor,
        "unread": talk::unread(ctx.handle(), talk_id, me).await?,
    }))
}

/// Around a record's conversation, for its card: who the writer may name,
/// whether the reader has read the newest, and what the screen follows to
/// hear of the next message (spec 032).
async fn around(ctx: &Ctx, asked: &OnRecord) -> Result<serde_json::Value> {
    person_only(ctx)?;
    let owners = record_readable(ctx, &asked.kind, &asked.id).await?;
    let talk_id = talk::on_record(&asked.kind, &asked.id);
    let company = people_of_record(ctx, &asked.kind, &asked.id).await?;
    let people: Vec<serde_json::Value> = readers_of_record(ctx, &owners, company.as_ref())
        .await?
        .into_iter()
        .map(|user| serde_json::json!({ "id": user.id, "name": user.name }))
        .collect();
    Ok(serde_json::json!({
        "talk": talk_id,
        "people": people,
        "unread": talk::unread(ctx.handle(), &talk_id, ctx.actor()).await?,
        "follow": { "record": format!("talk:{talk_id}"), "read": FOLLOWED_BY },
    }))
}

async fn one(ctx: &Ctx, talk_id: &str, page: &Page) -> Result<serde_json::Value> {
    let talk_id = talk_id.strip_prefix("talk:").unwrap_or(talk_id);
    let id = may_open(ctx, talk_id).await?;
    let mut answer = listed(ctx, talk_id, page).await?;
    if let Id::Pair { one, other } = id {
        let them = if ctx.actor() == one { other } else { one };
        let found = identity::get_by_id(ctx.handle(), &them).await.ok();
        let open = found
            .as_ref()
            .is_some_and(|user| matches!(user.state.as_str(), "active" | "invited"));
        let name = found
            .filter(|user| user.state != "deleted")
            .map(|user| user.name);
        answer["other"] = serde_json::json!({ "id": them, "name": name });
        answer["open"] = serde_json::json!(open);
    }
    Ok(answer)
}

/// The writer's name as a notice says it.
async fn name_of(ctx: &Ctx) -> Result<String> {
    if ctx.principal().is_script() {
        return Ok(ctx.actor().to_string());
    }
    Ok(identity::get_by_id(ctx.handle(), ctx.actor()).await?.name)
}

/// A screen's name, as a notice's link carries it: `partners.partner`.
fn screen_name(screen: &str) -> Result<&str> {
    let plain = !screen.is_empty()
        && screen.len() <= 80
        && screen.contains('.')
        && screen
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '_' | '.' | '-'));
    if plain {
        Ok(screen)
    } else {
        Err(AppError::new("talk.not_a_screen").on_field("screen"))
    }
}

async fn write_on(ctx: &Ctx, asked: Write) -> Result<serde_json::Value> {
    person_only(ctx)?;
    let owners = record_readable(ctx, &asked.kind, &asked.id).await?;
    let screen = screen_name(&asked.screen)?.to_string();
    let company = people_of_record(ctx, &asked.kind, &asked.id).await?;
    // Only somebody who may read the record is told of it: a name the writer
    // may not tell is refused, rather than told nothing.
    if !asked.tell.is_empty() {
        let may: Vec<String> = readers_of_record(ctx, &owners, company.as_ref())
            .await?
            .into_iter()
            .map(|u| u.id)
            .collect();
        if let Some(stranger) = asked.tell.iter().find(|person| !may.contains(person)) {
            return Err(AppError::new("talk.may_not_be_told")
                .with("person", stranger)
                .on_field("tell"));
        }
    }
    let about = About::Record {
        kind: asked.kind,
        id: asked.id,
        screen,
        label: asked.label,
    };
    let mut written =
        talk::write(ctx.handle(), ctx.actor(), &about, &asked.text, &asked.tell).await?;
    // Whoever is in the conversation and no longer in the record's company
    // hears no more of it.
    written
        .told
        .retain(|person| company.as_ref().is_none_or(|ids| ids.contains(person)));
    talk::tell_of(
        ctx.handle(),
        ctx.actor(),
        &name_of(ctx).await?,
        &about,
        &written.told,
    )
    .await;
    Ok(serde_json::json!({
        "talk": about.talk(),
        "message": written.said,
        "told": written.told.len(),
    }))
}

async fn write_to(ctx: &Ctx, asked: WriteTo) -> Result<serde_json::Value> {
    person_only(ctx)?;
    if asked.to == ctx.actor() {
        return Err(AppError::new("talk.not_to_yourself").on_field("to"));
    }
    if !talk::may_write_to_people(ctx.handle(), ctx.actor()).await? {
        return Err(
            AppError::conflict("talk.rule_not_accepted").with("version", talk::RULE_VERSION)
        );
    }
    let open = open_accounts(ctx)
        .await?
        .into_iter()
        .any(|user| user.id == asked.to);
    if !open {
        return Err(AppError::new("talk.not_open").on_field("to"));
    }
    let about = About::Pair {
        one: ctx.actor().to_string(),
        other: asked.to.clone(),
    };
    let written = talk::write(ctx.handle(), ctx.actor(), &about, &asked.text, &[asked.to]).await?;
    talk::tell_of(
        ctx.handle(),
        ctx.actor(),
        &name_of(ctx).await?,
        &about,
        &written.told,
    )
    .await;
    Ok(serde_json::json!({
        "talk": about.talk(),
        "message": written.said,
    }))
}
