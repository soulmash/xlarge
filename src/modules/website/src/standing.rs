//! A member's gamification standing, read through a port this module owns
//! (spec 178, ADR 0050).
//!
//! Points are the platform's B26 scores and badges are the awards. This
//! module does not read those tables. The host wires one answer when it
//! mounts the modules, and a second answer is ignored. Nothing wired is a
//! member who has joined with no points and no badges.

use std::future::Future;
use std::pin::Pin;
use std::sync::OnceLock;

use xlarge_platform::db::Handle;
use xlarge_platform::error::Result;

/// What the public profile shows of a member's standing. `joined` is the
/// instant the account was created, or empty when it is not known. `points`
/// is the sum of challenge scores. `badges` are award names, once each.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Standing {
    pub joined: String,
    pub points: i64,
    pub badges: Vec<String>,
}

impl Standing {
    pub fn none() -> Self {
        Self {
            joined: String::new(),
            points: 0,
            badges: Vec::new(),
        }
    }
}

/// The host's answer. The future is boxed so one slot can hold it.
pub trait StandingBook: Send + Sync {
    fn of<'a>(
        &'a self,
        handle: &'a Handle,
        id: &'a str,
    ) -> Pin<Box<dyn Future<Output = Result<Standing>> + Send + 'a>>;
}

static PORT: OnceLock<&'static dyn StandingBook> = OnceLock::new();

/// The host calls this once, from the place it builds the registry.
pub fn wire(port: &'static dyn StandingBook) {
    let _ = PORT.set(port);
}

/// The member's standing. Nothing wired is [`Standing::none`].
pub async fn of(handle: &Handle, id: &str) -> Result<Standing> {
    match PORT.get().copied() {
        Some(port) => port.of(handle, id).await,
        None => Ok(Standing::none()),
    }
}
