//! The bell: the event stream, following a record, and what a person has seen.

use super::*;

/// The bell, filling by itself.
///
/// The client is told when something arrives rather than asking every minute.
/// The previous system polled every sixty seconds, registered webhooks that
/// never fired, and had no realtime transport anywhere in its tree; freshness
/// was a promise nobody kept.
pub async fn events(
    State(api): State<Api>,
    headers: HeaderMap,
    axum::extract::Query(asked): axum::extract::Query<StreamTicket>,
) -> Result<
    Sse<impl futures::Stream<Item = std::result::Result<Event, std::convert::Infallible>>>,
    ApiError,
> {
    use futures::StreamExt;

    // A browser presents a ticket in the address, because its event stream
    // cannot set a header; a script presents its session in the header, as it
    // does everywhere else. A ticket is spent on the way in, and a session
    // token in the address is refused, so a token never ends up in a log.
    let ctx = match (asked.ticket, bearer(&headers)) {
        (Some(ticket), _) => {
            let tenant = api.served.workspace_of(&headers)?;
            Ctx::open_with_ticket(&api.db, &api.files, tenant.as_str(), &ticket).await?
        }
        (None, Some(_)) => context_of(&api, &headers).await?,
        (None, None) => return Err(AppError::unauthorized("identity.no_session").into()),
    };
    // A customer following their portal link is nobody on the staff: the bell
    // is the laboratory's, and a portal session holds the role a staff member
    // reading it would hold. Refused here because this door is not the
    // registry's, where the portal is refused everything it was not given.
    if ctx.principal().portal.is_some() {
        return Err(AppError::forbidden("portal.not_allowed")
            .with("action", "events")
            .into());
    }
    // Nor is a guest at a table (spec 032): what a guest listens to is the
    // table, through following it.
    if ctx.principal().guest.is_some() {
        return Err(AppError::forbidden("guest.not_allowed")
            .with("action", "events")
            .into());
    }
    let span = tracing::Span::current();
    span.record("tenant", ctx.tenant().as_str());
    span.record("actor", ctx.principal().user.as_str());
    let stream =
        xlarge_platform::notify::watch(ctx.handle().clone(), &ctx.principal().user, ctx.role())
            .await?;

    let events = stream.map(|value| {
        Ok(Event::default()
            .event("notification")
            .data(value.to_string()))
    });

    // A stream ends when the authority that opened it does. Every other request
    // reads the session again, so closing an account, changing a role or
    // suspending the workspace takes effect on the next click; this one was
    // authorised once and then lived for as long as somebody left a tab open,
    // which meant a dismissed manager went on being told what their old role is
    // told — stocktake amounts, expired-batch alerts — until they chose to stop
    // listening.
    let watching = {
        let pulse = api.limits.pulse;
        let api = api.clone();
        let principal = ctx.principal().clone();
        let role = ctx.role();
        let tenant = ctx.tenant().as_str().to_string();
        async move {
            loop {
                tokio::time::sleep(pulse).await;
                if let Err(gone) = still_allowed(&api, &tenant, &principal, role).await {
                    tracing::info!(
                        actor = principal.user,
                        code = %gone.code,
                        "a stream was closed: the authority it was opened with is gone"
                    );
                    return;
                }
            }
        }
    };
    let events = events.take_until(Box::pin(watching));

    // A comment every fifteen seconds, so a connection through a proxy that
    // closes quiet sockets stays open.
    Ok(Sse::new(events).keep_alive(KeepAlive::default()))
}

/// What this product lets somebody follow, worked out from its manifests once
/// and checked then (`follow::catalog`).
pub(super) fn followable(api: &Api) -> xlarge_platform::error::Result<&'static [Followable]> {
    static CATALOG: std::sync::OnceLock<Vec<Followable>> = std::sync::OnceLock::new();
    if let Some(catalog) = CATALOG.get() {
        return Ok(catalog);
    }
    let catalog = xlarge_platform::follow::catalog(&product().manifests()?, &api.registry)?;
    Ok(CATALOG.get_or_init(|| catalog))
}

/// One record, followed (spec 032): "this changed", every time it or a row
/// that links to it is written, for somebody who may read it.
///
/// Who may follow is asked the way the screen reads the record: the read named
/// is called as the follower, with the record's id, before anything is
/// listened to, so a follower is held to the module's own rule. A guest
/// follows the record their pass is for and no other. What is sent is the
/// record's name and nothing of it; the screen reads it again. The stream ends
/// with the authority that opened it, as the bell's does: a guest's when the
/// table is closed or the pass runs out.
pub async fn follow(
    State(api): State<Api>,
    headers: HeaderMap,
    axum::extract::Query(asked): axum::extract::Query<Following>,
) -> Result<
    Sse<impl futures::Stream<Item = std::result::Result<Event, std::convert::Infallible>>>,
    ApiError,
> {
    use futures::StreamExt;

    let ctx = match (asked.ticket.as_deref(), bearer(&headers)) {
        (Some(ticket), _) => {
            let tenant = api.served.workspace_of(&headers)?;
            Ctx::open_with_ticket(&api.db, &api.files, tenant.as_str(), ticket).await?
        }
        (None, Some(_)) => context_of(&api, &headers).await?,
        (None, None) => return Err(AppError::unauthorized("identity.no_session").into()),
    };
    if ctx.principal().portal.is_some() {
        return Err(AppError::forbidden("portal.not_allowed")
            .with("action", "follow")
            .into());
    }
    let followable = xlarge_platform::follow::find(followable(&api)?, &asked.record, &asked.read)
        .ok_or_else(|| {
        AppError::not_found("follow.not_followable").with("record", &asked.record)
    })?;
    if let Some(mine) = ctx.principal().guest.as_deref()
        && mine != asked.record
    {
        return Err(AppError::forbidden("guest.not_yours").into());
    }
    count_a_guest(&ctx).await?;
    let span = tracing::Span::current();
    span.record("tenant", ctx.tenant().as_str());
    span.record("actor", ctx.principal().user.as_str());
    // May they read it? Asked exactly as their screen asks.
    let id = asked
        .record
        .split_once(':')
        .map_or("", |(_, id)| id)
        .to_string();
    api.registry
        .call(&ctx, &asked.read, follow_input(&asked.record))
        .await?;

    let changes =
        xlarge_platform::follow::watch(ctx.handle().clone(), &asked.record, followable).await?;
    let said = serde_json::json!({ "record": asked.record }).to_string();
    // What changed between the screen being drawn and the stream listening
    // reached no live query (spec 140): with the live queries now in place,
    // the record is read once more and compared with what the screen saw. A
    // difference is the stream's first event, once per opening, whatever the
    // read answers next time. A follower that sends no `seen` is followed as
    // before.
    let missed = match asked.seen.as_deref() {
        Some(seen) => follow_seen(&api, &ctx, &asked.record, &asked.read).await? != seen,
        None => false,
    };
    let first = missed.then(|| Ok(Event::default().event("changed").data(said.clone())));
    let events = futures::stream::iter(first)
        .chain(changes.map(move |()| Ok(Event::default().event("changed").data(said.clone()))));
    let watching = {
        let pulse = api.limits.pulse;
        let api = api.clone();
        let principal = ctx.principal().clone();
        let role = ctx.role();
        let tenant = ctx.tenant().as_str().to_string();
        let read = asked.read.clone();
        let input = serde_json::json!({ "id": id, "record": asked.record });
        async move {
            loop {
                tokio::time::sleep(pulse).await;
                // The person, their role and a session, and then the record's
                // own read, asked again as it was asked on the way in: a
                // module's rule — who works at which business — can say no
                // while all three still hold (Yerly's P3 audit, 2026-10-08).
                let gone = match still_allowed(&api, &tenant, &principal, role).await {
                    Err(gone) => Some(gone),
                    Ok(()) => api.registry.call(&ctx, &read, input.clone()).await.err(),
                };
                if let Some(gone) = gone {
                    tracing::info!(
                        actor = principal.user,
                        code = %gone.code,
                        "a follower was let go: the authority it was opened with is gone"
                    );
                    return;
                }
            }
        }
    };
    Ok(Sse::new(events.take_until(Box::pin(watching))).keep_alive(KeepAlive::default()))
}

/// Whether the authority a stream was opened with still holds.
///
/// The same three things every request establishes, asked again: the workspace
/// still serves requests, the person is still here with the role they had, and
/// they still hold a session. The codes are the ones the door already answers
/// with; nobody is told any of this, because there is nobody left to tell —
/// the stream simply ends.
pub async fn still_allowed(
    api: &Api,
    tenant: &str,
    principal: &xlarge_platform::identity::Principal,
    role: xlarge_platform::identity::Role,
) -> Result<(), AppError> {
    // The workspace first: one that refuses every request is not a workspace
    // that should go on answering a request which never finished.
    let handle = xlarge_platform::context::door(&api.db, tenant).await?;
    // A guest's authority is their pass: ended when the table closed or when
    // it ran out (spec 032).
    if principal.guest.is_some() {
        let pass = principal.session.as_deref().unwrap_or_default();
        return match xlarge_platform::identity::live_guest_pass(&handle, pass).await? {
            Some(_) => Ok(()),
            None => Err(AppError::unauthorized("identity.no_session")),
        };
    }
    let user = xlarge_platform::identity::get_by_id(&handle, &principal.user).await?;
    if !user.state()?.may_sign_in() {
        return Err(AppError::unauthorized("identity.disabled"));
    }
    if user.role()? != role {
        // Their sessions ended with the old authority (`identity::set_role`),
        // and so does what was opened under it.
        return Err(AppError::unauthorized("identity.no_session"));
    }
    // Narrowed or widened since the stream opened (spec 037): it ends at this
    // pulse, and the one opened again is held to the new list. Their sessions
    // go on; the stream's authority was read once, when it opened.
    if user.modules != principal.modules {
        return Err(AppError::unauthorized("identity.no_session"));
    }
    // The list and the delegation, the same way (spec 149): the stream ends
    // at this pulse when either changed, and the one opened again is held
    // to what was read. An empty list and none are the same list.
    if listed(&user.added) != listed(&principal.added) || user.delegation != principal.delegation {
        return Err(AppError::unauthorized("identity.no_session"));
    }
    // The very session that opened the stream — through a ticket, the tab
    // that asked for it — and not any session the person still holds
    // elsewhere: signing that tab out ends it, and so
    // does the second step becoming required when the session never took it.
    // Ending somebody's sessions, which a dismissal, a new password and a role
    // change all do, ends it too.
    xlarge_platform::identity::stream_still_holds(&handle, principal.session.as_deref()).await?;
    Ok(())
}

/// An empty added list and none are the same list (spec 149).
pub(super) fn listed(added: &Option<Vec<String>>) -> Option<&[String]> {
    added.as_deref().filter(|added| !added.is_empty())
}

#[derive(serde::Deserialize)]
pub struct StreamTicket {
    ticket: Option<String>,
}

/// What a follower asks for (spec 032): the record, as `table:id`, the read
/// its screen reads it with, and the ticket a browser opens a stream with.
#[derive(serde::Deserialize)]
pub struct Following {
    record: String,
    read: String,
    ticket: Option<String>,
    /// What the screen saw of the record when it was drawn (spec 140).
    seen: Option<String>,
}

/// What a follow read is asked with, when a screen is drawn and when its
/// stream opens: the same both times, so the same record answers the same.
fn follow_input(record: &str) -> serde_json::Value {
    let id = record.split_once(':').map_or("", |(_, id)| id);
    serde_json::json!({ "id": id, "record": record })
}

/// What a person following `record` through `read` sees of it now, as a
/// digest (spec 140): the screen is given it when drawn, and the stream
/// compares it when it opens. One function at both ends.
pub(crate) async fn follow_seen(
    api: &Api,
    ctx: &Ctx,
    record: &str,
    read: &str,
) -> Result<String, AppError> {
    let answer = api.registry.call(ctx, read, follow_input(record)).await?;
    Ok(seen_of(&answer))
}

/// A SHA-256 of an answer as canonical JSON: object keys sorted at every
/// depth, so the same answer digests the same whichever order it was built
/// in. `follow_reads_answer_the_same_twice` holds every followable read to it.
pub fn seen_of(answer: &serde_json::Value) -> String {
    fn write(value: &serde_json::Value, out: &mut String) {
        match value {
            serde_json::Value::Object(map) => {
                let mut keys: Vec<&String> = map.keys().collect();
                keys.sort();
                out.push('{');
                for (at, key) in keys.into_iter().enumerate() {
                    if at > 0 {
                        out.push(',');
                    }
                    out.push_str(&serde_json::Value::String(key.clone()).to_string());
                    out.push(':');
                    write(&map[key], out);
                }
                out.push('}');
            }
            serde_json::Value::Array(items) => {
                out.push('[');
                for (at, item) in items.iter().enumerate() {
                    if at > 0 {
                        out.push(',');
                    }
                    write(item, out);
                }
                out.push(']');
            }
            other => out.push_str(&other.to_string()),
        }
    }
    use sha2::{Digest, Sha256};
    let mut text = String::new();
    write(answer, &mut text);
    hex::encode(Sha256::digest(text.as_bytes()))
}
