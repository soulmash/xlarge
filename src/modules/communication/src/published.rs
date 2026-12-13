//! What another module may reach of communication's SMS (spec 192).
//!
//! A module that sends a text names this door, never `sms` itself: the port,
//! the sealed key and the counter stay communication's, and a change to them
//! has one place to reach.

use xlarge_platform::context::Ctx;
use xlarge_platform::db::Handle;
use xlarge_platform::error::Result;

pub use crate::sms::Sent;

/// Send one message, the kind being `transactional`, `marketing` or `receipt`.
pub async fn send(ctx: &Ctx, to: &str, body: &str, kind: &str) -> Result<Sent> {
    crate::sms::send(ctx, to, body, kind).await
}

/// Whether this number is on the workspace's opt-out list.
pub async fn opted_out(handle: &Handle, phone: &str) -> Result<bool> {
    crate::sms::opted_out(handle, phone).await
}
