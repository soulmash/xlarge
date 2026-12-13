//! Following a record (spec 032).
//!
//! Somebody who may read one record is told, as it happens, that it changed:
//! everybody at a table, the waiter, the kitchen and the till see a line the
//! moment it is written. What they are sent is "this changed" and nothing
//! else. The screen reads the record again through the read it was opened
//! with, so nobody is ever sent a field their own read would not give them —
//! a guest, a waiter and the till read one table with different rights, and a
//! stream that carried rows would need every one of those rules a second time.
//!
//! A module says which of its records may be followed (`[[follows]]` in its
//! `module.toml`): the table, the reads that read one, and the tables whose
//! rows change it through a link. The door checks a follower by calling one of
//! those reads as them before anything is listened to.

use std::sync::Arc;

use futures::StreamExt;

use crate::db::Handle;
use crate::error::{AppError, Result};
use crate::manifest::ModuleManifest;
use crate::notify::Listening;
use crate::registry::{ActionKind, Registry};

/// The read a conversation is followed through (spec 077), where a build has
/// one.
pub const TALK_READ: &str = "talk.one";

/// A record this build lets somebody follow, as the catalog keeps it.
#[derive(Debug, Clone)]
pub struct Followable {
    pub table: String,
    pub reads: Vec<String>,
    /// Each table that changes it, and the field linking its rows to it.
    pub changed_by: Vec<(String, String)>,
}

/// Every record this build lets somebody follow, checked: each table and link
/// a plain name, since it is written into a live query, and each read a read
/// this registry has. A declaration that fails is refused, said by module,
/// the first time anybody follows anything or opens a screen that follows.
pub fn catalog(manifests: &[ModuleManifest], registry: &Registry) -> Result<Vec<Followable>> {
    let mut out = Vec::new();
    // People talking (spec 077): a conversation, on a record or between two,
    // followed through the read that decides who may open it, in a build
    // that has it. Its messages are what change it.
    if registry.get(TALK_READ).is_ok() {
        for (table, messages) in [("talk", "talk_message"), ("chat", "chat_message")] {
            out.push(Followable {
                table: table.into(),
                reads: vec![TALK_READ.into()],
                changed_by: vec![(messages.into(), "talk".into())],
            });
        }
    }
    for manifest in manifests {
        for decl in &manifest.follows {
            let names = std::iter::once(decl.table.as_str()).chain(
                decl.changed_by
                    .iter()
                    .flat_map(|by| [by.table.as_str(), by.link.as_str()]),
            );
            if let Some(odd) = names.into_iter().find(|name| !crate::erasure::plain(name)) {
                return Err(AppError::internal("follow.not_a_name")
                    .with("module", &manifest.key)
                    .with("name", odd));
            }
            if decl.reads.is_empty() {
                return Err(AppError::internal("follow.no_read")
                    .with("module", &manifest.key)
                    .with("table", &decl.table));
            }
            for read in &decl.reads {
                let def = registry.get(read)?;
                if def.kind != ActionKind::Read {
                    return Err(AppError::internal("follow.not_a_read")
                        .with("module", &manifest.key)
                        .with("action", read));
                }
            }
            out.push(Followable {
                table: decl.table.clone(),
                reads: decl.reads.clone(),
                changed_by: decl
                    .changed_by
                    .iter()
                    .map(|by| (by.table.clone(), by.link.clone()))
                    .collect(),
            });
        }
    }
    Ok(out)
}

/// What may follow `record` through `read`: a record of a followable table,
/// asked through one of the reads declared for it.
pub fn find<'a>(catalog: &'a [Followable], record: &str, read: &str) -> Option<&'a Followable> {
    let (table, id) = record.split_once(':')?;
    if id.is_empty() {
        return None;
    }
    catalog
        .iter()
        .find(|followable| followable.table == table && followable.reads.iter().any(|r| r == read))
}

/// One followed record. The key holds its connection's address
/// (`Handle::connection_id`), which is only unique while the `Arc` it points
/// at lives, so the handle is kept here until the entry is removed. Without
/// it the address goes to another database, and a follower there joins
/// queries that are not on it.
struct Followed {
    said: Arc<tokio::sync::watch::Sender<u64>>,
    _connection: Handle,
}

/// The records followed through each connection, and the flag each raises:
/// one set of live queries per record, however many follow it (below).
type Key = (usize, String);
type AllFollowed = std::collections::HashMap<Key, Followed>;
static FOLLOWED: std::sync::LazyLock<std::sync::Mutex<AllFollowed>> =
    std::sync::LazyLock::new(|| std::sync::Mutex::new(AllFollowed::new()));

fn followed() -> std::sync::MutexGuard<'static, AllFollowed> {
    // A panic while it was held left nothing half-written: every change to
    // the map is one insert or one remove.
    FOLLOWED
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// Held by the task that drains a record's queries: however that task ends,
/// its entry goes, and the connection with it. A runtime that shuts down and a
/// panic drop the task without reaching any of its own removals.
struct Entry {
    key: Key,
    said: Arc<tokio::sync::watch::Sender<u64>>,
}

impl Drop for Entry {
    fn drop(&mut self) {
        let mut all = followed();
        // Already removed, and the record followed again since: that entry is
        // another task's.
        if all
            .get(&self.key)
            .is_some_and(|entry| Arc::ptr_eq(&entry.said, &self.said))
        {
            all.remove(&self.key);
        }
    }
}

/// "This changed", for as long as the stream is held: after every write to the
/// record or to a row that links to it, the stream says so — once for several
/// writes that land before it is read again.
///
/// **One set of live queries per record, however many follow it.** A table of
/// thirty phones with one query each made every line thirty notifications on
/// the connection every request of the workspace shares, and a burst of lines
/// was more than SurrealDB would queue for it: it closed the connection ("a
/// WebSocket whose client stopped reading its notifications", measured on
/// surrealdb 3.3.0 in `just rehearse table`, two runs in six), and the writes
/// of everybody on it failed with "Connection reset". So the first follower of
/// a record opens its queries, in a session of its own as the bell's are
/// (`notify::watch` says why), the followers after it share them, and the
/// last one to leave ends them. Each query is filtered by the database to
/// this one record (measured on surrealdb 3.3.0: `LIVE SELECT … WHERE link =
/// $followed` with the parameter set in the same query was told of that
/// record's rows and no other's).
///
/// **What the database sends is read at once, whoever is slow.** A task of its
/// own drains the queries as they speak and raises one flag; each follower
/// reads the flag when it can. A follower slower than the writes is told once
/// for several, and never not told after the last; a phone that reads nothing
/// costs the others nothing.
pub async fn watch(
    handle: Handle,
    record: &str,
    followable: &Followable,
) -> Result<impl futures::Stream<Item = ()> + Send + use<>> {
    let key = (handle.connection_id(), record.to_string());
    let heard = match subscribed(&key) {
        Some(heard) => heard,
        None => {
            let _turn = OPENING.lock().await;
            match subscribed(&key) {
                Some(heard) => heard,
                None => start_again_on_conflict(handle, key, followable).await?,
            }
        }
    };
    Ok(futures::stream::unfold(heard, |mut heard| async move {
        heard.changed().await.ok()?;
        heard.borrow_and_update();
        Some(((), heard))
    }))
}

/// Followers already listening to this record on this connection, joined.
fn subscribed(key: &Key) -> Option<tokio::sync::watch::Receiver<u64>> {
    followed().get(key).map(|entry| entry.said.subscribe())
}

/// The openings of a record's queries, one at a time in this process. Thirty
/// guests starting to follow a table at the same moment each found nothing
/// open and opened their own, and six to ten of the thirty were answered
/// with the database's catalogue in conflict (Yerly, 2026-10-06, on
/// surrealdb 3.3.0 with surrealkv). The first opens; the others wait their
/// turn, find its queries and join them.
static OPENING: std::sync::LazyLock<tokio::sync::Mutex<()>> =
    std::sync::LazyLock::new(|| tokio::sync::Mutex::new(()));

/// The queries opened, and opened again when another server registered its
/// own on the same table at the same moment: the catalogue answers the
/// second with a conflict, which a moment later it does not. What a failed
/// opening had registered ends with it (`Listening`).
async fn start_again_on_conflict(
    handle: Handle,
    key: Key,
    followable: &Followable,
) -> Result<tokio::sync::watch::Receiver<u64>> {
    crate::db::again_on_conflict(|| start(handle.clone(), key.clone(), followable)).await
}

/// The first follower of a record: its live queries, and the task that drains
/// them for as long as anybody follows.
async fn start(
    handle: Handle,
    key: Key,
    followable: &Followable,
) -> Result<tokio::sync::watch::Receiver<u64>> {
    // The queries keep the workspace from being idle. Joining somebody else's
    // drops this one; theirs is already held by the task that owns the queries.
    let busy = handle.stay();
    let session = handle.own_session().await?;
    let table = &followable.table;
    let mut text = format!(
        "LET $followed = type::record($record);
         LIVE SELECT id FROM {table} WHERE id = $followed;"
    );
    for (changing, link) in &followable.changed_by {
        text.push_str(&format!(
            "\nLIVE SELECT id FROM {changing} WHERE {link} = $followed;"
        ));
    }
    let mut response = session
        .conn()
        .query(text)
        .bind(("record", key.1.clone()))
        .await
        .map_err(AppError::from)?;
    let queries = 1 + followable.changed_by.len();
    let mut listening = Vec::with_capacity(queries);
    let mut streams = Vec::with_capacity(queries);
    for statement in 1..=queries {
        let id: Option<surrealdb::types::Value> =
            response.take(statement).map_err(AppError::from)?;
        listening.push(Listening {
            session: session.clone(),
            id: Some(id.ok_or_else(|| AppError::internal("follow.not_listening"))?),
        });
        streams.push(
            response
                .stream::<surrealdb::types::Value>(statement)
                .map_err(AppError::from)?
                .boxed(),
        );
    }

    let (said, heard) = tokio::sync::watch::channel(0u64);
    let said = Arc::new(said);
    // The lock ends before anything is awaited, for the same reason as the
    // bell: a guard held across it makes the door's handler unsendable.
    let joined = {
        let mut all = followed();
        if let Some(theirs) = all.get(&key) {
            // Somebody else started this record while these queries were opened.
            Some(theirs.said.subscribe())
        } else {
            all.insert(
                key.clone(),
                Followed {
                    said: said.clone(),
                    _connection: handle,
                },
            );
            None
        }
    };
    let mut changes = futures::stream::select_all(streams);
    if let Some(joined) = joined {
        drop(busy);
        crate::notify::release(&mut listening, &mut changes).await;
        return Ok(joined);
    }
    let entry = Entry {
        key,
        said: said.clone(),
    };
    tokio::spawn(async move {
        // Held by the task and dropped with it: the queries end when the last
        // follower is gone or the database ends them. The guard is the same
        // lifetime, so the quiet period starts when the queries do.
        let _busy = busy;
        let entry = entry;
        let mut listening = listening;
        loop {
            tokio::select! {
                () = said.closed() => {
                    // Nobody left, unless somebody came while the lock was
                    // free: they are kept, and so are the queries.
                    let gone = {
                        let mut all = followed();
                        if said.receiver_count() == 0 {
                            all.remove(&entry.key);
                            true
                        } else {
                            false
                        }
                    };
                    if gone {
                        crate::notify::release(&mut listening, &mut changes).await;
                        return;
                    }
                }
                next = changes.next() => match next {
                    Some(_) => said.send_modify(|writes| *writes += 1),
                    None => {
                        followed().remove(&entry.key);
                        crate::notify::release(&mut listening, &mut changes).await;
                        return;
                    }
                },
            }
        }
    });
    Ok(heard)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::{Db, TEST_BUDGET, TenantId};

    /// A follower of `note:one` on a database of its own: the stream, the
    /// key it is filed under, and the connection without a hold on it. Every
    /// other handle to that connection is gone when this returns. While the
    /// weak reference is kept, nobody else is given the address.
    async fn followed_alone() -> (
        impl futures::Stream<Item = ()> + Send,
        Key,
        crate::db::WeakHandle,
    ) {
        let db = Db::in_memory().await.expect("a database");
        let tenant = TenantId::parse("acme").expect("a name");
        let handle = db.tenant(&tenant).await.expect("a workspace");
        handle
            .conn()
            .query("DEFINE TABLE note SCHEMALESS; CREATE note:one SET title = 'a'")
            .await
            .expect("the table")
            .check()
            .expect("the table");
        let key = (handle.connection_id(), "note:one".to_string());
        let connection = handle.downgrade();
        let note = Followable {
            table: "note".into(),
            reads: vec!["note.one".into()],
            changed_by: vec![],
        };
        let following = watch(handle, "note:one", &note).await.expect("following");
        (following, key, connection)
    }

    /// An entry is filed under its connection's address. It keeps that
    /// connection for as long as it is in the map, so the address is not given
    /// to another database; the last follower leaving takes both away.
    #[tokio::test]
    async fn an_entry_keeps_its_connection_until_the_last_follower_leaves() {
        let (following, key, connection) = followed_alone().await;
        assert!(followed().contains_key(&key), "the record is followed");
        assert!(
            connection.is_open(),
            "the entry is in the map and the connection it is filed under is gone"
        );

        drop(following);
        let until = tokio::time::Instant::now() + TEST_BUDGET;
        // bounded: every turn checks `until`, and past it the loop ends.
        while followed().contains_key(&key) && tokio::time::Instant::now() < until {
            tokio::time::sleep(std::time::Duration::from_millis(5)).await;
        }
        assert!(
            !followed().contains_key(&key),
            "the entry was still held after its last follower left"
        );
        assert!(
            !connection.is_open(),
            "the connection was still held after its entry went"
        );
    }

    /// A runtime that ends drops the task that drains the queries before it
    /// can see anybody leave, as every test's does. The entry goes with the
    /// task: left behind, it is joined by whoever is given the address next.
    #[test]
    fn an_entry_goes_when_the_task_that_owns_it_is_dropped() {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("a runtime");
        let (following, key, connection) = runtime.block_on(followed_alone());
        assert!(followed().contains_key(&key), "the record is followed");
        drop(runtime);
        drop(following);
        assert!(
            !followed().contains_key(&key),
            "the entry outlived the task that owned its queries"
        );
        assert!(
            !connection.is_open(),
            "the connection outlived the task that owned its queries"
        );
    }
}
