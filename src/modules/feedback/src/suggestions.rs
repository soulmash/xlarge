//! The suggestion box (spec 129): a suggestion from anybody, with their name
//! or without; moved received -> under review -> accepted or declined with
//! the reason, by a reviewer the owner names.
//!
//! One sent without a name keeps nothing of who sent it, not even hidden:
//! its action ends in `_unnamed`, so the door writes no account into the
//! request's trace and keeps neither its address nor a retry key, the chain
//! names nobody and keeps neither what was sent nor the answer
//! (`xlarge_platform::registry::UNNAMED`); and its row is written here with
//! no writer, the day it came and no moment, under an id the database draws
//! at random, so neither its id nor its place in a list says when.

use surrealdb::types::SurrealValue;
use xlarge_platform::context::Ctx;
use xlarge_platform::db::Handle;
use xlarge_platform::error::{AppError, Result};
use xlarge_platform::identity::Role;
use xlarge_platform::notify::{Message, To};
use xlarge_platform::page::{Cursor, Listing, Page, SortKey, Source};
use xlarge_platform::wire::tidy;

use crate::model::{
    Deciding, NewSuggestion, Reviewing, Settings, Suggestion, SuggestionFilter, SuggestionRow,
};

const FIELDS: &str = "record::id(id) AS id, text, \
     (IF writer != NONE THEN record::id(writer) ELSE NONE END) AS writer, \
     writer.email AS writer_email, received_on, state, reason, \
     reviewed_by.email AS reviewed_by_email, reviewed_on, version";

const STALE: &str = "{\"code\":\"feedback.stale\",\"field\":\"version\"}";

fn today(ctx: &Ctx) -> String {
    ctx.today().date.format("%Y-%m-%d").to_string()
}

#[derive(Debug, Clone, serde::Deserialize, SurrealValue)]
struct SettingsRow {
    reviewers: Vec<String>,
    version: i64,
}

pub async fn settings(handle: &Handle) -> Result<Settings> {
    let mut found = handle
        .conn()
        .query(
            "SELECT reviewers.map(|$r| record::id($r)) AS reviewers, version
                 FROM type::record('feedback_settings', 'the')",
        )
        .await
        .map_err(AppError::from)?;
    let row: Option<SettingsRow> = found.take(0).map_err(AppError::from)?;
    Ok(row.map_or(
        Settings {
            reviewers: Vec::new(),
            version: 0,
        },
        |row| Settings {
            reviewers: row.reviewers,
            version: row.version,
        },
    ))
}

/// Whether this person reviews suggestions: the owner always, and whoever
/// the owner named.
pub async fn reviews(ctx: &Ctx) -> Result<bool> {
    Ok(ctx.role() == Role::Owner
        || settings(ctx.handle())
            .await?
            .reviewers
            .iter()
            .any(|one| one == ctx.actor()))
}

async fn row(handle: &Handle, id: &str) -> Result<SuggestionRow> {
    let mut found = handle
        .conn()
        .query(format!(
            "SELECT {FIELDS} FROM type::record('suggestion', $id)"
        ))
        .bind(("id", id.trim().to_string()))
        .await
        .map_err(AppError::from)?;
    let one: Option<SuggestionRow> = found.take(0).map_err(AppError::from)?;
    one.ok_or_else(|| AppError::not_found("feedback.no_such_suggestion").with("id", id))
}

fn shown(row: SuggestionRow, reviewer: bool) -> Suggestion {
    Suggestion {
        unnamed: row.writer.is_none(),
        may_take_up: reviewer && row.state == "received",
        may_decide: reviewer && row.state == "under_review",
        row,
    }
}

fn the_text(input: &NewSuggestion) -> Result<String> {
    let text = input.text.trim();
    if text.is_empty() || text.chars().count() > 5000 {
        return Err(AppError::new("feedback.say_it").on_field("text"));
    }
    Ok(text.to_string())
}

/// Tell the reviewers, the owner among them, that a suggestion came; never
/// who sent it.
async fn tell_reviewers(ctx: &Ctx, id: &str) -> Result<()> {
    let handle = ctx.handle();
    let mut whom = settings(handle).await?.reviewers;
    for owner in xlarge_platform::identity::list_users(handle)
        .await?
        .into_iter()
        .filter(|user| {
            user.role == "owner" && !matches!(user.state.as_str(), "disabled" | "deleted")
        })
    {
        if !whom.contains(&owner.id) {
            whom.push(owner.id);
        }
    }
    for person in whom {
        xlarge_platform::notify::raise(
            handle,
            Message::to(To::Person(person.clone()), "feedback.alert.suggestion")
                .pointing_at("screen:feedback.suggestions")
                .once_about(format!("feedback.suggestion@{person}"), id.to_string()),
        )
        .await?;
    }
    Ok(())
}

/// A suggestion with the sender's name.
pub async fn suggest(ctx: &Ctx, input: NewSuggestion) -> Result<Suggestion> {
    let text = the_text(&input)?;
    let mut made = ctx
        .handle()
        .guarded(
            "CREATE suggestion SET text = $text, writer = type::record('app_user', $me),
                 received_on = $today RETURN VALUE record::id(id);",
        )
        .bind("text", text)
        .bind("me", ctx.actor())
        .bind("today", today(ctx))
        .run()
        .await?;
    let id: Option<String> = made.take(0)?;
    let id = id.ok_or_else(|| AppError::internal("feedback.not_written"))?;
    tell_reviewers(ctx, &id).await?;
    let reviewer = reviews(ctx).await?;
    Ok(shown(row(ctx.handle(), &id).await?, reviewer))
}

/// A suggestion without a name: its row has no writer and only its day, and
/// what is answered says nothing of it but that it came, so the sender cannot
/// be found from the answer either.
pub async fn suggest_unnamed(ctx: &Ctx, input: NewSuggestion) -> Result<serde_json::Value> {
    let text = the_text(&input)?;
    let mut made = ctx
        .handle()
        .guarded(
            "CREATE suggestion SET text = $text, received_on = $today RETURN VALUE record::id(id);",
        )
        .bind("text", text)
        .bind("today", today(ctx))
        .run()
        .await?;
    let id: Option<String> = made.take(0)?;
    let id = id.ok_or_else(|| AppError::internal("feedback.not_written"))?;
    tell_reviewers(ctx, &id).await?;
    Ok(serde_json::json!({ "received": true }))
}

/// The suggestions: a reviewer's all of them (open ones unless said), anybody
/// else's the ones they sent with their name.
pub async fn list(ctx: &Ctx, filter: SuggestionFilter, page: Page) -> Result<Listing<Suggestion>> {
    let reviewer = reviews(ctx).await?;
    let show = tidy(filter.show).unwrap_or_else(|| if reviewer { "open" } else { "mine" }.into());
    let show = if reviewer { show } else { "mine".into() };
    let visibility = "(($show = 'open' AND state IN ['received', 'under_review'])
         OR ($show = 'decided' AND state IN ['accepted', 'declined'])
         OR ($show = 'mine' AND writer = type::record('app_user', $me))
         OR $show NOT IN ['open', 'decided', 'mine'])";
    let mut conditions = vec![visibility];
    if page.searched().is_some() {
        conditions.push("fn::fold_key(text) CONTAINS fn::fold_key($query)");
    }
    let mut binds = page.query_binds();
    binds.push(("show", show.into()));
    binds.push(("me", ctx.actor().to_string().into()));
    let listing = xlarge_platform::page::read(
        ctx.handle(),
        Source {
            table: "suggestion",
            fields: FIELDS,
            order_by: "received_on",
            sort_key: SortKey::Text,
            newest_first: true,
            filter: &conditions,
        },
        &page,
        binds,
        |row: &SuggestionRow| Cursor::at(row.received_on.clone(), row.id.clone()),
    )
    .await?;
    Ok(Listing {
        rows: listing
            .rows
            .into_iter()
            .map(|row| shown(row, reviewer))
            .collect(),
        next_cursor: listing.next_cursor,
    })
}

/// One suggestion: a reviewer's any, anybody else's their own named one.
pub async fn get(ctx: &Ctx, id: &str) -> Result<Suggestion> {
    let reviewer = reviews(ctx).await?;
    let row = row(ctx.handle(), id).await?;
    if !reviewer && row.writer.as_deref() != Some(ctx.actor()) {
        return Err(AppError::not_found("feedback.no_such_suggestion").with("id", id));
    }
    Ok(shown(row, reviewer))
}

async fn move_to(
    ctx: &Ctx,
    id: &str,
    version: i64,
    to: &str,
    reason: Option<String>,
) -> Result<Suggestion> {
    if !reviews(ctx).await? {
        return Err(AppError::forbidden("feedback.reviewers_only"));
    }
    let was = row(ctx.handle(), id).await?;
    ctx.handle()
        .guarded(format!(
            "LET $moved = (UPDATE type::record('suggestion', $id) SET state = $to,
                 reason = $reason ?? reason, reviewed_by = type::record('app_user', $me),
                 reviewed_on = $today, version = version + 1
             WHERE version = $version RETURN VALUE id);
             IF array::len($moved) = 0 {{ THROW '{STALE}' }};"
        ))
        .bind("id", &was.id)
        .bind("version", version)
        .bind("to", to)
        .bind("reason", reason)
        .bind("me", ctx.actor())
        .bind("today", today(ctx))
        .run()
        .await?;
    let now = row(ctx.handle(), &was.id).await?;
    // Its writer, when it has one, told of the decision.
    if let Some(writer) = now.writer.as_deref()
        && matches!(to, "accepted" | "declined")
        && writer != ctx.actor()
    {
        xlarge_platform::notify::raise(
            ctx.handle(),
            Message::to(To::Person(writer.to_string()), "feedback.alert.decided")
                .with(serde_json::json!({ "state": format!("feedback.state.{to}") }))
                .pointing_at("screen:feedback.suggestions")
                .once_about(format!("feedback.decided@{writer}"), now.id.clone()),
        )
        .await?;
    }
    Ok(shown(now, true))
}

/// Taken up for review, with a note or none.
pub async fn take_up(ctx: &Ctx, deciding: Deciding) -> Result<Suggestion> {
    let note = tidy(deciding.reason);
    move_to(ctx, &deciding.id, deciding.version, "under_review", note).await
}

/// Accepted.
pub async fn accept(ctx: &Ctx, deciding: Deciding) -> Result<Suggestion> {
    let reason = tidy(deciding.reason);
    move_to(ctx, &deciding.id, deciding.version, "accepted", reason).await
}

/// Declined, with the reason.
pub async fn decline(ctx: &Ctx, deciding: Deciding) -> Result<Suggestion> {
    let reason = tidy(deciding.reason)
        .ok_or_else(|| AppError::new("feedback.say_why").on_field("reason"))?;
    move_to(
        ctx,
        &deciding.id,
        deciding.version,
        "declined",
        Some(reason),
    )
    .await
}

/// A reviewer named, or no longer: the owner's alone.
pub async fn set_reviewer(ctx: &Ctx, input: Reviewing) -> Result<Settings> {
    if ctx.role() != Role::Owner {
        return Err(AppError::forbidden("feedback.owner_names_reviewers"));
    }
    let user = xlarge_platform::identity::get_user(ctx.handle(), input.person.trim())
        .await
        .map_err(|_| AppError::not_found("feedback.no_such_person").on_field("person"))?;
    if matches!(user.state.as_str(), "disabled" | "deleted") {
        return Err(AppError::new("feedback.no_such_person").on_field("person"));
    }
    let written = ctx
        .handle()
        .guarded(format!(
            "LET $row = type::record('feedback_settings', 'the');
             LET $person = type::record('app_user', $whom);
             IF $version = 0 AND !record::exists($row) {{
                 CREATE $row SET
                     reviewers = IF $remove THEN [] ELSE [$person] END,
                     version = 1;
             }} ELSE {{
                 LET $moved = (UPDATE $row SET
                     reviewers = IF $remove
                         THEN array::complement(reviewers ?? [], [$person])
                         ELSE array::union(reviewers ?? [], [$person]) END,
                     version = version + 1
                     WHERE version = $version RETURN VALUE id);
                 IF array::len($moved) = 0 {{ THROW '{STALE}' }};
             }};"
        ))
        .bind("whom", &user.id)
        .bind("remove", input.remove.unwrap_or(false))
        .bind("version", input.version)
        .run()
        .await;
    if let Err(err) = written {
        if err.code == "db.duplicate" || err.code == "db.conflict" {
            return Err(AppError::new("feedback.stale").on_field("version"));
        }
        return Err(err);
    }
    settings(ctx.handle()).await
}
