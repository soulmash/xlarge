//! The partner that is a company (spec 189, ADR 0050).
//!
//! The platform owns the slot. The invoice module writes the partner, because
//! a partner is that module's neighbour's table and this crate names no
//! module. The host wires that writer once. Until then, nothing is written:
//! a migration that can see the partner table writes the ones already due.

use std::future::Future;
use std::pin::Pin;
use std::sync::OnceLock;

use crate::db::Handle;
use crate::error::Result;

/// Writes the partner for one company. The future is boxed so the host can
/// hold one implementation.
pub trait Maker: Send + Sync {
    fn fill<'a>(
        &'a self,
        handle: &'a Handle,
        company: &'a str,
    ) -> Pin<Box<dyn Future<Output = Result<()>> + Send + 'a>>;
}

/// The one implementation the host wired. Empty until `wire`, and a second
/// `wire` is ignored.
static PORT: OnceLock<&'static dyn Maker> = OnceLock::new();

/// The host calls this once, from the place it builds the registry.
pub fn wire(maker: &'static dyn Maker) {
    let _ = PORT.set(maker);
}

/// Whether the host has wired a writer.
pub fn is_wired() -> bool {
    PORT.get().is_some()
}

/// Write the partner for `company`, when a writer is wired. Unwired, this
/// does nothing: the books' migration writes it when it can.
pub async fn fill(handle: &Handle, company: &str) -> Result<()> {
    if let Some(maker) = PORT.get().copied() {
        maker.fill(handle, company).await?;
    }
    Ok(())
}
