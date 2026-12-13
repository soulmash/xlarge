//! The local qualified-signature helper (spec 159).
//!
//! PKCS#11 talks to the card. The browser talks to this program on localhost
//! only. A page pairs, reads the certificate, and cannot confirm by itself:
//! the helper shows the document's name and waits on its own window, then
//! signs the digest. The key never leaves the card.
//!
//! Owner items, not attempted here: Apple code signing on the company
//! account; a Windows code-signing certificate. The installer does not reach
//! a laboratory until both exist.

mod confirm;
mod http;
mod origin;
mod pkcs11;
mod session;
mod window;

pub use confirm::{Always, Confirm, Recording, Refuse};
pub use http::{Helper, Started};
pub use origin::{host_is_local, origin_allowed};
pub use pkcs11::{Card, FakeCard, Pkcs11Card};
pub use session::Session;
pub use window::{WindowConfirm, run as run_window};

/// Everything the helper may say when something went wrong.
#[must_use]
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// The listener could not bind.
    #[error("could not listen on localhost: {0}")]
    Bind(#[from] std::io::Error),
    /// PKCS#11 refused, or the module is not there.
    #[error("the card: {0}")]
    Card(String),
    /// The request is not one this helper will sign.
    #[error("{0}")]
    Refused(&'static str),
}

/// A SHA-256 digest the card will sign: 32 bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Digest(pub [u8; 32]);

impl Digest {
    /// Parse a hex SHA-256 digest. Anything else is refused.
    pub fn from_hex(text: &str) -> Result<Self, Error> {
        let bytes =
            hex::decode(text.trim()).map_err(|_| Error::Refused("the digest is not hex"))?;
        let bytes: [u8; 32] = bytes
            .try_into()
            .map_err(|_| Error::Refused("the digest is not SHA-256"))?;
        Ok(Self(bytes))
    }
}

/// Draw `n` random bytes from the operating system.
pub fn random_bytes<const N: usize>() -> [u8; N] {
    let mut bytes = [0u8; N];
    getrandom::fill(&mut bytes).expect("the operating system has a random source");
    bytes
}
