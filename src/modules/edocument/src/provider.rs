//! The provider port (spec 184, ADR 0050).
//!
//! This module owns the trait. A host wires one implementation. A community
//! build wires none, so send is refused. The fake records the call and returns
//! the next scripted answer. It opens no socket. A connection failure on send
//! is tried again at most five times. Any other refusal is not tried again.
//! "Already there" is success. Status, fetch and accept or reject are one call.

use std::collections::VecDeque;
use std::future::Future;
use std::pin::Pin;
use std::sync::{Mutex, OnceLock};

use xlarge_platform::error::Result;

/// How many times a failed connection on send is tried again, after the first.
pub const RETRIES: u32 = 5;

/// e-Fatura or e-Arşiv. A despatch file is not this trait's document: the
/// dated package is not in the repository.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Efatura,
    Earsiv,
}

/// What crosses to a provider: the file, its UUID and number, and the
/// workspace's tax number. Never a card, a password, or another workspace's key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Document {
    pub bytes: Vec<u8>,
    pub uuid: String,
    pub number: String,
    pub tax_number: String,
    pub kind: Kind,
}

/// What one call of a provider answered.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Answer {
    Sent { uuid: String },
    AlreadyThere { uuid: String },
    Refused { code: String },
    ConnectionFailed,
    Status { state: String },
    Fetched { files: Vec<Vec<u8>> },
    Decided,
}

/// What the dispatch answers a caller.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    Sent { uuid: String },
    AlreadyThere { uuid: String },
    Refused { code: String },
    GaveUp,
    Status { state: String },
    Fetched { files: Vec<Vec<u8>> },
    Decided,
}

impl Outcome {
    /// Sent, or already there. A refusal and a give-up are not.
    pub fn succeeded(&self) -> bool {
        matches!(self, Outcome::Sent { .. } | Outcome::AlreadyThere { .. })
    }
}

/// One recorded call.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Asked {
    Send {
        bytes: Vec<u8>,
        uuid: String,
        number: String,
        tax_number: String,
    },
    Status {
        uuid: String,
    },
    Fetch {
        tax_number: String,
    },
    Decide {
        uuid: String,
        accept: bool,
    },
}

/// Send, status, fetch, and accept or reject.
///
/// The future is boxed so the host can hold one implementation. An action
/// handler is a function pointer and cannot carry the value itself.
pub trait Provider: Send + Sync {
    fn send<'a>(
        &'a self,
        document: &'a Document,
    ) -> Pin<Box<dyn Future<Output = Result<Answer>> + Send + 'a>>;
    fn status<'a>(
        &'a self,
        uuid: &'a str,
    ) -> Pin<Box<dyn Future<Output = Result<Answer>> + Send + 'a>>;
    fn fetch<'a>(
        &'a self,
        tax_number: &'a str,
    ) -> Pin<Box<dyn Future<Output = Result<Answer>> + Send + 'a>>;
    fn decide<'a>(
        &'a self,
        uuid: &'a str,
        accept: bool,
    ) -> Pin<Box<dyn Future<Output = Result<Answer>> + Send + 'a>>;
}

/// The one implementation the host wired. Empty until `wire`, and a second
/// `wire` is ignored: the host sets it, nobody else appends.
static PORT: OnceLock<&'static dyn Provider> = OnceLock::new();

/// The host calls this once, from the place it builds the registry.
/// A community build does not call it.
pub fn wire(port: &'static dyn Provider) {
    let _ = PORT.set(port);
}

/// The wired provider, or nothing when this build wired none.
pub fn wired() -> Option<&'static dyn Provider> {
    PORT.get().copied()
}

/// Send. A connection failure is tried again at most [`RETRIES`] times.
/// A refusal, and "already there", are answered on the first call.
pub async fn dispatch_send(provider: &dyn Provider, document: &Document) -> Result<Outcome> {
    let mut attempt = 0;
    loop {
        match provider.send(document).await? {
            Answer::Sent { uuid } => return Ok(Outcome::Sent { uuid }),
            Answer::AlreadyThere { uuid } => return Ok(Outcome::AlreadyThere { uuid }),
            Answer::Refused { code } => return Ok(Outcome::Refused { code }),
            Answer::ConnectionFailed if attempt < RETRIES => attempt += 1,
            Answer::ConnectionFailed => return Ok(Outcome::GaveUp),
            _ => {
                return Ok(Outcome::Refused {
                    code: "edocument.bad_answer".into(),
                });
            }
        }
    }
}

/// Status, once. A connection failure is not tried again.
pub async fn dispatch_status(provider: &dyn Provider, uuid: &str) -> Result<Outcome> {
    Ok(map_once(provider.status(uuid).await?))
}

/// Fetch, once. A connection failure is not tried again.
pub async fn dispatch_fetch(provider: &dyn Provider, tax_number: &str) -> Result<Outcome> {
    Ok(map_once(provider.fetch(tax_number).await?))
}

/// Accept or reject, once. A connection failure is not tried again.
pub async fn dispatch_decide(provider: &dyn Provider, uuid: &str, accept: bool) -> Result<Outcome> {
    Ok(map_once(provider.decide(uuid, accept).await?))
}

fn map_once(answer: Answer) -> Outcome {
    match answer {
        Answer::Sent { uuid } => Outcome::Sent { uuid },
        Answer::AlreadyThere { uuid } => Outcome::AlreadyThere { uuid },
        Answer::Refused { code } => Outcome::Refused { code },
        Answer::ConnectionFailed => Outcome::GaveUp,
        Answer::Status { state } => Outcome::Status { state },
        Answer::Fetched { files } => Outcome::Fetched { files },
        Answer::Decided => Outcome::Decided,
    }
}

/// The stand-in the tests drive. It records the call and returns the next
/// scripted answer. It opens no socket.
#[derive(Debug, Default)]
pub struct Fake {
    inner: Mutex<FakeInner>,
}

#[derive(Debug, Default)]
struct FakeInner {
    script: VecDeque<Answer>,
    asked: Vec<Asked>,
}

impl Fake {
    pub fn new() -> Self {
        Self::default()
    }

    /// The answers the next calls take, in order.
    pub fn script(&self, answers: impl IntoIterator<Item = Answer>) {
        self.lock().script.extend(answers);
    }

    /// What was asked, in order.
    pub fn asked(&self) -> Vec<Asked> {
        self.lock().asked.clone()
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, FakeInner> {
        self.inner
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
    }

    fn next(&self, asked: Asked) -> Answer {
        let mut inner = self.lock();
        inner.asked.push(asked);
        inner.script.pop_front().unwrap_or(Answer::Refused {
            code: "edocument.no_script".into(),
        })
    }
}

impl Provider for Fake {
    fn send<'a>(
        &'a self,
        document: &'a Document,
    ) -> Pin<Box<dyn Future<Output = Result<Answer>> + Send + 'a>> {
        let answer = self.next(Asked::Send {
            bytes: document.bytes.clone(),
            uuid: document.uuid.clone(),
            number: document.number.clone(),
            tax_number: document.tax_number.clone(),
        });
        Box::pin(async move { Ok(answer) })
    }

    fn status<'a>(
        &'a self,
        uuid: &'a str,
    ) -> Pin<Box<dyn Future<Output = Result<Answer>> + Send + 'a>> {
        let answer = self.next(Asked::Status {
            uuid: uuid.to_string(),
        });
        Box::pin(async move { Ok(answer) })
    }

    fn fetch<'a>(
        &'a self,
        tax_number: &'a str,
    ) -> Pin<Box<dyn Future<Output = Result<Answer>> + Send + 'a>> {
        let answer = self.next(Asked::Fetch {
            tax_number: tax_number.to_string(),
        });
        Box::pin(async move { Ok(answer) })
    }

    fn decide<'a>(
        &'a self,
        uuid: &'a str,
        accept: bool,
    ) -> Pin<Box<dyn Future<Output = Result<Answer>> + Send + 'a>> {
        let answer = self.next(Asked::Decide {
            uuid: uuid.to_string(),
            accept,
        });
        Box::pin(async move { Ok(answer) })
    }
}
