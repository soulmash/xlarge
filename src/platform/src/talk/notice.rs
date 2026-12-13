use crate::db::Handle;
use crate::notify::{self, To};

use super::{About, channel_key, channel_ref, label, rule_for};

/// Tell everybody taking part of a message, but its writer: one notice per
/// conversation while they have not read it, said by the writer
/// (`Message::sent_by`, spec 075). A record's opens the record's screen; two
/// people's opens their conversation in the bubble.
///
/// After the message is kept, and never undoing it: a bell that did not ring
/// leaves the message in the conversation, read the next time it is opened.
pub async fn tell_of(
    handle: &Handle,
    writer: &str,
    writer_name: &str,
    about: &About,
    told: &[String],
) {
    for person in told {
        let message = match about {
            About::Record {
                id,
                screen,
                label: given,
                ..
            } => notify::Message::to(To::Person(person.clone()), "talk.wrote_on")
                .with(serde_json::json!({
                    "from": writer_name,
                    "label": label(given.as_deref()).unwrap_or_default(),
                }))
                .pointing_at(format!("screen:{screen}"))
                .once_about(rule_for(person), id.clone()),
            About::Pair { .. } => {
                let talk = about.talk();
                notify::Message::to(To::Person(person.clone()), "talk.wrote_to_you")
                    .with(serde_json::json!({ "from": writer_name }))
                    .pointing_at(format!("chat:{talk}"))
                    .once_about(rule_for(person), talk)
            }
        }
        .sent_by(writer);
        if let Err(err) = notify::raise(handle, message).await {
            tracing::warn!(code = %err.code, "a message rang no bell");
        }
    }
}

// Tell the members a channel message mentioned, one notice per channel
/// while they have not read it.
pub async fn tell_mentions(
    handle: &Handle,
    writer: &str,
    writer_name: &str,
    id: &str,
    told: &[String],
) {
    let key = channel_key(id).unwrap_or_else(|| id.to_string());
    for person in told {
        let message = notify::Message::to(To::Person(person.clone()), "talk.channel.mentioned")
            .with(serde_json::json!({ "from": writer_name }))
            .pointing_at(format!("channel:{}", channel_ref(&key)))
            .once_about(rule_for(person), key.clone())
            .sent_by(writer);
        if let Err(err) = notify::raise(handle, message).await {
            tracing::warn!(code = %err.code, "a mention rang no bell");
        }
    }
}
