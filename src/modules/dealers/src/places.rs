//! A reseller's place, read through a port this module owns (spec 178, ADR 0050).
//!
//! Country and province are the partner's, and partners does not publish them
//! through a link. The host wires one answer when it mounts the modules, and
//! a second answer is ignored. Nothing wired means the reseller has no place,
//! so a lead is not offered by place until a person names a reseller.

use std::future::Future;
use std::pin::Pin;
use std::sync::OnceLock;

use xlarge_platform::db::Handle;
use xlarge_platform::error::Result;

/// Where a reseller works, as the partner record stores it. Empty strings
/// are an unknown part, and an unknown country matches no lead.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PartnerPlace {
    pub country: String,
    pub city: String,
    pub province: String,
}

/// The host's answer. The future is boxed so one slot can hold it.
pub trait PlaceBook: Send + Sync {
    fn of<'a>(
        &'a self,
        handle: &'a Handle,
        id: &'a str,
    ) -> Pin<Box<dyn Future<Output = Result<Option<PartnerPlace>>> + Send + 'a>>;
}

static PORT: OnceLock<&'static dyn PlaceBook> = OnceLock::new();

/// The host calls this once, from the place it builds the registry.
pub fn wire(port: &'static dyn PlaceBook) {
    let _ = PORT.set(port);
}

/// The reseller's place, or nothing when the host wired none or the partner
/// is not there.
pub async fn of(handle: &Handle, id: &str) -> Result<Option<PartnerPlace>> {
    match PORT.get().copied() {
        Some(port) => port.of(handle, id).await,
        None => Ok(None),
    }
}
