//! Where the instrument door's readings go (spec 096, spec 207 step 1.1).
//!
//! The door is the server's; the readings, their channels and their keys are
//! the module's that owns them, a module above the platform. The door may not
//! reach into it. It asks through this port instead: a channel's key opens one
//! channel, and that channel takes one batch, which the module reads into its
//! own typed shape. The host wires the module's answer when it mounts it
//! (ADR 0050). A host that mounts no such module leaves the port unanswered,
//! and the door answers every request as an address nobody serves.
//!
//! The door keeps what is any door's: whether it is open, the workspace the
//! host names, the module being live and writable there, a channel's minute,
//! a body's size. Its codes and the module it checks are the sink's.

use std::any::Any;
use std::future::Future;
use std::pin::Pin;
use std::sync::OnceLock;

use crate::context::Ctx;
use crate::db::Handle;
use crate::error::Result;

/// What a port answers with, later.
pub type Answer<'a, T> = Pin<Box<dyn Future<Output = Result<T>> + Send + 'a>>;

/// The channel a key opened, in the workspace the host named.
pub struct Keyed {
    /// The channel's id: the door counts its minute by it.
    pub channel: String,
    /// The company the channel is in: the door asks whether it opened the door.
    pub company: String,
    /// What the module read with the key and needs again to write: the door
    /// holds it and hands it back, never looks inside.
    pub held: Box<dyn Any + Send + Sync>,
}

/// What came of a batch: how many, by their fate, for the door's log, and the
/// module's answer for the sender, as it is sent.
#[derive(Debug, Clone)]
pub struct Arrival {
    pub kept: usize,
    pub refused: usize,
    pub duplicates: usize,
    pub answer: serde_json::Value,
}

/// What the module that owns readings answers with. One answer per process,
/// set by the host alone, as every port here is.
pub trait ReadingsSink: Send + Sync {
    /// The module's key: the door checks it is live and writable, and its
    /// codes are this module's (`<module>.instrument_door_closed`, …).
    fn module(&self) -> &'static str;

    /// The action a write is, for a trial that left the module read-only.
    fn action(&self) -> &'static str;

    /// The most readings one batch may carry.
    fn most_in_a_batch(&self) -> usize;

    /// The active channel a key opens, in this workspace; none for any other.
    fn channel_of_key<'a>(&'a self, handle: &'a Handle, key: &'a str) -> Answer<'a, Option<Keyed>>;

    /// Whether the company's door is open.
    fn door_open_for<'a>(&'a self, handle: &'a Handle, company: &'a str) -> Answer<'a, bool>;

    /// A batch, as it was sent, arriving on the channel a key opened. The
    /// module reads it into its own typed batch and refuses one that is not.
    fn arrive<'a>(&'a self, ctx: &'a Ctx, keyed: &'a Keyed, batch: &'a [u8])
    -> Answer<'a, Arrival>;
}

static SINK: OnceLock<&'static dyn ReadingsSink> = OnceLock::new();

/// The host calls this from `registry`, once, when it mounts the modules.
pub fn wire(sink: &'static dyn ReadingsSink) -> bool {
    SINK.set(sink).is_ok()
}

/// The module that takes readings, when one is mounted.
pub fn sink() -> Option<&'static dyn ReadingsSink> {
    SINK.get().copied()
}
