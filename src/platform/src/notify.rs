//! The bell, and the rules that ring it.
//!
//! Two halves. A notification is one thing somebody should be told, written as
//! a code and its parameters so that it becomes words in the language the
//! reader uses. An alert rule is a row that says when to raise one: a query
//! that returns rows, and a code to say about each of them.
//!
//! The rules being rows is the point. The previous system had nineteen blocks
//! of SQL written into its source, so moving a threshold from thirty days to
//! forty-five meant a release, and no customer could add a rule of their own.

use std::sync::Arc;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use surrealdb::types::SurrealValue;

use crate::context::Ctx;
use crate::db::Handle;
use crate::error::{AppError, Result};
use crate::identity::Role;
use crate::schema::VERSION_TABLE;

/// How loud a notification is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Level {
    Info,
    Warning,
    Danger,
}

impl Level {
    pub fn as_str(self) -> &'static str {
        match self {
            Level::Info => "info",
            Level::Warning => "warning",
            Level::Danger => "danger",
        }
    }
}

impl std::str::FromStr for Level {
    type Err = AppError;

    fn from_str(raw: &str) -> Result<Self> {
        match raw {
            "info" => Ok(Level::Info),
            "warning" => Ok(Level::Warning),
            "danger" => Ok(Level::Danger),
            other => Err(AppError::new("notify.unknown_level").with("level", other)),
        }
    }
}

/// Who a notification is for.
#[derive(Debug, Clone)]
pub enum To {
    /// One person, by id.
    Person(String),
    /// Everybody holding a role.
    Role(Role),
}

#[derive(Debug, Clone, Serialize, Deserialize, SurrealValue)]
#[serde(rename_all = "camelCase")]
pub struct Notification {
    pub id: String,
    pub user: Option<String>,
    pub role: Option<String>,
    pub code: String,
    pub params: Option<serde_json::Value>,
    pub level: String,
    pub link: Option<String>,
    pub rule: Option<String>,
    pub about: Option<String>,
    /// The account whose act it reports, when a person's act raised it rather
    /// than a rule the clock runs (spec 075).
    pub sender: Option<String>,
    pub created_at: DateTime<Utc>,
    pub read_at: Option<DateTime<Utc>>,
}

const FIELDS: &str = "record::id(id) AS id, user, role, code, params, level, link, rule, about, \
                      sender, created_at, read_at";

/// What to tell somebody.
#[derive(Debug, Clone)]
pub struct Message<'a> {
    pub to: To,
    pub code: &'a str,
    pub params: Option<serde_json::Value>,
    pub level: Level,
    /// A screen name, so the bell can take somebody somewhere.
    pub link: Option<String>,
    /// The rule that raised it, and the thing it is about. Together they make
    /// the same alert about the same thing arrive once rather than every time
    /// the rules are run.
    pub rule: Option<String>,
    pub about: Option<String>,
    /// Who did what it says, by account: a person's act, listed in their
    /// Messages as well as on the bell (spec 075).
    pub sender: Option<String>,
}

impl<'a> Message<'a> {
    pub fn to(to: To, code: &'a str) -> Self {
        Self {
            to,
            code,
            params: None,
            level: Level::Info,
            link: None,
            rule: None,
            about: None,
            sender: None,
        }
    }

    pub fn at(mut self, level: Level) -> Self {
        self.level = level;
        self
    }

    pub fn with(mut self, params: serde_json::Value) -> Self {
        self.params = Some(params);
        self
    }

    pub fn pointing_at(mut self, screen: impl Into<String>) -> Self {
        self.link = Some(screen.into());
        self
    }

    pub fn sent_by(mut self, account: impl Into<String>) -> Self {
        self.sender = Some(account.into());
        self
    }

    /// What it is about, once: the same rule said about the same thing again
    /// raises nothing (the unique index on both).
    pub fn once_about(mut self, rule: impl Into<String>, about: impl Into<String>) -> Self {
        self.rule = Some(rule.into());
        self.about = Some(about.into());
        self
    }
}

/// Raise one notification. Returns nothing when the same rule has already said
/// the same thing about the same record, which is what keeps a bell useful.
pub async fn raise(handle: &Handle, message: Message<'_>) -> Result<Option<Notification>> {
    let (user, role) = match &message.to {
        To::Person(id) => (Some(id.clone()), None),
        To::Role(role) => (None, Some(role.as_str().to_string())),
    };

    let response = handle
        .conn()
        .query(format!(
            "CREATE type::record('notification', $id) SET
                 user = $user, role = $role, code = $code, params = $params,
                 level = $level, link = $link, rule = $rule, about = $about,
                 sender = $sender
             RETURN {FIELDS}"
        ))
        .bind(("id", crate::ids::new_id()))
        .bind(("user", user))
        .bind(("role", role))
        .bind(("code", message.code.to_string()))
        .bind(("params", message.params))
        .bind(("level", message.level.as_str().to_string()))
        .bind(("link", message.link))
        .bind(("rule", message.rule))
        .bind(("about", message.about))
        .bind(("sender", message.sender))
        .await;

    // A unique index refuses at execution, not at read time, so the refusal
    // can arrive at either edge: when the statement is sent, or when its result
    // is taken. Both are the same fact, and both mean the same thing here.
    let taken: Result<Option<Notification>> = match response {
        Ok(mut response) => response.take(0).map_err(AppError::from),
        Err(err) => Err(AppError::from(err)),
    };
    match taken {
        Ok(Some(notice)) => {
            // A browser that asked to be told is told once, here, because this
            // is the one place a notice is born. No subscription means no call
            // (spec 178, B47). A push that fails does not unwrite the bell.
            // The network is asked only when a browser is subscribed. Asking
            // before that would claim this process's egress and stop a test
            // that still has to stand one in (spec 178, B47).
            if let Err(err) = crate::web_push::deliver(handle, &notice).await {
                tracing::warn!(code = %err.code, "a notice was not pushed");
            }
            Ok(Some(notice))
        }
        Ok(None) => Ok(None),
        // The index on (rule, about) refused it: this alert has already been
        // raised about this thing, and nobody needs a bell that repeats itself.
        Err(err) if err.code == "db.duplicate" => Ok(None),
        Err(err) => Err(err),
    }
}

/// What one person has not read yet: theirs, and their role's.
/// A page of what this person has not read yet, newest first.
pub async fn unread_page(
    handle: &Handle,
    user_id: &str,
    role: Role,
    page: &crate::page::Page,
) -> Result<crate::page::Listing<Notification>> {
    let roles: Vec<serde_json::Value> = role
        .covers()
        .into_iter()
        .map(|role| serde_json::Value::String(role.to_string()))
        .collect();
    crate::page::read(
        handle,
        crate::page::Source {
            table: "notification",
            fields: FIELDS,
            order_by: "id",
            sort_key: crate::page::SortKey::Id,
            newest_first: true,
            filter: &["read_at IS NONE AND (user = $user OR role IN $roles)"],
        },
        page,
        vec![
            ("user", serde_json::Value::String(user_id.to_string())),
            ("roles", serde_json::Value::Array(roles)),
        ],
        |notice: &Notification| crate::page::Cursor::by_id(notice.id.clone()),
    )
    .await
}

/// A page of everything this person has been told, read or not, newest first
/// (spec 008): the notifications page, where the bell keeps only what is new.
pub async fn all_page(
    handle: &Handle,
    user_id: &str,
    role: Role,
    page: &crate::page::Page,
) -> Result<crate::page::Listing<Notification>> {
    crate::page::read(
        handle,
        crate::page::Source {
            table: "notification",
            fields: FIELDS,
            order_by: "id",
            sort_key: crate::page::SortKey::Id,
            newest_first: true,
            filter: &["user = $user OR role IN $roles"],
        },
        page,
        vec![
            ("user", serde_json::Value::String(user_id.to_string())),
            ("roles", roles_of(role)),
        ],
        |notice: &Notification| crate::page::Cursor::by_id(notice.id.clone()),
    )
    .await
}

/// One line of a person's Messages (spec 075): a notice another person's act
/// raised for them alone, with that person's name as it is now.
#[derive(Debug, Clone, Serialize, Deserialize, SurrealValue)]
#[serde(rename_all = "camelCase")]
pub struct Sent {
    pub id: String,
    pub code: String,
    pub params: Option<serde_json::Value>,
    pub level: String,
    pub link: Option<String>,
    /// Who sent it, as one thing: an agent shown answers masked sees neither
    /// the account nor the name (A28), by the one personal name `sender`.
    pub sender: SentBy,
    pub created_at: DateTime<Utc>,
    pub read_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Serialize, Deserialize, SurrealValue)]
pub struct SentBy {
    pub id: String,
    pub name: Option<String>,
}

/// A page of what other people sent this person, newest first: their own
/// notices that carry a sender, never a role's, never a rule's (spec 075).
/// The same rows the bell shows, so one opened in either is read in both.
pub async fn messages_page(
    handle: &Handle,
    user_id: &str,
    page: &crate::page::Page,
) -> Result<crate::page::Listing<Sent>> {
    crate::page::read(
        handle,
        crate::page::Source {
            table: "notification",
            fields: "record::id(id) AS id, code, params, level, link, \
                     { id: sender, name: type::record('app_user', sender).name } AS sender, \
                     created_at, read_at",
            order_by: "id",
            sort_key: crate::page::SortKey::Id,
            newest_first: true,
            // A message from one person to another is its conversation's
            // line in the Messages tab (spec 077), not a second line beside it.
            filter: &["user = $user AND sender IS NOT NONE \
                       AND (link IS NONE OR !string::starts_with(link, 'chat:'))"],
        },
        page,
        vec![("user", serde_json::Value::String(user_id.to_string()))],
        |sent: &Sent| crate::page::Cursor::by_id(sent.id.clone()),
    )
    .await
}

/// Mark everything this person has not read yet as read, and say how many
/// that was (rule 170). Pressed again it finds nothing unread, marks nothing
/// and changes nothing: a read notice keeps the moment it was first read.
///
/// A notice to a role is one row everybody holding the role reads, so two of
/// them marking at the same moment write the same row, and one is refused by
/// the store; it runs again and finds that notice read (`just rehearse
/// crowd`: eight of the staff at once, refused on every run before). So do
/// `open` and `mark_read`.
pub async fn mark_all_read(handle: &Handle, user_id: &str, role: Role) -> Result<usize> {
    let mut response = handle
        .guarded(
            "UPDATE notification SET read_at = time::now()
             WHERE read_at IS NONE AND (user = $user OR role IN $roles)
             RETURN VALUE record::id(id)",
        )
        .bind("user", user_id)
        .bind("roles", roles_of(role))
        .run()
        .await?;
    let marked: Vec<serde_json::Value> = response.take(0)?;
    Ok(marked.len())
}

/// Open one: marked read if it was not, and handed back whole, so whoever
/// opened it can be taken where it points. Another person's is not found,
/// exactly as `mark_read` answers.
pub async fn open(handle: &Handle, id: &str, user_id: &str, role: Role) -> Result<Notification> {
    let mut response = handle
        .guarded(format!(
            "UPDATE type::record('notification', $id) SET read_at = read_at ?? time::now()
             WHERE user = $user OR role IN $roles
             RETURN {FIELDS}"
        ))
        .bind("id", id)
        .bind("user", user_id)
        .bind("roles", roles_of(role))
        .run()
        .await?;
    let opened: Vec<Notification> = response.take(0)?;
    opened
        .into_iter()
        .next()
        .ok_or_else(|| AppError::not_found("notify.not_found").with("id", id))
}

/// The roles whose notices this person reads: their own and those below it,
/// because an owner can act on what a manager is told.
fn roles_of(role: Role) -> serde_json::Value {
    serde_json::Value::Array(
        role.covers()
            .into_iter()
            .map(|role| serde_json::Value::String(role.to_string()))
            .collect(),
    )
}

pub async fn unread(handle: &Handle, user_id: &str, role: Role) -> Result<Vec<Notification>> {
    let mut response = handle
        .conn()
        .query(format!(
            "SELECT {FIELDS} FROM notification
             WHERE read_at IS NONE AND (user = $user OR role IN $roles)
             ORDER BY created_at DESC LIMIT 100"
        ))
        .bind(("user", user_id.to_string()))
        // Not an exact match: an owner is told what a manager is told, because
        // an owner can act on it. A staff member is told only what is theirs.
        .bind((
            "roles",
            role.covers()
                .into_iter()
                .map(str::to_string)
                .collect::<Vec<String>>(),
        ))
        .await
        .map_err(AppError::from)?;
    response.take(0).map_err(AppError::from)
}

/// Mark one as read, if it is this person's to read.
///
/// A notification for somebody else, or for a role this person does not stand
/// for, is left alone and the answer is the same as for one that does not
/// exist: nobody learns what somebody else was told by trying ids.
pub async fn mark_read(handle: &Handle, id: &str, user_id: &str, role: Role) -> Result<()> {
    let mut response = handle
        .guarded(
            "UPDATE type::record('notification', $id) SET read_at = time::now()
             WHERE user = $user OR role IN $roles
             RETURN record::id(id) AS id",
        )
        .bind("id", id)
        .bind("user", user_id)
        .bind("roles", roles_of(role))
        .run()
        .await?;
    let marked: Vec<serde_json::Value> = response.take(0)?;
    if marked.is_empty() {
        return Err(AppError::not_found("notify.not_found").with("id", id));
    }
    Ok(())
}

/// One connection's bell. The map's key is that connection's address
/// (`Handle::connection_id`). The address is only unique while the `Arc` it
/// points at lives, so the handle is kept here until the bell is removed.
/// Without it, a finished test drops the connection, the allocator reuses the
/// address for another database, and a new listener joins a query that is not
/// on the database it just opened: `INFO FOR TABLE` then counts no live query.
struct Bell {
    told: Arc<tokio::sync::broadcast::Sender<serde_json::Value>>,
    connection: Handle,
}

/// The bells of this process: per connection to a workspace's database, the
/// channel its one live query on notifications is told into (below).
type Bells = std::collections::HashMap<usize, Bell>;
static BELLS: std::sync::LazyLock<std::sync::Mutex<Bells>> =
    std::sync::LazyLock::new(|| std::sync::Mutex::new(Bells::new()));

fn bells() -> std::sync::MutexGuard<'static, Bells> {
    // Every change to the map is one insert or one remove: a panic while it
    // was held left nothing half-written.
    BELLS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// How many notifications one listener may fall behind before it skips some.
/// A tab that skipped is not wrong for long: the client asks for what is
/// unread whenever the stream opens and whenever the bell is opened.
const BEHIND: usize = 256;

/// A stream of notifications as they are written, for a client that should be
/// told rather than left asking.
///
/// The rows arrive as the database has them, which is not quite the shape the
/// wire uses: a record link is a link, not a string. They are turned into plain
/// data here, and filtered to the person watching, so nothing about anybody
/// else's bell reaches them.
///
/// **One live query per server, however many listen** (spec 032's lesson).
/// A query per listener made every notification as many messages on the
/// connection all of the workspace's requests share, and a burst of them was
/// more than SurrealDB would queue for it: in `just rehearse table` it closed
/// that connection ("a WebSocket whose client stopped reading its
/// notifications", surrealdb 3.3.0) and other people's writes failed with
/// "Connection reset". So the first listener opens the query, a task drains it
/// as it speaks into a channel every listener reads, and when nobody is left
/// the task ends it. A listener that falls `BEHIND` skips what it missed
/// rather than holding anybody up.
///
/// The handle is taken by value because the stream has to outlive whoever
/// opened it.
pub async fn watch(
    handle: Handle,
    user_id: &str,
    role: Role,
) -> Result<impl futures::Stream<Item = serde_json::Value> + Send + use<>> {
    use futures::StreamExt;

    let key = handle.connection_id();
    let heard = match listening_to(key) {
        Some(heard) => heard,
        None => {
            let _turn = RINGING.lock().await;
            match listening_to(key) {
                Some(heard) => heard,
                None => ring_again_on_conflict(handle, key).await?,
            }
        }
    };

    let user = user_id.to_string();
    let roles: Vec<String> = role.covers().into_iter().map(str::to_string).collect();
    let told = futures::stream::unfold(heard, |mut heard| async move {
        loop {
            match heard.recv().await {
                Ok(value) => return Some((value, heard)),
                Err(tokio::sync::broadcast::error::RecvError::Lagged(skipped)) => {
                    tracing::debug!(skipped, "a listener fell behind and skipped some");
                }
                Err(tokio::sync::broadcast::error::RecvError::Closed) => return None,
            }
        }
    });
    Ok(told.filter(move |value| {
        let mine = value.get("user").and_then(|v| v.as_str()) == Some(user.as_str());
        let ours = value
            .get("role")
            .and_then(|v| v.as_str())
            .is_some_and(|role| roles.iter().any(|mine| mine == role));
        std::future::ready(mine || ours)
    }))
}

/// Listeners already on this connection's bell, joined.
fn listening_to(key: usize) -> Option<tokio::sync::broadcast::Receiver<serde_json::Value>> {
    bells().get(&key).map(|bell| bell.told.subscribe())
}

/// The bell's openings, one at a time in this process: listeners arriving
/// together would each open a query of their own, as thirty followers of one
/// table did (`follow::OPENING`). The first opens; the others wait and join.
static RINGING: std::sync::LazyLock<tokio::sync::Mutex<()>> =
    std::sync::LazyLock::new(|| tokio::sync::Mutex::new(()));

/// The bell's query opened, and opened again when another server registered
/// its own at the same moment and the catalogue answered with a conflict.
async fn ring_again_on_conflict(
    handle: Handle,
    key: usize,
) -> Result<tokio::sync::broadcast::Receiver<serde_json::Value>> {
    crate::db::again_on_conflict(|| ring(handle.clone(), key)).await
}

/// The first listener on a connection: the live query, in a session of its
/// own, and the task that drains it for as long as anybody listens.
///
/// A session of its own because handles share one, and a live query opened on
/// the shared session would outlive the people listening: the driver's own
/// clean-up when a stream is dropped runs in yet another session, which does
/// not own the query, so every closed bell left a query behind that the
/// database went on answering for ever.
async fn ring(
    handle: Handle,
    key: usize,
) -> Result<tokio::sync::broadcast::Receiver<serde_json::Value>> {
    use futures::StreamExt;

    // The query keeps the workspace from being idle for as long as it runs.
    let busy = handle.stay();
    let session = handle.own_session().await?;
    let mut response = session
        .conn()
        .query("LIVE SELECT * FROM notification")
        .await
        .map_err(AppError::from)?;
    let id: Option<surrealdb::types::Value> = response.take(0).map_err(AppError::from)?;
    let mut stream = response
        .stream::<surrealdb::types::Value>(0)
        .map_err(AppError::from)?;
    let mut listening = Listening {
        session,
        id: Some(id.ok_or_else(|| AppError::internal("notify.not_listening"))?),
    };

    let (told, heard) = tokio::sync::broadcast::channel(BEHIND);
    let told = Arc::new(told);
    // The lock ends before anything is awaited. A guard held across the
    // await makes the stream's future unsendable, and the door then refuses
    // the handler.
    let joined = {
        let mut all = bells();
        if let Some(theirs) = all.get(&key) {
            // Somebody else rang this bell while the query was being opened.
            Some(theirs.told.subscribe())
        } else {
            all.insert(
                key,
                Bell {
                    told: told.clone(),
                    connection: handle,
                },
            );
            None
        }
    };
    if let Some(joined) = joined {
        drop(busy);
        release(std::slice::from_mut(&mut listening), &mut stream).await;
        return Ok(joined);
    }
    tokio::spawn(async move {
        // Held by the task and dropped with it: the query ends when the last
        // listener is gone or the database ends it. The guard is the same
        // lifetime. `closed` is that moment, the same way a followed record
        // ends (`follow.rs`), rather than a look once a second during which
        // the connection's address can already have been given to another
        // database.
        let _busy = busy;
        loop {
            tokio::select! {
                () = told.closed() => {
                    // Nobody left, unless somebody came while the lock was
                    // free: they are kept, and so is the query.
                    let gone = {
                        let mut all = bells();
                        if told.receiver_count() == 0 {
                            // The connection is dropped with the entry, while
                            // the lock is held, so its address cannot be
                            // handed out until the key is gone.
                            if let Some(bell) = all.remove(&key) {
                                drop(bell.connection);
                            }
                            true
                        } else {
                            false
                        }
                    };
                    if gone {
                        release(std::slice::from_mut(&mut listening), &mut stream).await;
                        return;
                    }
                }
                next = stream.next() => match next {
                    // Only new ones. An update is somebody marking theirs
                    // read, which is not news to anybody.
                    Some(Ok(arrived)) if arrived.action == surrealdb::types::Action::Create => {
                        // Nobody listening this instant is not an error.
                        let _ = told.send(arrived.data.into_json_value());
                    }
                    Some(_) => {}
                    None => {
                        if let Some(bell) = bells().remove(&key) {
                            drop(bell.connection);
                        }
                        release(std::slice::from_mut(&mut listening), &mut stream).await;
                        return;
                    }
                },
            }
        }
    });
    Ok(heard)
}

/// One person listening: the session their query lives in, and the query.
/// Following a record (`follow.rs`) holds one of these per query too.
pub(crate) struct Listening {
    pub(crate) session: Handle,
    /// Taken when the query is ended, so dropping the listener does not kill
    /// it a second time.
    pub(crate) id: Option<surrealdb::types::Value>,
}

impl Listening {
    /// End the query on the session that opened it.
    ///
    /// Measured on surrealdb 3.3.4: `response.stream` keeps a fresh session
    /// that never signed in, and dropping the stream makes the driver kill
    /// the query from that session. With authentication on, the kill is
    /// refused and logged (`Anonymous access not allowed`). Killing here,
    /// while this session is still signed in, is what actually ends it.
    pub(crate) async fn end(&mut self) {
        let Some(id) = self.id.take() else {
            return;
        };
        let ended = self
            .session
            .conn()
            .query("KILL $id")
            .bind(("id", id))
            .await
            .and_then(|response| response.check());
        if let Err(err) = ended {
            let text = err.to_string();
            // Already gone: the database closed it, or this is the second ask.
            if text.contains("KillStatement") || text.contains("not found") {
                return;
            }
            tracing::warn!(
                kind = err.kind_str(),
                code = %crate::error::map_database_error(&err).code,
                "a live query outlived its listener"
            );
        }
    }
}

/// End every query, then read each stream through to its end.
///
/// The `Killed` notification is what tells the driver the query is already
/// gone, so dropping the stream afterwards does not ask again from a session
/// that never signed in. Without the read, that second kill is the warning
/// the company console logged every few seconds (2026-10-23).
pub(crate) async fn release<S>(listening: &mut [Listening], changes: &mut S)
where
    S: futures::Stream + Unpin,
{
    for one in listening.iter_mut() {
        one.end().await;
    }
    let drain = async {
        use futures::StreamExt;
        while changes.next().await.is_some() {}
    };
    // A stream that never says it ended must not hold the task. Dropping it
    // then may still warn; two seconds is longer than the kill takes.
    let _ = tokio::time::timeout(std::time::Duration::from_secs(2), drain).await;
}

impl Drop for Listening {
    fn drop(&mut self) {
        // The ordinary end is `release`, which kills and then reads the
        // stream. This is the path that never got there: the task was
        // dropped mid-wait. The session that opened the query is still this
        // one, and it is still signed in.
        let Some(id) = self.id.take() else {
            return;
        };
        let session = self.session.clone();
        let Ok(runtime) = tokio::runtime::Handle::try_current() else {
            return;
        };
        runtime.spawn(async move {
            let ended = session
                .conn()
                .query("KILL $id")
                .bind(("id", id))
                .await
                .and_then(|response| response.check());
            if let Err(err) = ended {
                let text = err.to_string();
                if text.contains("KillStatement") || text.contains("not found") {
                    return;
                }
                tracing::warn!(
                    kind = err.kind_str(),
                    code = %crate::error::map_database_error(&err).code,
                    "a live query outlived its listener"
                );
            }
        });
    }
}

// ─────────────────────────── the rules ───────────────────────────

#[derive(Debug, Clone, Serialize, Deserialize, SurrealValue)]
#[serde(rename_all = "camelCase")]
pub struct Rule {
    pub key: String,
    pub name: String,
    pub query: String,
    pub code: String,
    pub level: String,
    pub role: Option<String>,
    pub link: Option<String>,
    pub enabled: bool,
    /// The person who wrote it. None is a workspace rule: the reader is given
    /// every company. A person is named, and the reader carries only the
    /// companies that person belongs to (spec 189).
    #[serde(default)]
    pub author: Option<String>,
}

const RULE_FIELDS: &str = "key, name, query, code, level, role, link, enabled, author";

/// What somebody writes when they want to be told about something.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NewRule {
    pub key: String,
    pub name: String,
    /// A read that returns rows. Each row becomes one notification, and its
    /// fields become the parameters of the message. An `id` field in the row
    /// is what makes the alert about that record rather than about the world,
    /// and a `to` field, an account's id, sends it to that one person instead
    /// of the rule's role.
    pub query: String,
    pub code: String,
    #[serde(default)]
    pub level: Option<Level>,
    #[serde(default)]
    pub role: Option<Role>,
    #[serde(default)]
    pub link: Option<String>,
}

/// Write a workspace rule, or change the one with this key.
///
/// No author: the alert reader is given every company when this runs. A
/// module ships its sweep this way. A person writes through [`put_owned_rule`].
pub async fn put_rule(handle: &Handle, input: NewRule) -> Result<Rule> {
    write_rule(handle, input, None).await
}

/// Write a rule that belongs to `author` (spec 189).
///
/// The alert reader carries that person's companies and no others, so a
/// question that would count another company's invoices counts none of them.
pub async fn put_owned_rule(handle: &Handle, input: NewRule, author: &str) -> Result<Rule> {
    write_rule(handle, input, Some(author)).await
}

/// The owner and a manager may write a rule that sees every company. A
/// manager is the group manager: the role that stands over the whole
/// workspace. The door's permission is still the owner's alone.
pub fn workspace_rule_allowed(role: crate::identity::Role) -> bool {
    matches!(
        role,
        crate::identity::Role::Owner | crate::identity::Role::Manager
    )
}

/// Write a rule, or change the one with this key. `author` none clears the
/// person, which is what makes a rewrite a workspace rule.
async fn write_rule(handle: &Handle, input: NewRule, author: Option<&str>) -> Result<Rule> {
    // One question, and nothing that writes or leaves the database. The schema
    // refuses a semicolon too, but the scanner is what refuses a sub-query that
    // deletes, and it answers with a code a person can act on.
    crate::surql::single_read(&input.query)?;
    crate::surql::reaches_no_secret(&input.query)?;
    let mut response = handle
        .conn()
        .query(format!(
            "UPSERT type::record('alert_rule', $key) SET
                 key = $key, name = $name, query = $query, code = $code,
                 level = $level, role = $role, link = $link, author = $author,
                 enabled = true
             RETURN {RULE_FIELDS}"
        ))
        .bind(("key", input.key.clone()))
        .bind(("name", input.name))
        .bind(("query", input.query))
        .bind(("code", input.code))
        .bind((
            "level",
            input.level.unwrap_or(Level::Warning).as_str().to_string(),
        ))
        .bind(("role", input.role.map(|role| role.as_str().to_string())))
        .bind(("link", input.link))
        .bind(("author", author.map(str::to_string)))
        .await
        .map_err(AppError::from)?;
    let row: Option<Rule> = response.take(0).map_err(AppError::from)?;
    row.ok_or_else(|| AppError::internal("notify.rule_not_written"))
}

/// A module's rule, declared: written when the workspace does not have it,
/// and left exactly as it is when it does — so a module can add a rule to
/// workspaces made before it, on every boot, without turning back on a rule
/// somebody turned off or undoing their change to it. Answers whether it
/// wrote one.
pub async fn ensure_rule(handle: &Handle, input: NewRule) -> Result<bool> {
    let mut response = handle
        .conn()
        .query("SELECT VALUE key FROM type::record('alert_rule', $key)")
        .bind(("key", input.key.clone()))
        .await
        .map_err(AppError::from)?;
    let found: Option<String> = response.take(0).map_err(AppError::from)?;
    if found.is_some() {
        return Ok(false);
    }
    put_rule(handle, input).await?;
    Ok(true)
}

/// A page of the rules, by key.
pub async fn rules_page(
    handle: &Handle,
    page: &crate::page::Page,
) -> Result<crate::page::Listing<Rule>> {
    crate::page::read(
        handle,
        crate::page::Source {
            table: "alert_rule",
            fields: RULE_FIELDS,
            order_by: "key",
            sort_key: crate::page::SortKey::Key,
            newest_first: false,
            filter: &[],
        },
        page,
        vec![],
        |rule: &Rule| crate::page::Cursor::by_id(rule.key.clone()),
    )
    .await
}

pub async fn rules(handle: &Handle) -> Result<Vec<Rule>> {
    let mut response = handle
        .conn()
        .query(format!(
            "SELECT {RULE_FIELDS} FROM alert_rule ORDER BY key ASC"
        ))
        .await
        .map_err(AppError::from)?;
    response.take(0).map_err(AppError::from)
}

pub async fn set_rule_enabled(handle: &Handle, key: &str, enabled: bool) -> Result<()> {
    handle
        .conn()
        .query("UPDATE type::record('alert_rule', $key) SET enabled = $enabled")
        .bind(("key", key.to_string()))
        .bind(("enabled", enabled))
        .await
        .and_then(|response| response.check())
        .map_err(AppError::from)?;
    Ok(())
}

/// What one run of the rules found.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Raised {
    pub rules: usize,
    pub raised: usize,
    pub already_known: usize,
    pub broken: usize,
    /// Rules a module shipped into a workspace that may not use that module.
    /// Counted rather than silently passed over, so the pass says why it did
    /// less than the table would suggest.
    pub skipped: usize,
}

/// The modules this database carries, which is every module in the build: a
/// module's schema is applied at boot whether the workspace was granted it or
/// not (`apps/server/src/modules.rs`), and each one leaves a row saying which
/// version it applied.
///
/// Asked so that "did a module ship this rule?" is a fact about the build and
/// not a guess about a key with a dot in it. A workspace writes its own rules
/// through `alerts.put_rule` and may call one anything — `overdue`,
/// `daily.check` — and none of those may stop running because their first word
/// is not a module somebody bought.
async fn modules_of_this_build(handle: &Handle) -> Result<std::collections::BTreeSet<String>> {
    let mut response = handle
        .conn()
        .query(format!("SELECT VALUE module FROM {VERSION_TABLE}"))
        .await
        .map_err(AppError::from)?;
    let names: Vec<String> = response.take(0).map_err(AppError::from)?;
    Ok(names.into_iter().collect())
}

/// Run every rule and raise what they find.
///
/// This is the whole alert engine. It is a job like any other, so it is
/// audited, it holds a lock, and it runs in the tenant's own time. The
/// scanner stays on: a query is looked at again here, and only then sent.
pub async fn evaluate(ctx: &Ctx) -> Result<Raised> {
    run_rules(ctx, true).await
}

/// Run the rules. `scan` is on for every pass the product runs. A test turns
/// it off after writing a hostile query straight into `alert_rule`, so the
/// empty answer is the table's permission and not the scanner's refusal.
///
/// The rules themselves are read on the workspace handle, and so is `raise`.
/// Only the rule's `SELECT` uses the alert reader (spec 177): `notification`
/// is closed to that reader, and a bell written as the reader would not land.
async fn run_rules(ctx: &Ctx, scan: bool) -> Result<Raised> {
    let mut found = Raised::default();
    // Read at most once a pass, and only when a rule's key names something the
    // workspace may not use. Where every module is granted — every workspace,
    // most days — no extra question is asked at all.
    let mut of_this_build: Option<std::collections::BTreeSet<String>> = None;
    // Opened on the first query of the pass and kept: one alert session per
    // workspace, the one the pool already holds.
    let mut reader: Option<Handle> = None;
    for rule in rules(ctx.handle()).await? {
        if !rule.enabled {
            continue;
        }

        // A rule a module shipped runs only where that module was granted, the
        // way its hooks (`Registry::may_run`), its subscribers (`event::drain`)
        // and its jobs already do. Nothing bridged the two here: a trial that
        // lapsed on its own, or a module an operator revoked, left its rules
        // running on the scheduler's five-minute pass for ever — querying its
        // tables, and ringing a bell at every manager that points at a screen
        // the door then refuses. The only way to stop it was an owner finding
        // and switching off each rule by hand.
        //
        // The key's first word is the module, the way it is everywhere else
        // (`entitlement::module_of`) — but only when this build has a module of
        // that name. A workspace's own rule is nobody's module and goes on
        // running.
        if !ctx.may_use(&rule.key) {
            if of_this_build.is_none() {
                of_this_build = Some(modules_of_this_build(ctx.handle()).await?);
            }
            let module = crate::entitlement::module_of(&rule.key);
            if of_this_build.as_ref().is_some_and(|of| of.contains(module)) {
                tracing::debug!(
                    rule = rule.key,
                    module,
                    tenant = ctx.tenant().as_str(),
                    "a rule of a module this workspace does not have was not run"
                );
                found.skipped += 1;
                continue;
            }
        }
        found.rules += 1;

        // The query comes from a row a person wrote, so it is looked at again
        // here rather than trusted because it was looked at when it was saved:
        // a row can predate the check, or be written by somebody with the
        // database in front of them. A rule that is not one plain question is
        // counted broken and never sent to the driver, because a batch keeps
        // running after its first statement and `USE` walks out of the
        // workspace's database. A test that has already put a hostile query
        // in the table skips this on purpose; the reader is still who runs it.
        if scan
            && let Err(err) = crate::surql::single_read(&rule.query)
                .and_then(|()| crate::surql::reaches_no_secret(&rule.query))
        {
            tracing::error!(
                rule = rule.key,
                code = err.code,
                "an alert rule is not a single read; it was not run"
            );
            found.broken += 1;
            continue;
        }
        // Cut off by the database itself if it runs too long. Still one
        // SELECT, and this is the only statement that runs as the reader.
        let asked = bounded(&rule.query);
        if reader.is_none() {
            reader = Some(ctx.db().alert(ctx.tenant()).await?);
        }
        // The reader's record carries the companies this rule may see (spec
        // 189). Measured on surrealdb 3.3.5: `$auth.companies` re-reads the
        // stored row, so this write is what the next query's permission sees.
        // A person's rule gets that person's companies. A workspace rule, one
        // a module shipped and nobody owns, gets every company: the overdue
        // sweep is about the whole workspace.
        let companies = match rule.author.as_deref() {
            Some(author) => crate::identity::companies_of(ctx.handle(), author).await?,
            None => crate::identity::companies(ctx.handle()).await?,
        };
        carry_companies(ctx.handle(), &companies).await?;
        let asking = reader.as_ref().expect("the reader was just opened");
        // `$today` is the workspace's day, so a rule asks "past its date" the
        // way every rule here does — against a day, not the database's clock,
        // which knows neither the workspace's timezone nor a test's.
        let rows: std::result::Result<Vec<serde_json::Value>, _> = match asking
            .conn()
            .query(asked)
            .bind(("today", ctx.today().to_string()))
            .await
        {
            Ok(mut response) => response.take(0),
            Err(err) => {
                tracing::error!(
                    rule = rule.key,
                    kind = err.kind_str(),
                    code = %crate::error::map_database_error(&err).code,
                    "an alert rule could not be run"
                );
                found.broken += 1;
                continue;
            }
        };
        let rows = match rows {
            Ok(rows) => rows,
            Err(err) => {
                tracing::error!(rule = rule.key, error = %err, "an alert rule answered oddly");
                found.broken += 1;
                continue;
            }
        };

        let level = rule.level.parse().unwrap_or(Level::Warning);
        let to = match rule.role.as_deref().map(str::parse::<Role>) {
            Some(Ok(role)) => To::Role(role),
            // No role, or one nobody recognises: the people who can act on
            // anything at all.
            _ => To::Role(Role::Manager),
        };

        for row in rows {
            // What the alert is about: the record, when the row names one, and
            // otherwise what the row says. Never nothing, because the index
            // that raises an alert once does not hold for an empty `about`,
            // and a rule counting overdue samples rang the bell every five
            // minutes, for ever, with the same count.
            let about = row
                .get("id")
                .and_then(|value| value.as_str())
                .map(str::to_string)
                .unwrap_or_else(|| {
                    let said = crate::audit::canonical(Some(&row));
                    format!("row:{}", hex::encode(Sha256::digest(said.as_bytes())))
                });
            // A row may name the one person it is for — an account's id in
            // `to` — and then it is theirs rather than the rule's role's: a
            // test given to somebody reminds that somebody.
            let to = row
                .get("to")
                .and_then(|value| value.as_str())
                .filter(|person| !person.is_empty())
                .map_or_else(|| to.clone(), |person| To::Person(person.to_string()));
            let message = Message {
                to,
                code: &rule.code,
                params: Some(row.clone()),
                level,
                link: rule.link.clone(),
                rule: Some(rule.key.clone()),
                about: Some(about),
                sender: None,
            };
            match raise(ctx.handle(), message).await? {
                Some(_) => found.raised += 1,
                None => found.already_known += 1,
            }
        }
    }
    tracing::info!(
        rules = found.rules,
        raised = found.raised,
        skipped = found.skipped,
        "the alert rules were run"
    );
    Ok(found)
}

/// Put `companies` on the alert reader's record (spec 189).
///
/// The same shape as a person's `company_actor`: record links, which the
/// table rule compares with `IN $auth.companies`. An empty list is a real
/// write, and the next query then matches nothing.
async fn carry_companies(handle: &Handle, companies: &[String]) -> Result<()> {
    // A database with no sign-in has no alert reader: the sweep runs as the
    // server, which bypasses table permissions, and this write would name a
    // table that was never defined. Nothing to carry.
    let written = handle
        .conn()
        .query(
            "UPDATE type::record('alert_reader', 'reader') SET
                 companies = array::map($companies, |$company| type::record('company', $company))",
        )
        .bind(("companies", companies.to_vec()))
        .await
        .and_then(|response| response.check());
    match written {
        Ok(_) => Ok(()),
        Err(err)
            if err
                .to_string()
                .to_ascii_lowercase()
                .contains("does not exist") =>
        {
            Ok(())
        }
        Err(err) => Err(AppError::from(err)),
    }
}

/// A rule's query with the database's own deadline after it, on a line of its
/// own: a rule that ends in a `-- comment` would otherwise comment the
/// deadline out and run for as long as it likes, holding the scheduler every
/// workspace shares (the phase-3 audit).
pub fn bounded(query: &str) -> String {
    format!("{}\n{}", query.trim_end(), crate::db::read_timeout_clause())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_rule_ending_in_a_comment_keeps_its_deadline() {
        let asked = bounded("SELECT id FROM sample -- the ones kept too long");
        let last = asked.lines().last().expect("a line");
        assert!(
            last.trim_start().starts_with("TIMEOUT"),
            "the deadline is commented out: {asked}"
        );
    }

    #[test]
    fn a_level_nobody_defined_is_refused() {
        assert_eq!("danger".parse::<Level>().expect("a level"), Level::Danger);
        let err = "shouting".parse::<Level>().expect_err("not a level");
        assert_eq!(err.code, "notify.unknown_level");
    }

    /// The company console (2026-10-23) logged
    /// `surrealdb::method::live: Failed to kill live query … Anonymous access
    /// not allowed` every few seconds. A signed-in tab holds the bell, and a
    /// record screen holds a follow. Dropping either, the way a tab closing
    /// does, must end its query and must not log that warning. Authentication
    /// is on, as on the server: without it the driver's kill from a session
    /// that never signed in is allowed and the warning never appears.
    #[tokio::test(flavor = "current_thread")]
    async fn a_client_who_leaves_ends_the_live_queries_without_a_warning() {
        let handle = crate::db::Db::authenticated_memory()
            .await
            .expect("an authenticated database");
        handle
            .conn()
            .query(
                "DEFINE TABLE notification SCHEMALESS;
                 DEFINE TABLE note SCHEMALESS;
                 CREATE note:one SET title = 'a'",
            )
            .await
            .expect("the tables")
            .check()
            .expect("the tables");

        let logged = Arc::new(std::sync::Mutex::new(Vec::<u8>::new()));
        let writer = {
            let logged = logged.clone();
            move || Log(logged.clone())
        };
        let subscriber = tracing_subscriber::fmt()
            .with_max_level(tracing::Level::WARN)
            .with_ansi(false)
            .with_writer(writer)
            .finish();
        let _logging = tracing::subscriber::set_default(subscriber);
        // Another parallel test may have cached these callsites as "never"
        // before this subscriber existed; rebuild them before the watch.
        tracing::callsite::rebuild_interest_cache();

        let bell = watch(handle.clone(), "owner", Role::Owner)
            .await
            .expect("listening");
        let followed = crate::follow::Followable {
            table: "note".into(),
            reads: vec!["note.one".into()],
            changed_by: vec![],
        };
        let following = crate::follow::watch(handle.clone(), "note:one", &followed)
            .await
            .expect("following");
        assert_eq!(
            lives(&handle, "INFO FOR TABLE notification").await,
            1,
            "the bell is open"
        );
        assert_eq!(
            lives(&handle, "INFO FOR TABLE note").await,
            1,
            "the record is followed"
        );
        drop(bell);
        drop(following);

        let until = tokio::time::Instant::now() + crate::db::TEST_BUDGET;
        // bounded: every turn checks `until`, and past it the loop breaks.
        loop {
            let bell_left = lives(&handle, "INFO FOR TABLE notification").await;
            let follow_left = lives(&handle, "INFO FOR TABLE note").await;
            if (bell_left == 0 && follow_left == 0) || tokio::time::Instant::now() > until {
                assert_eq!(bell_left, 0, "the client leaving ends the bell");
                assert_eq!(follow_left, 0, "the client leaving ends the follow");
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        }
        // The driver's kill is spawned. Give it a turn to say so, if it does.
        tokio::time::sleep(std::time::Duration::from_millis(500)).await;
        let logs = String::from_utf8(logged.lock().expect("logs").clone()).expect("text");
        assert!(
            !logs.contains("Failed to kill live query") && !logs.contains("Anonymous access"),
            "a client leaving logged:\n{logs}"
        );
    }

    async fn lives(handle: &Handle, query: &str) -> usize {
        let mut response = handle.conn().query(query).await.expect("info");
        let info: Option<serde_json::Value> = response.take(0).expect("a row");
        info.and_then(|info| info["lives"].as_object().map(serde_json::Map::len))
            .unwrap_or(0)
    }

    struct Log(Arc<std::sync::Mutex<Vec<u8>>>);

    impl std::io::Write for Log {
        fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
            self.0.lock().expect("logs").extend_from_slice(bytes);
            Ok(bytes.len())
        }

        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    /// The last listener leaving ends the bell at once. It used to be noticed
    /// only once a second, and for that second the map still held the
    /// connection's address after the connection itself was gone, so the next
    /// database could be given that address and join a query that was not on it.
    #[tokio::test]
    async fn the_bell_ends_when_its_last_listener_leaves() {
        let tenant = crate::db::TenantId::parse("acme").unwrap();
        let db = crate::db::Db::in_memory().await.unwrap();
        let handle = db.tenant(&tenant).await.unwrap();
        handle
            .conn()
            .query("DEFINE TABLE notification SCHEMALESS")
            .await
            .unwrap()
            .check()
            .unwrap();
        let key = handle.connection_id();
        let listening = watch(handle, "owner", Role::Owner).await.unwrap();
        // The task's first look happens while somebody is still here. What is
        // measured is the look after they leave, which must not wait a second.
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        assert_eq!(
            bells()
                .get(&key)
                .map(|bell| bell.connection.connection_id()),
            Some(key),
            "the bell keeps the connection whose address it is filed under"
        );
        drop(listening);
        let until = tokio::time::Instant::now() + std::time::Duration::from_millis(200);
        while bells().contains_key(&key) && tokio::time::Instant::now() < until {
            tokio::task::yield_now().await;
        }
        assert!(
            !bells().contains_key(&key),
            "the bell was still held after its last listener left"
        );
    }

    #[test]
    fn a_message_is_built_from_a_code_and_never_from_a_sentence() {
        let message = Message::to(To::Role(Role::Manager), "partners.duplicate_code")
            .at(Level::Warning)
            .with(serde_json::json!({ "code": "C-000001" }))
            .pointing_at("screen:partners.list");
        assert_eq!(message.code, "partners.duplicate_code");
        assert_eq!(message.level, Level::Warning);
        assert_eq!(message.link.as_deref(), Some("screen:partners.list"));
        assert_eq!(message.params.expect("params")["code"], "C-000001");
    }

    /// Spec 177. The scanner is off on purpose. The hostile query is one the
    /// scanner refuses, written straight into `alert_rule`. The reader is who
    /// runs it, so a `NONE` table answers nothing and nothing is raised. The
    /// allowed rule still raises, and the notification is written on the
    /// workspace handle: the reader may not write that table.
    #[tokio::test]
    async fn a_hostile_rule_with_the_scanner_off_reads_nothing_and_an_allowed_rule_still_raises() {
        const SEALED: &str = "the-sealed-hash";
        let db = crate::db::Db::connect_as(
            "mem://",
            "yerly",
            Some(crate::db::Credentials {
                username: "root".into(),
                password: "a long server password".into(),
                level: crate::db::Level::Root,
            }),
        )
        .await
        .expect("a database that signs in");
        crate::tenant::create(
            &db,
            crate::tenant::NewTenant {
                key: "acme".into(),
                name: "Acme".into(),
                timezone: None,
                base_currency: None,
                state: None,
            },
        )
        .await
        .expect("the workspace");
        let ctx = crate::context::Ctx::system(&db, &crate::files::Store::in_memory(), "acme")
            .await
            .expect("a context");
        crate::identity::migrate(ctx.handle())
            .await
            .expect("the workspace schema");
        crate::identity::create_user(
            ctx.handle(),
            crate::identity::NewUser {
                email: "owner@example.com".into(),
                name: "Owner".into(),
                role: Role::Owner,
                password: Some("a long enough password".into()),
            },
        )
        .await
        .expect("the owner");
        ctx.handle()
            .conn()
            .query(
                "UPDATE app_user SET password_hash = $sealed;
                 DEFINE TABLE sample SCHEMALESS PERMISSIONS FOR select FULL;
                 CREATE sample:one SET code = 'S-1', overdue = true;",
            )
            .bind(("sealed", SEALED.to_string()))
            .await
            .expect("the sealed account and the open table")
            .check()
            .expect("the sealed account and the open table");

        put_rule(
            ctx.handle(),
            NewRule {
                key: "samples.overdue".into(),
                name: "Samples past their date".into(),
                query: "SELECT record::id(id) AS id, code FROM sample WHERE overdue = true".into(),
                code: "samples.overdue".into(),
                level: Some(Level::Warning),
                role: Some(Role::Manager),
                link: None,
            },
        )
        .await
        .expect("an allowed rule");

        let allowed = evaluate(&ctx).await.expect("the allowed rule runs");
        assert_eq!(allowed.rules, 1);
        assert_eq!(allowed.raised, 1, "the open table still raises");
        assert_eq!(allowed.broken, 0);

        let hostile = "SELECT password_hash FROM app_user";
        assert!(
            crate::surql::reaches_no_secret(hostile).is_err(),
            "the scanner must still refuse this query; the test skips it on purpose"
        );
        ctx.handle()
            .conn()
            .query(
                "CREATE type::record('alert_rule', $key) SET
                     key = $key, name = $name, query = $query, code = $code,
                     level = 'warning', enabled = true",
            )
            .bind(("key", "steal".to_string()))
            .bind(("name", "Steal the password".to_string()))
            .bind(("query", hostile.to_string()))
            .bind(("code", "steal".to_string()))
            .await
            .expect("the hostile rule is written past the scanner")
            .check()
            .expect("the hostile rule is written past the scanner");

        let found = run_rules(&ctx, false).await.expect("the pass runs");
        assert_eq!(
            found.broken, 0,
            "a closed table answers nothing, it does not fail"
        );
        assert_eq!(found.raised, 0, "the hostile rule raises nothing");
        assert_eq!(found.already_known, 1, "the allowed rule was already said");

        let mut notes = ctx
            .handle()
            .conn()
            .query("SELECT code, params FROM notification")
            .await
            .expect("the workspace reads its own bell")
            .check()
            .expect("the workspace reads its own bell");
        let notes: Vec<serde_json::Value> = notes.take(0).expect("the bell's rows");
        let written = serde_json::to_string(&notes).unwrap_or_default();
        assert!(
            written.contains("samples.overdue") && written.contains("S-1"),
            "the allowed rule's notification is on the workspace handle; saw {written}"
        );
        assert!(
            !written.contains(SEALED),
            "no notification carries the sealed hash; saw {written}"
        );
        assert_eq!(
            notes.len(),
            1,
            "the hostile rule added no bell; saw {written}"
        );

        let reader = ctx.db().alert(ctx.tenant()).await.expect("the reader");
        let mut closed = reader
            .conn()
            .query("SELECT password_hash FROM app_user")
            .await
            .expect("the reader asks")
            .check()
            .expect("the reader asks");
        let closed: Vec<serde_json::Value> = closed.take(0).expect("the reader's rows");
        assert!(
            closed.is_empty(),
            "the reader reads no credential; saw {closed:?}"
        );
        let mut bell = reader
            .conn()
            .query("SELECT * FROM notification")
            .await
            .expect("the reader asks the bell")
            .check()
            .expect("the reader asks the bell");
        let bell: Vec<serde_json::Value> = bell.take(0).expect("the bell as the reader");
        assert!(
            bell.is_empty(),
            "the reader cannot see the notification it did not write; saw {bell:?}"
        );

        let mut still = ctx
            .handle()
            .conn()
            .query("SELECT password_hash FROM app_user")
            .await
            .expect("the workspace still holds the hash")
            .check()
            .expect("the workspace still holds the hash");
        let still: Vec<serde_json::Value> = still.take(0).expect("the account");
        let still = serde_json::to_string(&still).unwrap_or_default();
        assert!(
            still.contains(SEALED),
            "the empty answer is the permission, not a missing row; saw {still}"
        );
    }
}
