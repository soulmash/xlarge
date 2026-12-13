use crate::context::Ctx;

use super::ActionDef;

/// The action that decides a step of an approval.
pub(super) const DECIDE: &str = "approvals.decide";

/// The word a write puts in its own answer to say it changed nothing at all.
///
/// Reserved: no action may use this key for anything else, because the chain
/// reads it.
pub const UNCHANGED: &str = "unchanged";

/// Say, in a write's own answer, that this call changed nothing.
///
/// **Only a handler may say this, and only about itself.** The scheduler calls
/// `events.drain` every fifteen seconds and `alerts.evaluate` every five
/// minutes in every served workspace, working or not, and both are writes — so
/// a workspace where nobody worked all year collected about six thousand chain
/// entries a day saying the machine had looked at an empty outbox. The day's
/// real work was buried in them, `xlarge-server admin audit` had to walk millions of
/// hash-linked entries to verify a year in which nothing happened, and every
/// takeout carried them.
///
/// The chain is not allowed to work this out for itself. A chain that decided
/// when a write was not a write would be a chain that can be wrong, and
/// "AUDIT NOT WRITTEN" is the worst line this product can print. So the
/// handler states it — it is the only thing that knows what it did — and the
/// registry does nothing but read the statement and check it against the one
/// piece of evidence it has (see `said_it_changed_nothing`).
///
/// A handler says it only when no statement it ran could have written a row.
/// "Found nothing" is not "asked for nothing": if a pass touched a row at all,
/// even to put it back as it was, it changed something and the chain says so.
pub fn unchanged(answer: serde_json::Value) -> serde_json::Value {
    let mut object = match answer {
        serde_json::Value::Object(map) => map,
        serde_json::Value::Null => serde_json::Map::new(),
        other => {
            let mut map = serde_json::Map::new();
            map.insert("value".into(), other);
            map
        }
    };
    object.insert(UNCHANGED.into(), serde_json::Value::Bool(true));
    serde_json::Value::Object(object)
}

/// Whether this write may leave the chain alone.
///
/// Two conditions, and both of them are somebody else's word rather than a
/// guess of this function's: the handler said so, in the answer it returned,
/// and nothing in the call contradicts it.
///
/// The contradiction is the before-image. A handler calls `ctx.remember` on its
/// way to changing a record, so a call that both remembered one and claims to
/// have changed nothing is a call in which one of the two statements is false.
/// The chain is not the place to find out which, so the entry is written and
/// the disagreement is shouted.
pub(super) fn said_it_changed_nothing(
    ctx: &Ctx,
    def: &ActionDef,
    result: &serde_json::Value,
) -> bool {
    if result.get(UNCHANGED) != Some(&serde_json::Value::Bool(true)) {
        return false;
    }
    if ctx.remembered().is_some() {
        tracing::error!(
            action = def.name,
            tenant = ctx.tenant().as_str(),
            "a write said it changed nothing and remembered what it was about to change; the \
             entry was written. One of the two is wrong, and the chain is not where that is \
             settled"
        );
        return false;
    }
    tracing::debug!(
        action = def.name,
        tenant = ctx.tenant().as_str(),
        "a write found nothing to do and said so; the chain says nothing"
    );
    true
}

/// The word a write puts in its own answer to say it is this person's own
/// preference, kept on them, and not a fact of the workspace (spec 153).
///
/// Reserved, as `unchanged` is: the chain reads it.
pub const PREFERENCE: &str = "preference";

/// Say, in a write's own answer, that this call is the person's own preference.
///
/// A tap on simple or advanced writes a row and changes what that person sees.
/// It is still not the workspace's history: a folded group is the same kind of
/// fact, and the chain would fill up with it. The handler says so. The
/// registry believes it only when the permission is the person's own
/// (`permission::Verb::Own`) and the call remembered nothing it was about to
/// change. A workspace's own write that says the word anyway is recorded, and
/// the disagreement is shouted: the chain is not where that is settled.
pub fn preference(answer: serde_json::Value) -> serde_json::Value {
    let mut object = match answer {
        serde_json::Value::Object(map) => map,
        serde_json::Value::Null => serde_json::Map::new(),
        other => {
            let mut map = serde_json::Map::new();
            map.insert("value".into(), other);
            map
        }
    };
    object.insert(PREFERENCE.into(), serde_json::Value::Bool(true));
    serde_json::Value::Object(object)
}

/// Whether this write may leave the chain alone because it is a preference.
///
/// The handler said so, the permission is one a person holds of their own, and
/// nothing in the call contradicts it. A before-image means the handler also
/// claimed a record was about to change, which a preference does not do.
pub(super) fn said_it_is_a_preference(
    ctx: &Ctx,
    def: &ActionDef,
    result: &serde_json::Value,
) -> bool {
    if result.get(PREFERENCE) != Some(&serde_json::Value::Bool(true)) {
        return false;
    }
    if ctx.remembered().is_some() {
        tracing::error!(
            action = def.name,
            tenant = ctx.tenant().as_str(),
            "a write said it was a preference and remembered what it was about to change; the \
             entry was written. One of the two is wrong, and the chain is not where that is \
             settled"
        );
        return false;
    }
    if crate::permission::Verb::of(def.permission) != crate::permission::Verb::Own {
        tracing::error!(
            action = def.name,
            permission = def.permission,
            tenant = ctx.tenant().as_str(),
            "a write said it was a preference, and its permission is not a person's own; the \
             entry was written"
        );
        return false;
    }
    tracing::debug!(
        action = def.name,
        tenant = ctx.tenant().as_str(),
        "a person's own preference; the chain says nothing"
    );
    true
}

/// Say so, loudly, when a hook remembered a before-image.
///
/// The before-image belongs to the action: it is what the record looked like
/// before this call changed it, and the audit chain hashes it. A hook now gets
/// its own slot, so it can no longer take the action's — but a hook that calls
/// `remember` is a hook whose author believed it was recording something, and
/// silently dropping that is how the first version of this bug survived a whole
/// phase. It is dropped and named, not dropped quietly.
pub(super) fn complain_if_it_remembered(hook_ctx: &Ctx, hook: &str, action: &str) {
    if hook_ctx.remembered().is_some() {
        tracing::error!(
            hook,
            action,
            "a hook called `remember`; a before-image belongs to the action, so this one was \
             discarded. If the hook needs to record something, it writes its own audit entry."
        );
    }
}

/// The one write an owner looking without changing may send: switching
/// back (spec 131).
pub const CHANGE_AGAIN: &str = "auth.change_again";

/// What an action's name ends with when it is sent without a name (spec
/// 129): the door writes no account into the request's trace, keeps no retry
/// key and no traffic for it, and the chain names nobody and keeps neither its
/// input nor its answer. Its handler keeps no account either.
pub const UNNAMED: &str = "_unnamed";

/// Whether an action is one sent without a name.
pub fn is_unnamed(action: &str) -> bool {
    action.ends_with(UNNAMED)
}
