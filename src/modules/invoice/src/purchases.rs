//! What was bought, per product, over a period (spec 178, ADR 0050).
//!
//! Invoice owns the question. The crate that holds the receipts implements
//! [`Purchases`]; the host wires that implementation when it mounts the
//! modules. Invoice does not read purchase's tables. Purchase already
//! depends on invoice, so it can answer. No answer is unknown, never zero:
//! a wired port that bought nothing is an empty list, and a product that
//! was only sold then shows a bought quantity of zero.

use std::future::Future;
use std::pin::Pin;
use std::sync::OnceLock;

use rust_decimal::Decimal;
use serde::Serialize;
use xlarge_platform::db::Handle;
use xlarge_platform::error::Result;

/// One product bought in the period. `total` is the workspace currency,
/// net of VAT, the same figure a receipt stores.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Bought {
    pub product: String,
    pub qty: Decimal,
    pub total: Decimal,
}

/// The future is boxed so the host can hold one implementation.
pub trait Purchases: Send + Sync {
    fn bought<'a>(
        &'a self,
        handle: &'a Handle,
        start: &'a str,
        end: &'a str,
    ) -> Pin<Box<dyn Future<Output = Result<Vec<Bought>>> + Send + 'a>>;
}

/// The one implementation the host wired. Empty until `wire`, and a second
/// `wire` is ignored: the host sets it, nobody else appends.
static PORT: OnceLock<&'static dyn Purchases> = OnceLock::new();

/// The host calls this once, from the place it builds the registry.
pub fn wire(port: &'static dyn Purchases) {
    let _ = PORT.set(port);
}

/// Whether the host has wired an answer. A product that mounts invoice alone
/// has not, and every purchase figure stays unknown.
pub fn is_wired() -> bool {
    PORT.get().is_some()
}

/// The wired answer, or nothing when the host wired none.
pub async fn ask(handle: &Handle, start: &str, end: &str) -> Result<Option<Vec<Bought>>> {
    match PORT.get().copied() {
        Some(port) => port.bought(handle, start, end).await.map(Some),
        None => Ok(None),
    }
}
