//! People talking (spec 077): a conversation on a record, and one between two
//! people.
//!
//! Two kinds of conversation, kept apart because the law keeps them apart
//! (the lawyer's answer A33, under the KVKK Board's principle decision
//! 2026/2035). A record's conversation is part of the work's record: it goes
//! in the takeout, is kept as long as the record must be, and a writer who
//! deletes their account leaves it said by a former colleague. Two people's
//! is messaging between employees: it never goes in the takeout
//! (`door::KEPT_OUT`), is kept two years at most, and goes with either
//! person's account. So each has its own tables: `talk`, `talk_message` and
//! `talk_reader` for records, `chat`, `chat_message` and `chat_reader` for
//! two people, the message's link to its conversation named `talk` in both.
//!
//! A conversation's id is worked out from what it is about rather than drawn,
//! and says it: a record's names the record (`on_record`, `r_sample_01J…`),
//! two people's names the two (`between`, `p_01J…_01K…`). So there is one
//! conversation per record and one per pair whoever writes first, two first
//! messages at once write the same row (the guard is the record itself), and
//! a screen can follow a conversation before its first message exists, the
//! door reading from its id alone who may (`Id::parse`).
//!
//! A third kind, a group channel (spec 178, B41), is a team's or a subject's
//! conversation: `channel`, `channel_message` and `channel_member`. Its
//! messages are kept with no end unless a workspace admin sets a retention,
//! and a message may name members it mentions. A message's instant is the
//! workspace clock, which is what the night's sweep (`talk.forget`) reads, so
//! a test moves that clock and the job deletes what is past the retention.
//!
//! Who may read which conversation is not decided here: a record's is for
//! whoever may read the record's history, which only the server knows how to
//! ask (`apps/server/src/talk.rs`); two people's is for the two of them; a
//! channel's is for its members, and a team channel may be joined by anybody
//! here. One person keeps each emoji once on a channel message and on a
//! record's message: the same emoji again clears that one, and another stays.
//! What is here keeps the rows: writing, reading by page, taking back, what
//! a person has read, the
//! rule a person accepts before writing to another, and the years a message
//! is kept.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use surrealdb::types::SurrealValue;

use crate::db::Handle;
use crate::error::{AppError, Result};

mod channel;
mod listing;
mod notice;
mod reaction;
mod retention;
mod rule;

pub use channel::{
    Channel, ChannelMine, Member, NewChannel, add_member, channel, channel_key, channel_ref,
    channel_seen, create_channel, is_member, join, leave, members, write_channel,
    write_channel_as_visitor,
};
pub use listing::{message_counts, mine, page};
pub use notice::{tell_mentions, tell_of};
pub use reaction::{ReactionCount, ReactionView, react, react_on, reactions, record_reactions};
pub use retention::{channel_years, pair_years, record_years, set_channel_years, set_years};
pub use rule::{Accepted, accept_rule, may_write_to_people, rule_accepted};

/// The longest message taken, in characters.
pub const LONGEST: usize = 2000;

/// The longest name a screen gives a record by, in characters: "S-0012".
pub const LONGEST_LABEL: usize = 80;

/// The longest name a channel may have, in characters.
pub const LONGEST_CHANNEL: usize = 120;

/// The longest topic a channel may carry, in characters.
pub const LONGEST_TOPIC: usize = 500;

/// The most years a workspace admin may keep a channel's messages. There is
/// no limit until they set one.
pub const MOST_CHANNEL_YEARS: i64 = 50;

/// How many years two people's messages are kept, at most and when the owner
/// has not said less (A33).
pub const PAIR_YEARS: i64 = 2;

/// How many years a record's conversation is kept when the owner has not
/// said: the commercial code's ten, as a record's people are
/// (`erasure::DEFAULT_YEARS`). Never fewer than the workspace keeps its
/// records (A33), which the server says (`record_years`).
pub const RECORD_YEARS: i64 = crate::erasure::DEFAULT_YEARS;

/// Which version of the rule a person accepts before writing to another
/// (A33): one-to-one messages are for work alone, never a private
/// conversation. A new wording is a new version, accepted again.
pub const RULE_VERSION: i64 = 1;

/// The rule a notice about a conversation is raised under, for one person:
/// one notice per conversation while they have not read it.
fn rule_for(person: &str) -> String {
    format!("talk.{person}")
}

/// A record's key or an account as a conversation's id may hold it: letters
/// and digits, as every id this product draws is (a ULID).
fn plain_key(key: &str) -> bool {
    !key.is_empty() && key.len() <= 64 && key.chars().all(|c| c.is_ascii_alphanumeric())
}

/// The conversation on one record: `kind` is the table it lives in, `id` its
/// key.
pub fn on_record(kind: &str, id: &str) -> String {
    format!("r_{kind}_{id}")
}

/// The conversation between two people, whichever of them is named first.
pub fn between(one: &str, other: &str) -> String {
    let (a, b) = if one <= other {
        (one, other)
    } else {
        (other, one)
    };
    format!("p_{a}_{b}")
}

/// What a conversation's id says it is about.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Id {
    Record { kind: String, id: String },
    Pair { one: String, other: String },
    Channel { id: String },
}

impl Id {
    /// A conversation's id read back, with or without its table, or none for
    /// one this product never makes: a kind that is not a plain name, a key
    /// that is not letters and digits, two people who are one.
    pub fn parse(talk: &str) -> Option<Self> {
        let talk = talk
            .strip_prefix("talk:")
            .or_else(|| talk.strip_prefix("chat:"))
            .or_else(|| talk.strip_prefix("channel:"))
            .unwrap_or(talk);
        if let Some(id) = talk.strip_prefix("c_") {
            return plain_key(id).then(|| Id::Channel { id: id.to_string() });
        }
        if let Some(rest) = talk.strip_prefix("r_") {
            let (kind, id) = rest.rsplit_once('_')?;
            let named = !kind.is_empty()
                && kind.chars().all(|c| c.is_ascii_lowercase() || c == '_')
                && !kind.starts_with('_')
                && !kind.ends_with('_');
            return (named && plain_key(id)).then(|| Id::Record {
                kind: kind.to_string(),
                id: id.to_string(),
            });
        }
        let (one, other) = talk.strip_prefix("p_")?.split_once('_')?;
        (plain_key(one) && plain_key(other) && one < other).then(|| Id::Pair {
            one: one.to_string(),
            other: other.to_string(),
        })
    }

    pub fn family(&self) -> Family {
        match self {
            Id::Record { .. } => Family::Record,
            Id::Pair { .. } => Family::Pair,
            Id::Channel { .. } => Family::Channel,
        }
    }
}

/// Which tables a conversation lives in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Family {
    Record,
    Pair,
    Channel,
}

impl Family {
    /// The conversation's table, its messages' and its readers'.
    pub fn tables(self) -> (&'static str, &'static str, &'static str) {
        match self {
            Family::Record => ("talk", "talk_message", "talk_reader"),
            Family::Pair => ("chat", "chat_message", "chat_reader"),
            Family::Channel => ("channel", "channel_message", "channel_member"),
        }
    }

    fn of(talk: &str) -> Result<Self> {
        Id::parse(talk)
            .map(|id| id.family())
            .or_else(|| channel_key(talk).map(|_| Family::Channel))
            .ok_or_else(|| AppError::not_found("talk.not_found"))
    }
}

/// What a conversation is about.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum About {
    /// A record: its kind, its id, the screen it is shown on and what that
    /// screen calls it.
    Record {
        kind: String,
        id: String,
        screen: String,
        label: Option<String>,
    },
    /// Two people.
    Pair { one: String, other: String },
}

impl About {
    /// The conversation's id.
    pub fn talk(&self) -> String {
        match self {
            About::Record { kind, id, .. } => on_record(kind, id),
            About::Pair { one, other } => between(one, other),
        }
    }

    pub fn family(&self) -> Family {
        match self {
            About::Record { .. } => Family::Record,
            About::Pair { .. } => Family::Pair,
        }
    }
}

/// A conversation's row, as it is kept.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, SurrealValue)]
pub struct Talk {
    pub id: String,
    /// The record, as `kind:id`, for a record's conversation.
    pub about: Option<String>,
    /// The two people, for a conversation between two.
    pub one: Option<String>,
    pub other: Option<String>,
}

impl Talk {
    /// The record's kind and id, for a record's conversation.
    pub fn record(&self) -> Option<(&str, &str)> {
        self.about
            .as_deref()
            .and_then(|about| about.split_once(':'))
    }

    /// Whether this person is one of a pair's two.
    pub fn is_between(&self, person: &str) -> bool {
        self.one.as_deref() == Some(person) || self.other.as_deref() == Some(person)
    }

    /// What a notice about it is about: the record, for its screen to open
    /// on; the conversation itself, between two.
    pub fn notice_about(&self) -> &str {
        self.record().map_or(self.id.as_str(), |(_, id)| id)
    }
}

/// Who wrote a message: their account and their name, or no name once the
/// account is deleted.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, SurrealValue)]
pub struct Writer {
    pub id: String,
    pub name: Option<String>,
}

/// One message, as a person reads it.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, SurrealValue)]
#[serde(rename_all = "camelCase")]
pub struct Said {
    pub id: String,
    /// Who wrote it; none once their account was deleted ("a former
    /// colleague").
    pub by: Option<Writer>,
    /// Its words; none once taken back.
    pub text: Option<String>,
    pub taken_back: bool,
    pub at: DateTime<Utc>,
}

/// One of a person's conversations with another, as their list shows it.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, SurrealValue)]
#[serde(rename_all = "camelCase")]
pub struct Mine {
    pub id: String,
    /// The other person.
    pub other: Writer,
    /// Whether the other person may still be written to.
    pub open: bool,
    pub last: Option<String>,
    pub last_at: DateTime<Utc>,
    pub unread: bool,
}

/// What somebody typed, as it is kept: trimmed, and neither empty nor longer
/// than `LONGEST`.
pub fn words(text: &str) -> Result<String> {
    let text = text.trim();
    if text.is_empty() {
        return Err(AppError::new("talk.empty").on_field("text"));
    }
    if text.chars().count() > LONGEST {
        return Err(AppError::new("talk.too_long")
            .with("most", LONGEST)
            .on_field("text"));
    }
    Ok(text.to_string())
}

/// What a screen calls a record, as a notice says it: one line, cut short.
fn label(raw: Option<&str>) -> Option<String> {
    let line: String = raw?
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    (!line.is_empty()).then(|| line.chars().take(LONGEST_LABEL).collect())
}

/// What one message said once it was written: the message, and the people to
/// tell of it.
#[derive(Debug, Clone)]
pub struct Written {
    pub said: Said,
    pub told: Vec<String>,
}

/// A person writes in a conversation. The conversation is made by its first
/// message; the writer and everybody in `tell` take part from then on, and
/// everybody taking part but the writer is told, one notice per conversation
/// while unread (`tell_of`).
///
/// Whether the writer may write here, and whether those named may read it, is
/// the caller's to have decided: the server for a record, and for two people
/// that both have open accounts and the writer accepted the rule
/// (`may_write_to_people`).
pub async fn write(
    handle: &Handle,
    writer: &str,
    about: &About,
    text: &str,
    tell: &[String],
) -> Result<Written> {
    let text = words(text)?;
    let talk = about.talk();
    if Id::parse(&talk).is_none() {
        return Err(AppError::new("talk.not_a_conversation").with("talk", &talk));
    }
    let (record, screen, shown_as, one, other) = match about {
        About::Record {
            kind,
            id,
            screen,
            label: given,
        } => (
            Some(format!("{kind}:{id}")),
            Some(screen.clone()),
            label(given.as_deref()),
            None,
            None,
        ),
        About::Pair { one, other } => {
            let (a, b) = if one <= other {
                (one, other)
            } else {
                (other, one)
            };
            (None, None, None, Some(a.clone()), Some(b.clone()))
        }
    };
    let mut people: Vec<String> = tell.iter().filter(|p| *p != writer).cloned().collect();
    people.sort();
    people.dedup();
    let (talk_table, talk_messages, talk_readers) = about.family().tables();
    let message = crate::ids::new_id();
    let mut response = handle
        .guarded(format!(
            "LET $t = type::record('{talk_table}', $talk);
             UPSERT $t SET about = $record ?? NONE, one = $one ?? NONE, other = $other ?? NONE,
                 screen = $screen ?? screen, label = $label ?? label,
                 last_at = time::now();
             CREATE type::record('{talk_messages}', $message)
                 SET talk = $t, by = $writer, text = $text;
             UPSERT type::record('{talk_readers}', [$talk, $writer])
                 SET talk = $t, person = $writer, read_at = time::now();
             FOR $person IN $tell {{
                 UPSERT type::record('{talk_readers}', [$talk, $person])
                     SET talk = $t, person = $person;
             }};
             RETURN SELECT VALUE person FROM {talk_readers}
                 WHERE talk = $t AND person != $writer;"
        ))
        .bind("talk", &talk)
        .bind("record", record)
        .bind("one", one)
        .bind("other", other)
        .bind("screen", screen)
        .bind("label", shown_as)
        .bind("message", &message)
        .bind("writer", writer)
        .bind("text", &text)
        .bind("tell", &people)
        .run()
        .await?;
    let told: Vec<String> = response.take(5)?;
    let said = one_said(handle, about.family(), &message).await?;
    Ok(Written { said, told })
}

// A message as a person reads it: the writer's name as it is now, none once
/// their account is deleted.
const SAID: &str = "record::id(id) AS id, \
     IF by IS NONE { NONE } ELSE { { id: by, \
         name: IF type::record('app_user', by).state = 'deleted' { NONE } \
               ELSE { type::record('app_user', by).name } } } AS by, \
     text, taken_back_at IS NOT NONE AS taken_back, at";

/// One message, read back.
async fn one_said(handle: &Handle, family: Family, message: &str) -> Result<Said> {
    let (_, talk_messages, _) = family.tables();
    let mut response = handle
        .conn()
        .query(format!(
            "SELECT {SAID} FROM ONLY type::record('{talk_messages}', $message)"
        ))
        .bind(("message", message.to_string()))
        .await
        .map_err(AppError::from)?;
    let said: Option<Said> = response.take(0).map_err(AppError::from)?;
    said.ok_or_else(|| AppError::not_found("talk.no_such_message"))
}

// A conversation's row, or none before its first message.
pub async fn find(handle: &Handle, talk: &str) -> Result<Option<Talk>> {
    let (talk_table, _, _) = Family::of(talk)?.tables();
    let mut response = handle
        .conn()
        .query(format!(
            "SELECT record::id(id) AS id, about, one, other
             FROM ONLY type::record('{talk_table}', $talk)"
        ))
        .bind(("talk", talk.to_string()))
        .await
        .map_err(AppError::from)?;
    response.take(0).map_err(AppError::from)
}

// Whether this person takes part and has not read the newest message.
pub async fn unread(handle: &Handle, talk: &str, person: &str) -> Result<bool> {
    let (talk_table, _, talk_readers) = Family::of(talk)?.tables();
    let mut response = handle
        .conn()
        .query(format!(
            "LET $r = type::record('{talk_readers}', [$talk, $person]);
             RETURN $r.person IS NOT NONE
                 AND ($r.read_at IS NONE OR $r.read_at < type::record('{talk_table}', $talk).last_at);"
        ))
        .bind(("talk", talk.to_string()))
        .bind(("person", person.to_string()))
        .await
        .map_err(AppError::from)?;
    let unread: Option<bool> = response.take(1).map_err(AppError::from)?;
    Ok(unread.unwrap_or(false))
}

/// A person has read a conversation: up to now, and the notice it raised for
/// them read, its rule let go so the next message tells them again (a unique
/// index leaves out a row whose rule is empty, measured on surrealdb 3.3.0).
/// Nothing for somebody who does not take part in it.
pub async fn seen(handle: &Handle, talk: &Talk, person: &str) -> Result<()> {
    let (_, _, talk_readers) = Family::of(&talk.id)?.tables();
    handle
        .guarded(format!(
            "LET $r = type::record('{talk_readers}', [$talk, $person]);
             IF $r.person IS NOT NONE {{
                 UPDATE $r SET read_at = time::now();
                 UPDATE notification SET read_at = read_at ?? time::now(), rule = NONE
                     WHERE user = $person AND rule = $rule AND about = $about;
             }};"
        ))
        .bind("talk", &talk.id)
        .bind("person", person)
        .bind("rule", rule_for(person))
        .bind("about", talk.notice_about())
        .run()
        .await?;
    Ok(())
}

/// A writer takes back a message of theirs: its words go, and its line stays,
/// saying so. Another's, one already taken back, or one that does not exist
/// is refused the same way. Answers the conversation.
pub async fn take_back(handle: &Handle, writer: &str, message: &str) -> Result<String> {
    for family in [Family::Record, Family::Pair, Family::Channel] {
        let (_, talk_messages, _) = family.tables();
        let body = if family == Family::Channel {
            format!(
                "LET $m = type::record('{talk_messages}', $message);
                 IF $m.channel IS NOT NONE {{
                     IF $m.by != $writer OR $m.by IS NONE OR $m.taken_back_at IS NOT NONE {{
                         THROW '{{\"code\":\"talk.not_yours\"}}'
                     }};
                     UPDATE $m SET text = NONE, taken_back_at = time::now();
                 }};
                 RETURN IF $m.channel IS NONE {{ NONE }} ELSE {{ record::id($m.channel) }};"
            )
        } else {
            format!(
                "LET $m = type::record('{talk_messages}', $message);
                 IF $m.talk IS NOT NONE {{
                     IF $m.by != $writer OR $m.by IS NONE OR $m.taken_back_at IS NOT NONE {{
                         THROW '{{\"code\":\"talk.not_yours\"}}'
                     }};
                     UPDATE $m SET text = NONE, taken_back_at = time::now();
                 }};
                 RETURN IF $m.talk IS NONE {{ NONE }} ELSE {{ record::id($m.talk) }};"
            )
        };
        let mut response = handle
            .guarded(body)
            .bind("message", message)
            .bind("writer", writer)
            .run()
            .await
            // Somebody else's message is theirs: a refusal of who may, not of
            // what was typed.
            .map_err(|err| match err.code.as_str() {
                "talk.not_yours" => AppError::forbidden("talk.not_yours"),
                _ => err,
            })?;
        let talk: Option<String> = response.take(2)?;
        if let Some(talk) = talk {
            return Ok(talk);
        }
    }
    Err(AppError::forbidden("talk.not_yours"))
}

// What the night's sweep deleted.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
pub struct Forgotten {
    pub messages: usize,
    pub conversations: usize,
}

/// The night's sweep: every message older than its kind's years, and every
/// conversation left with none, its readers with it. `floor` is the longest
/// the workspace keeps a record: a record's conversation is never swept
/// sooner (A33). A notice that pointed at one stays on the bell, which keeps
/// its own.
pub async fn forget(handle: &Handle, now: DateTime<Utc>, floor: i64) -> Result<Forgotten> {
    let mut forgotten = Forgotten::default();
    for (family, years) in [
        (Family::Pair, pair_years(handle).await?),
        (Family::Record, record_years(handle, floor).await?),
    ] {
        let before = now - chrono::Months::new(u32::try_from(years * 12).unwrap_or(24));
        let (talk_table, talk_messages, talk_readers) = family.tables();
        let mut response = handle
            .guarded(format!(
                "LET $gone = DELETE {talk_messages} WHERE at_ns < time::nano(<datetime>$before) RETURN BEFORE;
                 LET $empty = SELECT VALUE id FROM {talk_table}
                     WHERE last_at < <datetime>$before
                       AND {{ LET $talk = $this.id;
                           count(SELECT VALUE id FROM {talk_messages} WHERE talk = $talk LIMIT 1) = 0 }};
                 DELETE {talk_readers} WHERE talk IN $empty;
                 DELETE {talk_table} WHERE id IN $empty;
                 RETURN [count($gone), count($empty)];"
            ))
            .bind("before", before)
            .run()
            .await?;
        let counted: Vec<usize> = response.take(4)?;
        forgotten.messages += counted.first().copied().unwrap_or(0);
        forgotten.conversations += counted.get(1).copied().unwrap_or(0);
    }
    // A channel has no end until an admin sets one. When they have, its old
    // messages go; the channel and its members stay.
    if let Some(years) = channel_years(handle).await? {
        let before = now - chrono::Months::new(u32::try_from(years * 12).unwrap_or(24));
        let mut response = handle
            .guarded(
                "LET $gone = DELETE channel_message
                     WHERE at_ns < time::nano(<datetime>$before) RETURN BEFORE;
                 RETURN count($gone);",
            )
            .bind("before", before)
            .run()
            .await?;
        let gone: Option<usize> = response.take(1)?;
        forgotten.messages += gone.unwrap_or(0);
    }
    Ok(forgotten)
}

const CHANNEL_FIELDS: &str = "record::id(id) AS id, name, topic, kind, \
     IF created_by IS NONE THEN NONE ELSE record::id(created_by) END AS created_by, \
     created_at, last_at";

/// Every channel this person may open: every team channel, and the topic
/// channels they belong to. The one moved last first. Membership, the last
/// message and the unread counts are the same read. A list that asks again
/// for each channel holds the door's allowance until the answer is written.
pub async fn channels(handle: &Handle, person: &str) -> Result<Vec<ChannelMine>> {
    let mut response = handle
        .conn()
        .query(format!(
            "SELECT {CHANNEL_FIELDS},
                 count((SELECT VALUE id FROM channel_member WHERE channel = $this.id)) AS members,
                 record::exists(type::record('channel_member', [record::id(id), $person])) AS joined,
                 {{ LET $channel = $this.id;
                    (SELECT VALUE text FROM channel_message
                         WHERE channel = $channel AND text != NONE
                         ORDER BY at_ns DESC LIMIT 1)[0]
                 }} AS last,
                 {{ LET $channel = $this.id;
                    LET $member = type::record('channel_member', [record::id($channel), $person]);
                    IF record::exists($member) THEN
                        count((SELECT VALUE id FROM channel_message
                               WHERE channel = $channel
                                 AND at_ns > (fn::at_ns($member.read_at) ?? 0)))
                    ELSE 0 END
                 }} AS unread,
                 {{ LET $channel = $this.id;
                    LET $member = type::record('channel_member', [record::id($channel), $person]);
                    IF record::exists($member) THEN
                        count((SELECT VALUE id FROM channel_message
                               WHERE channel = $channel
                                 AND at_ns > (fn::at_ns($member.read_at) ?? 0)
                                 AND type::record('app_user', $person) IN mentions))
                    ELSE 0 END
                 }} AS mentions
             FROM channel
             WHERE kind = 'team'
                OR record::exists(type::record('channel_member', [record::id(id), $person]))
             ORDER BY last_at DESC
             LIMIT 200"
        ))
        .bind(("person", person.to_string()))
        .await
        .map_err(AppError::from)?;
    let rows: Vec<ChannelListRow> = response.take(0).map_err(AppError::from)?;
    Ok(rows.into_iter().map(ChannelListRow::mine).collect())
}
#[derive(Deserialize, SurrealValue)]
struct ChannelListRow {
    id: String,
    name: String,
    topic: Option<String>,
    kind: String,
    last_at: DateTime<Utc>,
    members: i64,
    joined: bool,
    last: Option<String>,
    unread: i64,
    mentions: i64,
}

impl ChannelListRow {
    fn mine(self) -> ChannelMine {
        ChannelMine {
            id: self.id,
            name: self.name,
            topic: self.topic,
            kind: self.kind,
            members: self.members,
            joined: self.joined,
            last: self.last,
            last_at: self.last_at,
            unread: self.unread,
            mentions: self.mentions,
        }
    }
}
