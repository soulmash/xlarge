//! Who is in the workspace right now (spec 178).
//!
//! A beat says a person is here. Five quiet minutes makes them away. Leaving
//! drops them. It lives in this process and on a bus the process can hear,
//! and it is gone with the session: nothing is written to the database.

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

use chrono::{DateTime, TimeDelta, Utc};
use serde::Serialize;
use serde_json::Value;
use tokio::sync::broadcast;

use crate::context::Ctx;
use crate::error::{AppError, Result};
use crate::registry::{ActionDef, ActionKind};

/// Still here, and active.
pub const ONLINE: &str = "online";
/// Still here, and quiet for five minutes.
pub const AWAY: &str = "away";
/// Not in this session.
pub const OFFLINE: &str = "offline";

const QUIET: TimeDelta = TimeDelta::minutes(5);
const BUS: usize = 64;

/// One person the workspace can see.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Here {
    pub id: String,
    pub state: String,
}

/// One change on the bus: they arrived, or they left.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Notice {
    pub tenant: String,
    pub person: String,
    pub state: String,
}

struct Seat {
    last: DateTime<Utc>,
}

struct Room {
    seats: HashMap<(String, String), Seat>,
    bus: broadcast::Sender<Notice>,
}

fn room() -> &'static Mutex<Room> {
    static ROOM: OnceLock<Mutex<Room>> = OnceLock::new();
    ROOM.get_or_init(|| {
        let (bus, _) = broadcast::channel(BUS);
        Mutex::new(Room {
            seats: HashMap::new(),
            bus,
        })
    })
}

fn with_room<T>(body: impl FnOnce(&mut Room) -> T) -> T {
    let mut held = room()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    body(&mut held)
}

/// Hear what happens after this. A beat or a leaving that happened before is
/// not repeated; [`who`] is the list.
pub fn listen() -> broadcast::Receiver<Notice> {
    with_room(|room| room.bus.subscribe())
}

/// The person is here, as of `at`.
pub fn beat(tenant: &str, person: &str, at: DateTime<Utc>) {
    if tenant.is_empty() || person.is_empty() {
        return;
    }
    with_room(|room| {
        room.seats
            .insert((tenant.to_string(), person.to_string()), Seat { last: at });
        let _ = room.bus.send(Notice {
            tenant: tenant.to_string(),
            person: person.to_string(),
            state: ONLINE.to_string(),
        });
    });
}

/// The person left. A second leaving says nothing.
pub fn leave(tenant: &str, person: &str) {
    if tenant.is_empty() || person.is_empty() {
        return;
    }
    with_room(|room| {
        let gone = room
            .seats
            .remove(&(tenant.to_string(), person.to_string()))
            .is_some();
        if gone {
            let _ = room.bus.send(Notice {
                tenant: tenant.to_string(),
                person: person.to_string(),
                state: OFFLINE.to_string(),
            });
        }
    });
}

/// `online`, `away` or `offline` at `at`. Quiet for five minutes is away.
pub fn state(tenant: &str, person: &str, at: DateTime<Utc>) -> &'static str {
    let last = with_room(|room| {
        room.seats
            .get(&(tenant.to_string(), person.to_string()))
            .map(|seat| seat.last)
    });
    match last {
        Some(last) if at.signed_duration_since(last) >= QUIET => AWAY,
        Some(_) => ONLINE,
        None => OFFLINE,
    }
}

/// Who is in this workspace, online or away. Another workspace is not here.
pub fn who(tenant: &str, at: DateTime<Utc>) -> Vec<Here> {
    let mut rows = with_room(|room| {
        room.seats
            .iter()
            .filter(|((one, _), _)| one == tenant)
            .map(|((_, person), seat)| {
                let state = if at.signed_duration_since(seat.last) >= QUIET {
                    AWAY
                } else {
                    ONLINE
                };
                Here {
                    id: person.clone(),
                    state: state.to_string(),
                }
            })
            .collect::<Vec<_>>()
    });
    rows.sort_by(|one, other| one.id.cmp(&other.id));
    rows
}

fn caller(ctx: &Ctx) -> Result<&str> {
    let principal = ctx.principal();
    if principal.kind != "person" || principal.portal.is_some() || principal.guest.is_some() {
        return Err(AppError::forbidden("presence.not_a_person"));
    }
    Ok(principal.user.as_str())
}

async fn beat_now(ctx: &Ctx) -> Result<Value> {
    let person = caller(ctx)?;
    beat(ctx.tenant().as_str(), person, ctx.now());
    Ok(serde_json::json!({ "state": ONLINE }))
}

async fn leave_now(ctx: &Ctx) -> Result<Value> {
    let person = caller(ctx)?;
    leave(ctx.tenant().as_str(), person);
    Ok(serde_json::json!({ "state": OFFLINE }))
}

async fn who_now(ctx: &Ctx) -> Result<Value> {
    caller(ctx)?;
    let rows = who(ctx.tenant().as_str(), ctx.now());
    Ok(serde_json::json!({ "rows": rows }))
}

/// The actions a workspace can call. A beat is not written down.
pub fn definitions() -> Vec<ActionDef> {
    vec![
        ActionDef {
            name: "presence.beat",
            permission: "presence.own",
            kind: ActionKind::Read,
            confirm: false,
            script_safe: false,
            summary: "Say this person is here",
            personal: &[],
            handler: |ctx, _input| Box::pin(async move { beat_now(&ctx).await }),
        },
        ActionDef {
            name: "presence.leave",
            permission: "presence.own",
            kind: ActionKind::Read,
            confirm: false,
            script_safe: false,
            summary: "Say this person has left",
            personal: &[],
            handler: |ctx, _input| Box::pin(async move { leave_now(&ctx).await }),
        },
        ActionDef {
            name: "presence.who",
            permission: "presence.read",
            kind: ActionKind::Read,
            confirm: false,
            script_safe: false,
            summary: "Who is online or away in this workspace",
            personal: &[],
            handler: |ctx, _input| Box::pin(async move { who_now(&ctx).await }),
        },
    ]
}
